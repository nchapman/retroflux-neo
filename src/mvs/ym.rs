//! YM2610 ports, timers and lazy audio stream requests for the MVS pilots.
//!
//! Behavioral sources: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/{drv/neogeo/neo_run.cpp, timer.{cpp,h}, snd/burn_ym2610.{cpp,h},
//! snd/fm.{c,h}, snd/ay8910.c}. See LICENSE-FBNeo for full terms and notices
//! (Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors).
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! MAME AY-3-8910/YM2149 credits: Ville Hallik, Michael Cuddy, Tatsuyuki Satoh,
//! Fabrice Frances, Nicola Salmoria; FBNeo modifications include dink.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

mod adpcm;
mod fm;
mod interpolation;
mod psg;
mod stream;

use stream::Stream;

// 144 clocks at 8 MHz per OPN count, expressed in 4 MHz Z80 cycles.
const COUNT: u64 = 72;

/// BurnOPNTimerCallback truncates `TimerBase * count * TIMER_TICKS_PER_SECOND`
/// to 1/512 cycle. For a few counts the double lands just below the exact
/// period, and the timer is then due by the end of the previous cycle.
fn truncated(period: u64) -> bool {
    const TICKS_PER_SECOND: f64 = 2_048_000_000.0;
    const TIMER_BASE: f64 = 1.0 / (8_000_000.0 / 144.0);
    let ticks = (TIMER_BASE * (period / COUNT) as f64 * TICKS_PER_SECOND) as u64;
    ticks < period * 512
}

#[derive(Clone)]
pub(super) struct Ym {
    address: u8,
    upper_bank: bool,
    psg_address: u8,
    psg: [u8; 16],
    // Timers are charged through `last`. Until `due` nothing can expire, so
    // `advance` leaves both alone. Zero forces the next call to settle.
    last: u64,
    due: u64,
    timer_a: u16,
    timer_b: u8,
    remaining: [u64; 2], // zero means stopped
    early: u8,           // running timers whose period was truncated
    yielded: bool,       // this instruction ends the CPU's run
    enabled: u8,
    status: u8,
    stream: Stream,
}

impl Ym {
    registers!(
        address,
        upper_bank,
        psg_address,
        psg,
        timer_a,
        timer_b,
        remaining
    );

    pub(super) fn save(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        self.save_registers(w)?;
        // The high bits were zero before truncated periods were modeled.
        w.write(&(self.enabled | self.early << 4))?;
        w.write(&self.status)?;
        self.stream.save(w)
    }

    pub(super) fn load(
        &mut self,
        r: &mut Reader<'_>,
        start: u64,
        ticks: u64,
    ) -> Result<(), CoreError> {
        self.last = ticks;
        self.due = 0;
        self.load_registers(r)?;
        let enabled: u8 = r.read()?;
        self.status = r.read()?;
        self.early = enabled >> 4;
        self.enabled = enabled & 15;
        self.yielded = false;
        if self.psg_address > 15
            || self.timer_a > 1023
            || self.status > 3
            || self.enabled > 3
            || self.early > 3
            || self.remaining[0] > 1024 * COUNT
            || self.remaining[1] > 4096 * COUNT
        {
            return Err("invalid YM2610 timers or address".into());
        }
        self.stream.load(r, start)
    }

    pub(super) fn swap_rom(&mut self, other: &mut Self) {
        let other = &mut other.stream.adpcm;
        let adpcm = &mut self.stream.adpcm;
        std::mem::swap(&mut adpcm.rom, &mut other.rom);
        std::mem::swap(&mut adpcm.delta_rom, &mut other.delta_rom);
    }

    pub(super) fn exchange_roms(&mut self, samples: &mut Vec<u8>, delta: &mut Option<Vec<u8>>) {
        let adpcm = &mut self.stream.adpcm;
        use std::sync::Arc;
        std::mem::swap(Arc::make_mut(&mut adpcm.rom), samples);
        let incoming = delta.take().map(Arc::new);
        *delta = std::mem::replace(&mut adpcm.delta_rom, incoming).map(Arc::unwrap_or_clone);
    }
}

impl Ym {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_rom(vec![0; 256])
    }

    pub(super) fn with_sample_roms(rom: Vec<u8>, delta_rom: Option<Vec<u8>>) -> Self {
        let mut ym = Self::with_rom(rom);
        ym.stream.adpcm.delta_rom = delta_rom.map(Into::into);
        ym
    }

    pub(super) fn with_rom(rom: Vec<u8>) -> Self {
        Self {
            stream: Stream::new(rom),
            address: 0,
            upper_bank: false,
            psg_address: 0,
            psg: [0; 16],
            last: 0,
            due: 0,
            timer_a: 0,
            timer_b: 0,
            remaining: [0; 2],
            early: 0,
            yielded: false,
            enabled: 0,
            status: 0,
        }
    }

    // BurnTimerEndFrame has rebased deadlines but ZetTotalCycles still
    // includes the previous interval. An already-due timer is dispatched
    // without running a (negative length) CPU segment. Timer A can thus
    // render nearly a frame of music into the wrapper before chip reset.
    pub(super) fn resume_previous_frame(&mut self, interval: u64) {
        self.stream.start -= interval;
        let now = self.last;
        self.last -= interval;
        self.returned(now);
    }

    /// YM2610ResetChip leaves the shared address and bank latched. AY8910Reset
    /// resets its own selector and registers 0..13, but not the I/O latches.
    pub(super) fn reset(&mut self, at: u64) {
        self.psg_address = 0;
        self.psg[..14].fill(0);
        self.last = at;
        self.due = 0;
        self.timer_a = 0;
        self.timer_b = 0;
        self.remaining = [0; 2];
        self.early = 0;
        self.enabled = 0;
        self.status = 0;
        self.stream.start = at;
        self.stream.reset();
    }

    pub(super) fn finish(&mut self, next: u64) {
        self.stream.finish(next);
    }

    pub(super) fn audio(&self) -> &[[i16; 2]] {
        &self.stream.pcm
    }

    // Ports run inside ZetRun. A deadline crossed by this instruction
    // has not been dispatched when its IN/OUT callback is made.
    pub(super) fn input(&self, port: u8) -> u8 {
        match port {
            // The YM2610 write path never asserts the FM busy flag.
            0 => self.status,
            // Bank selects gate writes, not this read decoder.
            1 => match self.address {
                0..=15 => self.psg[usize::from(self.psg_address)],
                0xff => 1,
                _ => 0,
            },
            2 => self.stream.adpcm.status(),
            3 => 0, // unmapped on MVS
            _ => unreachable!("invalid YM2610 port"),
        }
    }

    pub(super) fn output(&mut self, at: u64, port: u8, value: u8) {
        #[cfg(feature = "profile")]
        crate::profile::sound(|w| w.writes += 1);
        match port {
            0 | 2 => {
                self.address = value;
                self.upper_bank = port == 2;
                if !self.upper_bank && value < 16 {
                    self.psg_address = value;
                }
            }
            1 if !self.upper_bank && self.address < 16 => {
                let addr = self.psg_address;
                if addr < 14 && (addr == 13 || self.psg[usize::from(addr)] != value) {
                    self.stream.flush_psg(at);
                }
                self.stream.psg.write(addr, value);
                let mask = match self.psg_address {
                    1 | 3 | 5 | 13 => 0x0f,
                    6 | 8..=10 => 0x1f,
                    _ => 0xff, // includes both unconnected I/O ports
                };
                self.psg[usize::from(self.psg_address)] = value & mask;
            }
            1 | 3 if self.upper_bank == (port == 3) => {
                // EOS flags become visible only when the synthesis stream
                // runs. In particular neither status reads nor AY writes flush it.
                self.stream.flush_music(at);
                let addr = self.address;
                if (self.upper_bank && addr < 0x30) || (!self.upper_bank && addr < 0x20) {
                    self.stream.adpcm.write(self.upper_bank, addr, value);
                } else {
                    self.stream.fm.write(self.upper_bank, addr, value);
                }
                if !self.upper_bank {
                    match addr {
                        0x24 => self.timer_a = (u16::from(value) << 2) | (self.timer_a & 3),
                        0x25 => self.timer_a = (self.timer_a & !3) | u16::from(value & 3),
                        0x26 => self.timer_b = value,
                        0x27 => self.control(at, value),
                        _ => {}
                    }
                }
            }
            1 | 3 => {} // mismatched bank
            _ => unreachable!("invalid YM2610 port"),
        }
    }

    fn periods(&self) -> [u64; 2] {
        [
            (1024 - u64::from(self.timer_a)) * COUNT,
            (256 - u64::from(self.timer_b)) * 16 * COUNT,
        ]
    }

    fn control(&mut self, at: u64, value: u8) {
        // Enable gates future flag setting, not IRQ delivery for latched flags.
        self.status &= !(value >> 4);
        self.enabled = (value >> 2) & 3;
        self.due = 0;
        for (i, period) in self.periods().into_iter().enumerate() {
            // BurnOPNTimerCallback ends the run on a start or a stop.
            self.yielded |= (value & (1 << i) == 0) != (self.remaining[i] == 0);
            if value & (1 << i) == 0 {
                self.remaining[i] = 0;
                self.early &= !(1 << i);
            } else if self.remaining[i] == 0 {
                // advance() will charge the entire instruction, but a new
                // timer starts at its OUT callback, not at opcode fetch.
                self.remaining[i] = period + (at - self.last);
                self.note_period(i, period);
            }
        }
    }

    /// Under BUSREQ there is no instruction overshoot. BurnTimerUpdate still
    /// ends each CPU segment at the first live deadline, including reloads.
    pub(super) fn idle_until(&mut self, target: u64) {
        while self.last < target {
            let mut cycles = target - self.last;
            for remaining in self.remaining {
                if remaining != 0 {
                    cycles = cycles.min(remaining);
                }
            }
            self.settle(self.last + cycles);
        }
        self.returned(target);
    }

    /// BurnTimerUpdate calls TimerA/BOver after ZetRun returns. The callback
    /// reloads from the completed instruction, not the ideal expiry time.
    #[inline(always)]
    pub(super) fn advance(&mut self, at: u64) {
        if at >= self.due {
            self.settle(at);
        }
    }

    /// Charge both timers through `at`, making `remaining` current.
    #[inline(never)]
    fn settle(&mut self, at: u64) {
        let elapsed = at - self.last;
        self.last = at;
        for (i, period) in self.periods().into_iter().enumerate() {
            let left = self.remaining[i];
            if left == 0 {
                continue;
            }
            if elapsed < left {
                self.remaining[i] = left - elapsed;
            } else {
                self.expire(i, period);
                self.yielded = true;
            }
        }
        if std::mem::take(&mut self.yielded) {
            self.expire_early();
        }
        self.due = self.last.saturating_add(self.until_timer());
    }

    fn expire(&mut self, i: usize, period: u64) {
        if i == 0 {
            self.stream.flush_music(self.last);
            self.stream.fm.timer_a_over();
        }
        self.status |= self.enabled & (1 << i);
        #[cfg(feature = "profile")]
        crate::profile::sound(|w| w.timers += 1);
        self.remaining[i] = period;
        self.note_period(i, period);
    }

    fn note_period(&mut self, i: usize, period: u64) {
        self.early &= !(1 << i);
        self.early |= u8::from(truncated(period)) << i;
    }

    /// ZetRunEnd: the instruction being executed is the last of this run.
    pub(super) fn end_run(&mut self) {
        self.yielded = true;
        self.due = 0;
    }

    /// ZetRun returned at `at`. This also settles the timers for a save.
    pub(super) fn returned(&mut self, at: u64) {
        self.settle(at);
        self.expire_early();
    }

    /// BurnTimerUpdate looks at the timers only when ZetRun returns, so only
    /// then can a truncated period expire in its second to last cycle.
    fn expire_early(&mut self) {
        if self.early == 0 {
            return;
        }
        for (i, period) in self.periods().into_iter().enumerate() {
            if self.early & (1 << i) != 0 && self.remaining[i] == 1 {
                self.expire(i, period);
            }
        }
    }

    /// Cycles from a completed instruction to the next expiry. Only valid
    /// right after `advance(at)`: a timer write clears `due` until then.
    pub(super) fn cycles_until_due(&self, at: u64) -> u64 {
        self.due - at
    }

    /// The shortest running timer, counted from `last` rather than from now.
    pub(super) fn until_timer(&self) -> u64 {
        self.remaining
            .into_iter()
            .filter(|&n| n != 0)
            .min()
            .unwrap_or(u64::MAX)
    }

    pub(super) fn irq(&self) -> bool {
        self.status != 0
    }
}

#[cfg(test)]
mod tests {
    use super::Ym;

    #[test]
    fn restore_rejects_impossible_timers_addresses_and_history() {
        let restore = |ym: &Ym| {
            let mut bytes = vec![0; 16384];
            ym.save(&mut super::Writer::new(&mut bytes)).unwrap();
            Ym::new()
                .load(&mut super::Reader::new(&bytes), 0, 0)
                .is_ok()
        };
        assert!(restore(&Ym::new()));
        let cases: [fn(&mut Ym); 7] = [
            |ym| ym.psg_address = 16,
            |ym| ym.timer_a = 1024,
            |ym| ym.status = 4,
            |ym| ym.enabled = 4,
            |ym| ym.early = 4,
            |ym| ym.remaining[0] = 1024 * super::COUNT + 1,
            |ym| ym.remaining[1] = 4096 * super::COUNT + 1,
        ];
        for (i, corrupt) in cases.into_iter().enumerate() {
            let mut ym = Ym::new();
            corrupt(&mut ym);
            assert!(!restore(&ym), "case {i}");
        }
    }

    // Standalone device probes access the bus between completed instructions.
    impl Ym {
        fn read(&mut self, at: u64, port: u8) -> u8 {
            self.advance(at);
            self.input(port)
        }

        fn write(&mut self, at: u64, port: u8, value: u8) {
            self.advance(at);
            self.output(at, port, value);
        }
    }

    fn reg(ym: &mut Ym, at: u64, address: u8, value: u8) {
        ym.write(at, 0, address);
        ym.write(at, 1, value);
    }

    #[test]
    fn adpcm_end_is_latched_by_stream_update_not_status_poll() {
        let mut ym = Ym::new();
        // Play ADPCM-A channel 0, one 256-byte page from the test ROM.
        for address in [0x10, 0x18, 0x20, 0x28, 0] {
            ym.write(0, 2, address);
            ym.write(0, 3, u8::from(address == 0));
        }
        assert_eq!(ym.read(120_000, 2), 0);
        // A bank mismatch and an AY write do not flush ADPCM.
        ym.write(120_000, 1, 0);
        reg(&mut ym, 120_000, 8, 7);
        assert_eq!(ym.read(120_000, 2), 0);
        reg(&mut ym, 120_000, 0x24, 1);
        assert_eq!(ym.read(120_000, 2), 1);
        reg(&mut ym, 120_000, 0x1c, 1);
        assert_eq!(ym.read(120_000, 2), 0);
    }

    #[test]
    fn psg_readback_and_write_only_space() {
        let mut ym = Ym::new();
        let widths = [8, 4, 8, 4, 8, 4, 5, 8, 5, 5, 5, 8, 8, 4, 8, 8];
        for address in 0..=255 {
            ym.write(0, 0, address);
            assert_eq!(ym.read(0, 1), u8::from(address == 255));
            if address < 16 {
                for value in 0..=255 {
                    ym.write(0, 1, value);
                    let mask = 255 >> (8 - widths[usize::from(address)]);
                    assert_eq!(ym.read(0, 1), value & mask);
                }
            }
        }
        assert_eq!(ym.read(0, 2), 0);
        assert_eq!(ym.read(0, 3), 0);
    }

    #[test]
    fn shared_address_gates_writes_but_psg_has_its_own_selector() {
        let mut ym = Ym::new();
        ym.write(0, 1, 42);
        ym.write(0, 2, 3);
        ym.write(0, 1, 11);
        ym.write(0, 3, 12);
        assert_eq!(ym.read(0, 1), 42);
        ym.write(0, 2, 0xff);
        assert_eq!(ym.read(0, 1), 1);
        ym.write(0, 0, 3);
        ym.write(0, 3, 13);
        assert_eq!(ym.read(0, 1), 0);
        ym.write(0, 2, 0x27);
        ym.write(0, 1, 15);
        ym.write(0, 3, 15);
        assert_eq!(ym.read(400_000, 0), 0);
    }

    #[test]
    fn every_preset_has_a_cycle_exact_first_deadline() {
        for preset in 0..1024_u16 {
            let mut ym = Ym::new();
            reg(&mut ym, 0, 0x25, preset as u8 | 0xfc);
            reg(&mut ym, 0, 0x24, (preset >> 2) as u8);
            reg(&mut ym, 7, 0x27, 5);
            ym.advance(7);
            let due = 7 + (1024 - u64::from(preset)) * 72;
            assert_eq!(ym.read(due - 1, 0), 0);
            assert_eq!(ym.read(due, 0), 1);
        }
        for preset in 0..=255 {
            let mut ym = Ym::new();
            reg(&mut ym, 0, 0x26, preset);
            reg(&mut ym, 7, 0x27, 10);
            ym.advance(7);
            let due = 7 + (256 - u64::from(preset)) * 1152;
            assert_eq!(ym.read(due - 1, 0), 0);
            assert_eq!(ym.read(due, 0), 2);
        }
    }

    #[test]
    fn timer_reload_starts_at_completed_instruction_not_nominal_deadline() {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x24, 255);
        reg(&mut ym, 0, 0x25, 3);
        reg(&mut ym, 0, 0x27, 5);
        ym.advance(75); // Z80 overshot the 72-cycle deadline.
        assert!(ym.irq());
        reg(&mut ym, 75, 0x27, 0x15);
        assert_eq!(ym.read(144, 0), 0);
        assert_eq!(ym.read(147, 0), 1);
    }

    #[test]
    fn simultaneous_flags_survive_stopping_until_individually_acknowledged() {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x24, 252);
        reg(&mut ym, 0, 0x26, 255);
        reg(&mut ym, 0, 0x27, 0xcf);
        ym.advance(1152);
        assert!(ym.irq());
        reg(&mut ym, 1152, 0x27, 0);
        assert_eq!(ym.read(1152, 0), 3);
        ym.write(1152, 1, 0x10);
        assert_eq!(ym.read(1152, 0), 2);
        assert!(ym.irq());
        ym.write(1152, 1, 0x20);
        assert!(!ym.irq());
        assert_eq!(ym.read(u64::MAX, 0), 0);
    }

    #[test]
    fn disabled_overflow_reloads_new_period_without_retrigger_on_enable() {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x26, 254);
        reg(&mut ym, 0, 0x27, 2);
        reg(&mut ym, 200, 0x26, 255);
        ym.advance(2304); // first disabled overflow, reload with the new preset
        reg(&mut ym, 2500, 0x27, 10);
        assert_eq!(ym.read(3455, 0), 0);
        assert_eq!(ym.read(3456, 0), 2);
        ym.write(3500, 1, 0x2a);
        assert_eq!(ym.read(4607, 0), 0);
        assert_eq!(ym.read(4608, 0), 2);
        ym.write(4610, 1, 0x20);
        ym.write(4620, 1, 10);
        assert_eq!(ym.read(5771, 0), 0);
        assert_eq!(ym.read(5772, 0), 2);
    }

    #[test]
    fn long_advance_preserves_phase_without_deadline_overflow() {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x24, 255);
        reg(&mut ym, 0, 0x25, 3);
        reg(&mut ym, 0, 0x27, 5);
        let last = u64::MAX / 72 * 72;
        ym.advance(last - 72);
        ym.write(last - 1, 1, 0x15);
        assert!(!ym.irq());
        assert_eq!(ym.read(last, 0), 1);
        ym.write(last, 1, 0x15);
        assert_eq!(ym.read(u64::MAX, 0), 0);
    }

    #[test]
    fn warm_reset_clears_timers_and_psg_except_io_and_keeps_bus_selection() {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x26, 255);
        reg(&mut ym, 0, 0x27, 10);
        reg(&mut ym, 0, 14, 0xab);
        reg(&mut ym, 0, 15, 0xcd);
        reg(&mut ym, 0, 4, 123);
        ym.advance(1152);
        assert!(ym.irq());
        ym.reset(1200);
        assert!(!ym.irq());
        ym.write(1200, 1, 77);
        ym.write(1200, 0, 0);
        assert_eq!(ym.read(1200, 1), 77);
        for (address, expected) in [(4, 0), (14, 0xab), (15, 0xcd)] {
            ym.write(1200, 0, address);
            assert_eq!(ym.read(1200, 1), expected);
        }
        assert_eq!(ym.read(5000, 0), 0);
        reg(&mut ym, 5000, 0x27, 10);
        assert_eq!(ym.read(5000 + 1152, 0), 0);
    }

    // FBNeo 88e7f4a5 truncates a floating-point period to 1/512 cycle, and
    // looks at its timers only when the Z80 returns. These presets come out
    // one unit short, so they can fire a cycle early, but only on a return.
    const SHORT_A: [u16; 8] = [114, 119, 135, 140, 151, 569, 582, 803];

    fn armed(preset: u16) -> Ym {
        let mut ym = Ym::new();
        reg(&mut ym, 0, 0x24, (preset >> 2) as u8);
        reg(&mut ym, 0, 0x25, preset as u8 & 3);
        reg(&mut ym, 0, 0x27, 5);
        ym.advance(0); // the writing instruction completes
        ym
    }

    #[test]
    fn a_truncated_period_expires_a_cycle_early_when_the_cpu_returns() {
        let early: Vec<u16> = (0..1024)
            .filter(|&preset| {
                let mut ym = armed(preset);
                let last = (1024 - u64::from(preset)) * 72 - 1;
                ym.advance(last);
                assert!(!ym.irq(), "{preset}: fired without a return");
                ym.returned(last);
                ym.irq()
            })
            .collect();
        assert_eq!(early, SHORT_A);
        let early: Vec<u8> = (0..=255)
            .filter(|&preset| {
                let mut ym = Ym::new();
                reg(&mut ym, 0, 0x26, preset);
                reg(&mut ym, 0, 0x27, 10);
                ym.advance(0);
                ym.returned((256 - u64::from(preset)) * 1152 - 1);
                ym.irq()
            })
            .collect();
        assert_eq!(early, [35]);
    }

    #[test]
    fn a_truncated_period_expires_early_after_the_instruction_that_ends_a_run() {
        for ends in [true, false] {
            let mut ym = armed(803);
            ym.advance(221 * 72 - 12);
            if ends {
                ym.end_run();
            }
            ym.advance(221 * 72 - 1);
            assert_eq!(ym.irq(), ends);
        }
    }

    #[test]
    fn stopping_or_resetting_a_truncated_timer_leaves_no_trace_in_a_save() {
        let saved = |ym: &Ym| {
            let mut bytes = vec![0; 32768];
            ym.save(&mut super::Writer::new(&mut bytes)).unwrap();
            bytes
        };
        // Neighbouring presets: only 803 is truncated.
        let [mut short, mut exact] = [803, 802].map(armed);
        assert_ne!(short.early, 0);
        assert_eq!(exact.early, 0);
        for ym in [&mut short, &mut exact] {
            reg(ym, 0, 0x25, 0);
            reg(ym, 0, 0x27, 0);
            ym.returned(4);
        }
        assert!(saved(&short) == saved(&exact), "stopped");
        let [mut short, mut exact] = [803, 802].map(armed);
        short.reset(4);
        exact.reset(4);
        assert!(saved(&short) == saved(&exact), "reset");
    }

    #[test]
    fn a_truncated_period_waits_for_the_last_cycle() {
        let mut ym = armed(803);
        ym.returned(221 * 72 - 2);
        assert!(!ym.irq());
        ym.returned(221 * 72 - 1);
        assert!(ym.irq());
        reg(&mut ym, 221 * 72 - 1, 0x27, 0x15);
        ym.returned(2 * (221 * 72 - 1) - 1);
        assert!(!ym.irq(), "the reload counts from the early expiry");
    }

    #[test]
    fn starting_or_expiring_the_other_timer_is_also_a_return() {
        let due = 221 * 72;
        let mut ym = armed(803);
        ym.write(due - 1, 1, 7); // load B as well
        ym.advance(due - 1);
        assert!(ym.irq());
        let mut ym = armed(803);
        ym.write(due - 1, 1, 5); // nothing changes
        ym.advance(due - 1);
        assert!(!ym.irq());

        let mut ym = armed(803);
        reg(&mut ym, 0, 0x26, 255);
        reg(&mut ym, due - 1 - 1152, 0x27, 7);
        ym.settle(due - 1 - 1152);
        assert_eq!(ym.remaining, [1153, 1152]);
        ym.advance(due - 1);
        assert_eq!(ym.status, 1, "B is not enabled but still stops the CPU");
    }

    #[test]
    fn lazy_timers_match_settling_after_every_instruction() {
        let mut lazy = Ym::new();
        let mut eager = Ym::new();
        let (mut at, mut seed, mut fired) = (0, 1_u32, 0);
        for step in 0..200_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let pick = seed >> 16;
            // Ports act at the start of an instruction, before it is charged.
            if step % 97 == 0 {
                let (address, value) = match pick % 6 {
                    // Short presets, including truncated periods.
                    0 => (0x24, [0xff, 0xc8, 0xfa][pick as usize / 6 % 3]),
                    1 => (0x25, (pick >> 4) as u8),
                    2 => (0x26, 0xfc | (pick >> 4) as u8),
                    _ => (0x27, (pick >> 4) as u8 & 0x3f), // load, enable, clear
                };
                for ym in [&mut lazy, &mut eager] {
                    ym.output(at, 0, address);
                    ym.output(at, 1, value);
                }
            } else if step % 61 == 0 {
                lazy.end_run();
                eager.end_run();
            }
            at += 4 + u64::from(pick % 20);
            let before = eager.status;
            lazy.advance(at);
            eager.settle(at);
            assert_eq!(lazy.status, eager.status, "step {step}");
            fired += u32::from(eager.status & !before != 0);
            if step % 1000 == 999 {
                let saved = [&mut lazy, &mut eager].map(|ym| {
                    ym.returned(at);
                    let mut bytes = vec![0; 32768];
                    ym.save(&mut super::Writer::new(&mut bytes)).unwrap();
                    ym.finish(at);
                    bytes
                });
                assert!(saved[0] == saved[1], "step {step}");
            }
        }
        assert!(fired > 100, "only {fired} timer flags were raised");
    }

    #[test]
    fn a_truncated_period_survives_a_snapshot() {
        let mut ym = armed(803);
        ym.settle(221 * 72 - 1);
        let mut bytes = vec![0; 16384];
        ym.save(&mut super::Writer::new(&mut bytes)).unwrap();
        let mut other = Ym::new();
        other
            .load(&mut super::Reader::new(&bytes), 0, 221 * 72 - 1)
            .unwrap();
        other.returned(221 * 72 - 1);
        assert!(other.irq());
    }
}
