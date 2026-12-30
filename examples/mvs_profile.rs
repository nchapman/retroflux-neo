//! Native MVS profiling worker. Use the profile tasks to supply verified inputs.
use native_retroflux_ng::Core;
use retroflux_recording::Frame;
use retroflux_sdk::{Content, CoreError, Load, Step};
#[cfg(not(feature = "sample-sound"))]
use retroflux_test_host::CountingHost;
use retroflux_test_host::profile::{self as worker, advance};
use retroflux_test_host::workload::{self, CheckedContent, Limits, Route};
use retroflux_test_host::{TestHost, bench};
use serde_json::json;
use std::{collections::BTreeMap, fs, io, ops::Range, time::Instant};

type Result<T> = std::result::Result<T, CoreError>;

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
        let repeat = worker::repeats(repeat.unwrap_or(1))?;
        Ok(Self {
            mode,
            first: first.unwrap_or(1),
            frames,
            repeat,
        })
    }
    fn window(&self, total: usize) -> Result<Range<usize>> {
        worker::window(self.first, self.frames, total)
    }
}

const LIMITS: Limits = Limits {
    max_json: 4 << 20,
    // Match the single-cartridge limit in src/media.rs.
    max_file: 128 << 20,
    max_content: 128 << 20,
    max_frames: 1_000_000,
};

struct Inputs {
    game: Vec<u8>,
    bios: Vec<u8>,
    frames: Vec<Frame>,
}
impl Inputs {
    fn load(case: &Route, pin: &serde_json::Value) -> Result<Self> {
        let (mut checked, frames) =
            case.load_checked(|_, _, _| Err(io::Error::other("MVS requires an intact ZIP")))?;
        let CheckedContent::IntactZip(game) = checked.content else {
            return Err("expected intact MVS cartridge archive".into());
        };
        if checked.single_pad {
            return Err("unexpected MVS controller layout".into());
        }
        let bios = checked
            .firmware
            .remove("neogeo.zip")
            .ok_or("missing MVS BIOS")?;
        if !checked.firmware.is_empty()
            || pin["size"] != bios.len()
            || pin["blake3"] != blake3::hash(&bios).to_string()
        {
            return Err("MVS firmware mismatch".into());
        }
        Ok(Self { game, bios, frames })
    }
}
fn check(step: Step) -> Result<()> {
    if step != Step::Continue {
        return Err("unexpected shutdown during replay".into());
    }
    Ok(())
}
// The Python stack filter uses this exact boundary. Never include pre-roll here.
#[cfg(not(feature = "sample-sound"))]
#[inline(never)]
fn profile_window(machine: &mut CountingHost<Core>, frames: &[Frame]) -> Result<()> {
    advance(machine, frames)?;
    std::hint::black_box(machine);
    Ok(())
}

#[derive(Default)]
struct Pass {
    ns: Vec<u128>,
    counters: BTreeMap<&'static str, Vec<u64>>,
}
fn measure(data: &Inputs, load: Load<'_>, args: &Args, window: Range<usize>) -> Result<Pass> {
    let mut pass = Pass::default();
    let mut machine = TestHost::<Core>::load_counting(load)?;
    advance(&mut machine, &data.frames[..window.start])?;
    let frames = &data.frames[window];
    match args.mode {
        #[cfg(not(feature = "sample-sound"))]
        Mode::Sample => profile_window(&mut machine, frames)?,
        #[cfg(feature = "sample-sound")]
        Mode::Sample => {
            use native_retroflux_ng::SAMPLE_SOUND;
            use std::sync::atomic::Ordering;
            SAMPLE_SOUND.store(true, Ordering::Release);
            let result = advance(&mut machine, frames);
            SAMPLE_SOUND.store(false, Ordering::Release);
            result?;
        }
        Mode::Time => {
            // MVS rejects zero-duration steps rather than rounding up to 1 ns.
            pass.ns.reserve_exact(frames.len());
            for mut input in frames.iter().copied() {
                let (session, host) = machine.parts_with_input(&mut input);
                let mut host = std::hint::black_box(host);
                let clock = Instant::now();
                let result = session.step(&mut host);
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
            use native_retroflux_ng::profile::take_mvs;
            // Discard any earlier case, verification replay, load and pre-roll work.
            for _ in take_mvs() {}
            pass.counters =
                worker::counters(&mut machine, frames, worker::MAX_CELLS, |session, host| {
                    Ok((session.step(host)?, take_mvs()))
                })?;
        }
        #[cfg(not(feature = "profile"))]
        Mode::Count => unreachable!(),
    }
    Ok(pass)
}

fn main() -> Result<()> {
    let args = Args::parse(std::env::args().skip(1))?;
    let mut stdin = io::stdin().lock();
    let line = worker::workload_line(&mut stdin, LIMITS.max_json)?;
    let cases = workload::read_checked(line.as_slice(), "retroflux-ng", LIMITS, |case| {
        case.candidate_options == ["retroflux_ng_clock=verification"]
    })?;
    if args.mode == Mode::Sample && cases.len() != 1 {
        return Err("sample requires one case".into());
    }
    let plan: serde_json::Value =
        serde_json::from_slice(&fs::read("suites/gameplay/presets/mvs.json")?)?;
    for case in cases {
        if case.mode != "mvs" || case.group != "diagnostics" {
            return Err("expected an MVS diagnostic".into());
        }
        let window = args.window(usize::try_from(case.frames)?)?;
        let data = Inputs::load(&case, &plan["firmware"]["neogeo.zip"])?;
        let firmware = [("neogeo.zip", data.bios.as_slice())];
        let load = Load::content(Content::Bytes(&data.game))
            .options(&[("retroflux_ng_clock", "verification")])
            .firmware(&firmware);
        if args.mode == Mode::Sample {
            worker::sample(
                &mut stdin,
                io::stdout().lock(),
                args.repeat,
                window.end,
                |_| measure(&data, load, &args, window.clone()).map(|_| ()),
            )?;
        } else {
            let pass = measure(&data, load, &args, window)?;
            let digest = bench::replay_digest::<Core>(&case.id, load, &data.frames)?;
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
    #[cfg(feature = "profile")]
    #[test]
    fn mvs_counters_exclude_pre_roll_on_the_no_content_fixture() -> Result<()> {
        // Exercise the worker schema without loading a cartridge or BIOS.
        let data = Inputs {
            game: Vec::new(),
            bios: Vec::new(),
            frames: vec![Frame::default(); 4],
        };
        let args = Args::parse(
            ["--mode", "summary", "--first", "2", "--frames", "2"]
                .map(String::from)
                .into_iter(),
        )?;
        let load = Load::content(Content::None).options(&[("retroflux_ng_clock", "verification")]);
        let full = measure(&data, load, &args, 0..4)?;
        let pass = measure(&data, load, &args, args.window(data.frames.len())?)?;
        assert!(pass.ns.is_empty());
        assert!(pass.counters["m68k.dispatch"].iter().all(|&n| n > 0));
        assert_eq!(pass.counters.len(), full.counters.len());
        for (name, values) in pass.counters {
            assert_eq!(values, full.counters[name][1..3], "{name}");
        }
        Ok(())
    }

    #[test]
    fn verification_clock_makes_cold_replays_reproducible() -> Result<()> {
        let frames = [Frame::default(); 3];
        let load = Load::content(Content::None).options(&[("retroflux_ng_clock", "verification")]);
        assert_eq!(
            bench::replay_digest::<Core>("fixture", load, &frames)?,
            bench::replay_digest::<Core>("fixture", load, &frames)?
        );
        Ok(())
    }
}
