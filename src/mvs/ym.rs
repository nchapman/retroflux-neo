//! MVS YM2610 control-plane diagnostic, not an audio implementation.
//! FM/PSG synthesis and ADPCM playback are absent, so extended status cannot
//! report sample ends. Do not infer playback completion from a zero read.
//!
//! Behavioral sources: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/{drv/neogeo/neo_run.cpp, timer.{cpp,h}, snd/burn_ym2610.{cpp,h},
//! snd/fm.{c,h}, snd/ay8910.c}. See LICENSE-FBNeo for full terms and notices
//! (Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors).
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! MAME AY-3-8910/YM2149 credits: Ville Hallik, Michael Cuddy, Tatsuyuki Satoh,
//! Fabrice Frances, Nicola Salmoria; FBNeo modifications include dink.

// 144 clocks at 8 MHz per OPN count, expressed in 4 MHz Z80 cycles.
const COUNT: u64 = 72;

pub(super) struct Ym {
    address: u8,
    upper_bank: bool,
    psg_address: u8,
    psg: [u8; 16],
    last: u64,
    timer_a: u16,
    timer_b: u8,
    remaining: [u64; 2], // zero means stopped
    enabled: u8,
    status: u8,
}

impl Ym {
    pub(super) fn new() -> Self {
        Self {
            address: 0,
            upper_bank: false,
            psg_address: 0,
            psg: [0; 16],
            last: 0,
            timer_a: 0,
            timer_b: 0,
            remaining: [0; 2],
            enabled: 0,
            status: 0,
        }
    }

    /// YM2610ResetChip leaves the shared address and bank latched. AY8910Reset
    /// resets its own selector and registers 0..13, but not the I/O latches.
    pub(super) fn reset(&mut self, at: u64) {
        let mut psg = self.psg;
        psg[..14].fill(0);
        *self = Self {
            psg,
            last: at,
            address: self.address,
            upper_bank: self.upper_bank,
            ..Self::new()
        };
    }

    pub(super) fn read(&mut self, at: u64, port: u8) -> u8 {
        self.update(at, false);
        match port {
            // The YM2610 write path never asserts the FM busy flag.
            0 => self.status,
            // Bank selects gate writes, not this read decoder.
            1 => match self.address {
                0..=15 => self.psg[usize::from(self.psg_address)],
                0xff => 1,
                _ => 0,
            },
            2 => 0, // ADPCM end flags unavailable without playback
            3 => 0, // unmapped on MVS
            _ => unreachable!("invalid YM2610 port"),
        }
    }

    pub(super) fn write(&mut self, at: u64, port: u8, value: u8) {
        self.update(at, false);
        match port {
            0 | 2 => {
                self.address = value;
                self.upper_bank = port == 2;
                if !self.upper_bank && value < 16 {
                    self.psg_address = value;
                }
            }
            1 if !self.upper_bank => match self.address {
                0..=15 => {
                    let mask = match self.psg_address {
                        1 | 3 | 5 | 13 => 0x0f,
                        6 | 8..=10 => 0x1f,
                        _ => 0xff, // includes both unconnected I/O ports
                    };
                    self.psg[usize::from(self.psg_address)] = value & mask;
                }
                0x24 => self.timer_a = (u16::from(value) << 2) | (self.timer_a & 3),
                0x25 => self.timer_a = (self.timer_a & !3) | u16::from(value & 3),
                0x26 => self.timer_b = value,
                0x27 => self.control(value),
                _ => {} // synthesis and ADPCM registers
            },
            1 | 3 => {} // mismatched bank or upper-bank audio data
            _ => unreachable!("invalid YM2610 port"),
        }
    }

    fn periods(&self) -> [u64; 2] {
        [
            (1024 - u64::from(self.timer_a)) * COUNT,
            (256 - u64::from(self.timer_b)) * 16 * COUNT,
        ]
    }

    fn control(&mut self, value: u8) {
        // Enable gates future flag setting, not IRQ delivery for latched flags.
        self.status &= !(value >> 4);
        self.enabled = (value >> 2) & 3;
        for (i, period) in self.periods().into_iter().enumerate() {
            if value & (1 << i) == 0 {
                self.remaining[i] = 0;
            } else if self.remaining[i] == 0 {
                self.remaining[i] = period;
            }
        }
    }

    /// BurnTimerUpdate calls TimerA/BOver after ZetRun returns. The callback
    /// reloads from the completed instruction, not the ideal expiry time.
    pub(super) fn advance(&mut self, at: u64) {
        self.update(at, true);
    }

    fn update(&mut self, at: u64, instruction_end: bool) {
        let elapsed = at - self.last;
        self.last = at;
        for (i, period) in self.periods().into_iter().enumerate() {
            let left = self.remaining[i];
            if left == 0 {
                continue;
            }
            self.remaining[i] = if elapsed < left {
                left - elapsed
            } else {
                self.status |= self.enabled & (1 << i);
                // The running interval survives preset changes. Only reloads
                // use the new period, even across a long gap between accesses.
                if instruction_end {
                    period
                } else {
                    period - (elapsed - left) % period
                }
            };
        }
    }

    pub(super) fn irq(&self) -> bool {
        self.status != 0
    }
}

#[cfg(test)]
mod tests {
    use super::Ym;

    fn reg(ym: &mut Ym, at: u64, address: u8, value: u8) {
        ym.write(at, 0, address);
        ym.write(at, 1, value);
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
            let due = 7 + (1024 - u64::from(preset)) * 72;
            assert_eq!(ym.read(due - 1, 0), 0);
            assert_eq!(ym.read(due, 0), 1);
        }
        for preset in 0..=255 {
            let mut ym = Ym::new();
            reg(&mut ym, 0, 0x26, preset);
            reg(&mut ym, 7, 0x27, 10);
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
}
