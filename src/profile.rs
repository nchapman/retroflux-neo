//! Per-thread work counters, available only in instrumentation builds.
//! Drain between SDK steps; no counts are part of guest state.

use crate::{m68k::M68k, z80::Z80};
use std::cell::{Cell, RefCell};

// Size each distribution from the actual decoder map, not an independent
// copy of its opcode masks. Nested maps count a subset of dispatches.
struct Rows<const N: usize>([u64; N]);

impl<const N: usize> Default for Rows<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

pub(crate) fn main_map(row: usize) {
    count(|w| w.main_map.0[row] += 1);
}

pub(crate) fn control_map(row: usize) {
    count(|w| w.control_map.0[row] += 1);
}

pub(crate) fn ea_map(row: usize) {
    count(|w| w.ea_map.0[row] += 1);
}

pub(crate) fn zbase(row: usize) {
    sound(|w| w.zbase.0[row] += 1);
}

pub(crate) fn zed(row: usize) {
    sound(|w| w.zed.0[row] += 1);
}

pub(crate) fn zcb(row: usize) {
    sound(|w| w.zcb.0[row] += 1);
}

thread_local! {
    static STEPS: Cell<[u64; 2]> = const { Cell::new([0; 2]) };
    static WORK: RefCell<Work> = RefCell::default();
    static SOUND: RefCell<SoundWork> = RefCell::default();
}

pub(crate) fn bar_step(reverse: bool) {
    STEPS.with(|steps| {
        let mut counts = steps.get();
        counts[usize::from(reverse)] += 1;
        steps.set(counts);
    });
}

/// Drain counts for the synthetic fixture, including idle buckets.
pub fn take() -> [(&'static str, u64); 2] {
    let [forward, reverse] = STEPS.replace([0; 2]);
    [
        ("dist.bar.direction.forward", forward),
        ("dist.bar.direction.reverse", reverse),
    ]
}

#[derive(Default)]
pub(crate) struct Work {
    pub dispatch: u64,
    pub traced: u64,
    main_map: Rows<{ M68k::MAIN_MAP.len() }>,
    control_map: Rows<{ M68k::CONTROL_MAP.len() }>,
    ea_map: Rows<{ M68k::EA_MAP.len() }>,
    pub folded_cycles: u64,
    pub interrupts: u64,
    pub slices: u64,
    pub bus: [u64; 9],
    pub video_slices: u64,
    pub fixed_rows: u64,
    pub sprite_rows: [u64; 3],
    pub discarded_sound: u64,
    pub discarded_steps: u64,
}

#[derive(Default)]
pub(crate) struct SoundWork {
    pub dispatch: u64,
    pub folded_cycles: u64,
    zbase: Rows<{ Z80::ZBASE.len() }>,
    zed: Rows<{ Z80::ZED.len() }>,
    zcb: Rows<{ Z80::ZCB.len() }>,
    pub interrupts: u64,
    pub writes: u64,
    pub timers: u64,
    pub music: u64,
    pub psg: u64,
    pub adpcm_voices: u64,
    pub delta: u64,
}

pub(crate) fn count(update: impl FnOnce(&mut Work)) {
    WORK.with_borrow_mut(update);
}

pub(crate) fn sound(update: impl FnOnce(&mut SoundWork)) {
    SOUND.with_borrow_mut(update);
}

pub(crate) fn take_sound() -> SoundWork {
    SOUND.take()
}

// A speculative job starts with clean counters. Earlier serial work on
// the emulation thread belongs to this step even when the job succeeds.
pub(crate) fn commit_sound(job: SoundWork) {
    sound(|w| {
        w.dispatch += job.dispatch;
        w.folded_cycles += job.folded_cycles;
        for (dst, n) in w.zbase.0.iter_mut().zip(job.zbase.0) {
            *dst += n;
        }
        for (dst, n) in w.zed.0.iter_mut().zip(job.zed.0) {
            *dst += n;
        }
        for (dst, n) in w.zcb.0.iter_mut().zip(job.zcb.0) {
            *dst += n;
        }
        w.interrupts += job.interrupts;
        w.writes += job.writes;
        w.timers += job.timers;
        w.music += job.music;
        w.psg += job.psg;
        w.adpcm_voices += job.adpcm_voices;
        w.delta += job.delta;
    });
}

/// Drain the current thread's MVS step, including committed worker work.
/// Decoder distributions include zeroes for rows that were not selected.
pub fn take_mvs() -> impl Iterator<Item = (&'static str, u64)> {
    let w = WORK.take();
    let s = take_sound();
    let bus = [
        "dist.bus.access.fetch8",
        "dist.bus.access.fetch16",
        "dist.bus.access.fetch32",
        "dist.bus.access.read8",
        "dist.bus.access.read16",
        "dist.bus.access.read32",
        "dist.bus.access.write8",
        "dist.bus.access.write16",
        "dist.bus.access.write32",
    ];
    [
        ("m68k.dispatch", w.dispatch),
        ("m68k.traced", w.traced),
        ("m68k.folded_cycles", w.folded_cycles),
        ("m68k.interrupts", w.interrupts),
        ("scheduler.slices", w.slices),
        ("bus.calls", w.bus.iter().sum()),
        ("video.slices", w.video_slices),
        ("video.fixed_rows", w.fixed_rows),
        ("video.sprite_rows", w.sprite_rows.iter().sum()),
        ("dist.video.rows.opaque", w.sprite_rows[0]),
        ("dist.video.rows.mixed", w.sprite_rows[1]),
        ("dist.video.rows.clipped_or_zoomed", w.sprite_rows[2]),
        ("sound.discarded", w.discarded_sound),
        ("sound.discarded_steps", w.discarded_steps),
        ("z80.dispatch", s.dispatch),
        ("z80.folded_cycles", s.folded_cycles),
        ("z80.interrupts", s.interrupts),
        ("ym.writes", s.writes),
        ("ym.timer_overflows", s.timers),
        ("audio.samples", s.music + s.psg),
        ("dist.audio.source.music", s.music),
        ("dist.audio.source.psg", s.psg),
        ("adpcm.voice_samples", s.adpcm_voices),
        ("adpcm.delta_samples", s.delta),
    ]
    .into_iter()
    .chain(M68k::MAIN_MAP.into_iter().zip(w.main_map.0))
    .chain(M68k::CONTROL_MAP.into_iter().zip(w.control_map.0))
    .chain(M68k::EA_MAP.into_iter().zip(w.ea_map.0))
    .chain(Z80::ZBASE.into_iter().zip(s.zbase.0))
    .chain(Z80::ZED.into_iter().zip(s.zed.0))
    .chain(Z80::ZCB.into_iter().zip(s.zcb.0))
    .chain(bus.into_iter().zip(w.bus))
}

#[cfg(test)]
pub(crate) fn step_work(step: impl FnOnce()) -> Vec<(&'static str, u64)> {
    let _ = take_mvs();
    step();
    let mut work: Vec<_> = take_mvs().filter(|&(_, n)| n != 0).collect();
    work.sort_unstable();
    work
}
