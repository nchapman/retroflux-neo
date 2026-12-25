//! Native MVS profiling worker. Use the profile tasks to supply verified inputs.
#[path = "mvs_profile/transcript.rs"]
mod transcript;
use native_retroflux_neo::Core;
use retroflux_core::{Host, Session};
use retroflux_recording::{Frame, Replay, content_id};
use retroflux_sdk::{Content, CoreError, NativeSession, Step};
use retroflux_test_host::{AudioCount, LatestAv, VideoCount};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, Write},
    ops::Range,
    path::PathBuf,
    time::Instant,
};
use transcript::digest;

type Result<T> = std::result::Result<T, CoreError>;
type Machine = NativeSession<Core>;

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Time,
    Count,
    Sample,
}
struct Args {
    mode: Mode,
    first: usize,
    frames: Option<usize>,
    repeat: usize,
}
impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let (mut mode, mut first, mut frames, mut repeat) = (None, None, None, None);
        while let Some(key) = args.next() {
            let value = args.next().ok_or("missing argument value")?;
            match key.as_str() {
                "--mode" if mode.is_none() => {
                    mode = Some(match value.as_str() {
                        "time" => Mode::Time,
                        "sample" => Mode::Sample,
                        "instrument" | "summary" => Mode::Count,
                        _ => return Err("expected time, instrument, summary or sample".into()),
                    })
                }
                "--first" if first.is_none() => first = Some(value.parse()?),
                "--frames" if frames.is_none() => frames = Some(value.parse()?),
                "--repeat" if repeat.is_none() => repeat = Some(value.parse()?),
                _ => return Err("unknown or repeated argument".into()),
            }
        }
        let mode = mode.ok_or("missing --mode")?;
        if cfg!(feature = "profile") != (mode == Mode::Count) {
            return Err("build with profile only for instrument/summary".into());
        }
        if repeat.is_some() && mode != Mode::Sample {
            return Err("--repeat requires sample".into());
        }
        let repeat = repeat.unwrap_or(1);
        if !(1..=1000).contains(&repeat) {
            return Err("expected 1..=1000 repeats".into());
        }
        Ok(Self {
            mode,
            first: first.unwrap_or(1),
            frames,
            repeat,
        })
    }
    fn window(&self, total: usize) -> Result<Range<usize>> {
        let start = self.first.checked_sub(1).ok_or("frames are one-based")?;
        let len = self.frames.unwrap_or(total.saturating_sub(start));
        if len == 0 || len > total.saturating_sub(start) {
            return Err("window outside recording".into());
        }
        Ok(start..start + len)
    }
}

#[derive(Deserialize)]
struct Workload {
    schema: String,
    project: String,
    firmware: PathBuf,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    suite: String,
    id: String,
    mode: String,
    candidate_options: Vec<String>,
    content: PathBuf,
    content_id: String,
    recording: PathBuf,
    recording_checksum: String,
    frames: usize,
}
struct Inputs {
    game: Vec<u8>,
    frames: Vec<Frame>,
}
impl Case {
    fn load(&self) -> Result<Inputs> {
        if self.mode != "mvs" || self.candidate_options != ["retroflux_neo_clock=verification"] {
            return Err("expected MVS verification settings and intact cartridge archive".into());
        }
        let game = fs::read(&self.content)?;
        let id = content_id(Some(game.as_slice()))?;
        let mut replay = Replay::open(&self.recording)?;
        replay.check_controllers(false)?;
        replay.check_content(id)?;
        if blake3::Hash::from(id).to_string() != self.content_id
            || blake3::Hash::from(replay.checksum).to_string() != self.recording_checksum
            || replay.remaining_frames() != self.frames as u64
        {
            return Err("workload identity or recording metadata mismatch".into());
        }
        let mut frames = Vec::new();
        frames.try_reserve_exact(self.frames)?;
        for _ in 0..self.frames {
            frames.push(Frame(replay.read_frame()?));
        }
        Ok(Inputs { game, frames })
    }
}
impl Inputs {
    fn boot(&self, bios: &[u8]) -> Result<Machine> {
        NativeSession::load_with_firmware(
            Content::Bytes(&self.game),
            &[("retroflux_neo_clock", "verification")],
            &[("neogeo.zip", bios)],
        )
    }
}

#[derive(Default)]
struct Counts {
    audio: AudioCount,
    video: VideoCount,
    av: LatestAv,
}
impl Counts {
    fn host<'a>(&'a mut self, input: &'a mut Frame) -> Host<'a> {
        std::hint::black_box(Host {
            input,
            audio: &mut self.audio,
            video: &mut self.video,
            av: &mut self.av,
        })
    }
}
fn check(step: Step) -> Result<()> {
    if step != Step::Continue {
        return Err("unexpected shutdown during replay".into());
    }
    Ok(())
}
fn advance(machine: &mut Machine, counts: &mut Counts, frames: &[Frame]) -> Result<()> {
    for mut input in frames.iter().copied() {
        check(machine.step(&mut counts.host(&mut input))?)?;
    }
    Ok(())
}
// The Python stack filter uses this exact boundary. Never include pre-roll here.
#[cfg(not(feature = "sample-sound"))]
#[inline(never)]
fn profile_window(machine: &mut Machine, counts: &mut Counts, frames: &[Frame]) -> Result<()> {
    advance(machine, counts, frames)?;
    std::hint::black_box(counts);
    Ok(())
}

#[derive(Default)]
struct Pass {
    ns: Vec<u128>,
    counters: BTreeMap<&'static str, Vec<u64>>,
}
fn measure(data: &Inputs, bios: &[u8], args: &Args, window: Range<usize>) -> Result<Pass> {
    let mut pass = Pass::default();
    for _ in 0..args.repeat {
        let mut machine = data.boot(bios)?;
        let mut counts = Counts::default();
        advance(&mut machine, &mut counts, &data.frames[..window.start])?;
        let frames = &data.frames[window.clone()];
        match args.mode {
            #[cfg(not(feature = "sample-sound"))]
            Mode::Sample => profile_window(&mut machine, &mut counts, frames)?,
            #[cfg(feature = "sample-sound")]
            Mode::Sample => {
                use native_retroflux_neo::SAMPLE_SOUND;
                use std::sync::atomic::Ordering;
                SAMPLE_SOUND.store(true, Ordering::Release);
                let result = advance(&mut machine, &mut counts, frames);
                SAMPLE_SOUND.store(false, Ordering::Release);
                result?;
            }
            Mode::Time => {
                pass.ns.reserve_exact(frames.len());
                for mut input in frames.iter().copied() {
                    let mut host = counts.host(&mut input);
                    let clock = Instant::now();
                    let result = machine.step(&mut host);
                    let ns = clock.elapsed().as_nanos();
                    check(result?)?;
                    if ns == 0 {
                        return Err("zero-duration step".into());
                    }
                    pass.ns.push(ns);
                }
            }
            #[cfg(feature = "profile")]
            Mode::Count => {
                use native_retroflux_neo::profile::take_mvs;
                // Discard any earlier case, verification replay, load and pre-roll work.
                for _ in take_mvs() {}
                for mut input in frames.iter().copied() {
                    check(machine.step(&mut counts.host(&mut input))?)?;
                    for (key, n) in take_mvs() {
                        pass.counters.entry(key).or_default().push(n);
                    }
                }
                if pass.counters.is_empty()
                    || pass.counters.values().any(|v| v.len() != frames.len())
                {
                    return Err("incomplete MVS counter series".into());
                }
            }
            #[cfg(not(feature = "profile"))]
            Mode::Count => unreachable!(),
        }
    }
    Ok(pass)
}

fn main() -> Result<()> {
    let args = Args::parse(std::env::args().skip(1))?;
    let mut stdin = io::stdin().lock();
    let mut line = String::new();
    stdin.read_line(&mut line)?;
    let workload: Workload = serde_json::from_str(&line)?;
    if workload.schema != "retroflux.mvs-profile.v1"
        || workload.project != "retroflux-neo"
        || workload.cases.is_empty()
    {
        return Err("expected nonempty retroflux-neo workload v1".into());
    }
    if args.mode == Mode::Sample && workload.cases.len() != 1 {
        return Err("sample requires one case".into());
    }
    let bios = fs::read(workload.firmware)?;
    let plan: serde_json::Value =
        serde_json::from_slice(&fs::read("suites/gameplay/presets/mvs.json")?)?;
    if plan["firmware"]["neogeo.zip"]["blake3"] != blake3::hash(&bios).to_string() {
        return Err("MVS firmware mismatch".into());
    }
    for case in workload.cases {
        let window = args.window(case.frames)?;
        let data = case.load()?;
        if args.mode == Mode::Sample {
            println!("READY");
            io::stdout().flush()?;
            line.clear();
            stdin.read_line(&mut line)?;
            if line != "\n" {
                return Err("missing sampler release".into());
            }
            measure(&data, &bios, &args, window)?;
            println!("DONE");
        } else {
            let pass = measure(&data, &bios, &args, window)?;
            let digest = digest(data.boot(&bios)?, &data.frames)?;
            println!(
                "{}",
                json!({
                    "name": format!("{}/{}", case.suite, case.id),
                    "first": args.first,
                    "content_id": case.content_id,
                    "recording_checksum": case.recording_checksum,
                    "digest": digest,
                    "ns": pass.ns,
                    "counters": pass.counters,
                })
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_bounds() {
        let mut args = Args {
            mode: Mode::Time,
            first: 3,
            frames: None,
            repeat: 1,
        };
        assert_eq!(args.window(5).unwrap(), 2..5);
        args.frames = Some(1);
        assert_eq!(args.window(5).unwrap(), 2..3);
        for n in [0, 4, usize::MAX] {
            args.frames = Some(n);
            assert!(args.window(5).is_err());
        }
        args.first = 0;
        args.frames = Some(1);
        assert!(args.window(5).is_err());
    }
    #[test]
    fn transcript_matches_sdk_reference_for_contentless_core() -> Result<()> {
        use std::time::{SystemTime, UNIX_EPOCH};

        let frames = [Frame::default(); 3];
        let second = || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|t| t.as_secs())
        };
        // The SDK reference offers no fixed clock. Compare only machines
        // that sampled the same second of host UTC at power-on.
        for _ in 0..20 {
            let start = second()?;
            let expected = retroflux_test_host::bench::replay_digest::<Core>(
                "fixture",
                Content::None,
                &frames,
            )?;
            let actual = digest(Machine::load(Content::None)?, &frames)?;
            if second()? == start {
                assert_eq!(actual, expected);
                return Ok(());
            }
        }
        Err("no pair of replays finished within one second".into())
    }
}
