//! MVS NEC uPD4990A module (real-time clock/calendar).
//!
//! Behavioral sources: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/drv/neogeo/{neo_upd4990a.cpp, neo_run.cpp}. No separate author or
//! license in the RTC file; © 2004–2025 Team FB Neo. See LICENSE-FBNeo for
//! full terms and docs/reference.md for the verification-only epoch patch.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

const SECOND: u32 = 12_000_000;
const CLK: u8 = 2;
const STB: u8 = 4;

#[derive(PartialEq, Eq)]
enum Output {
    Clock,
    Shift,
    Set,
}

#[derive(PartialEq, Eq)]
enum Pulse {
    Running,
    HighUntilWrap,
    Stopped,
}

pub(super) struct Calendar {
    last: u64,
    fraction: u32,
    time: Time,
    pins: u8,
    command: u8,
    register: u64,
    output: Output,
    pulse: Pulse,
    period: u32,
    phase: u32,
    tp: bool,
}

impl Time {
    registers!(second, minute, hour, day, weekday, month, year);
}

impl Calendar {
    registers!(fraction, pins, command, register, period, phase, tp);

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        // Store individual counters: a serial write can supply non-BCD digits.
        self.time.save_registers(w)?;
        w.write(&match self.output {
            Output::Clock => 0u8,
            Output::Shift => 1,
            Output::Set => 2,
        })?;
        w.write(&match self.pulse {
            Pulse::Running => 0u8,
            Pulse::HighUntilWrap => 1,
            Pulse::Stopped => 2,
        })
    }

    pub(super) fn load(r: &mut Reader<'_>, at: u64) -> Result<Self, CoreError> {
        let mut rtc = Self::verification();
        rtc.last = at;
        rtc.load_registers(r)?;
        rtc.time.load_registers(r)?;
        rtc.output = match r.read::<u8>()? {
            0 => Output::Clock,
            1 => Output::Shift,
            2 => Output::Set,
            _ => return Err("invalid RTC output".into()),
        };
        rtc.pulse = match r.read::<u8>()? {
            0 => Pulse::Running,
            1 => Pulse::HighUntilWrap,
            2 => Pulse::Stopped,
            _ => return Err("invalid RTC pulse".into()),
        };
        let t = &rtc.time;
        if ![
            SECOND / 64,
            SECOND / 256,
            SECOND / 2048,
            SECOND / 4096,
            SECOND,
            SECOND * 10,
            SECOND * 30,
            SECOND * 60,
        ]
        .contains(&rtc.period)
            || (rtc.pulse == Pulse::HighUntilWrap && !rtc.tp)
            || rtc.phase >= rtc.period
            || rtc.fraction >= SECOND * 60
            || rtc.command > 15
            || rtc.register >> 48 != 0
            || t.weekday > 15
            || t.month > 15
            || [t.second, t.minute, t.hour, t.day, t.year]
                .into_iter()
                .any(|v| v > 165)
        {
            return Err("invalid RTC counters".into());
        }
        Ok(rtc)
    }
}

impl Calendar {
    /// Cold start for the pinned verification build, not a playback default.
    pub(super) fn verification() -> Self {
        Self {
            last: 0,
            fraction: 0,
            time: Time::decode(0x1865_0100_0000), // Friday, June 1, 2018, midnight
            pins: 0,
            command: 0,
            register: 0,
            output: Output::Clock,
            pulse: Pulse::Running,
            period: SECOND / 64,
            phase: 0,
            tp: false,
        }
    }

    // Decode host UTC independently of the emulated chip's month-table quirk.
    pub(super) fn set_utc(&mut self, seconds: u64) -> Result<(), &'static str> {
        let mut days = seconds / 86400;
        let weekday = ((days + 4) % 7) as u8;
        for year in 1970..=2099 {
            let february = if year % 4 == 0 { 29 } else { 28 };
            for (month, length) in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
                .into_iter()
                .enumerate()
            {
                if days < length {
                    self.time = Time {
                        year: (year % 100) as u8,
                        month: month as u8 + 1,
                        weekday,
                        day: days as u8 + 1,
                        hour: (seconds / 3600 % 24) as u8,
                        minute: (seconds / 60 % 60) as u8,
                        second: (seconds % 60) as u8,
                    };
                    return Ok(());
                }
                days -= length;
            }
        }
        Err("host UTC is outside 1970–2099")
    }

    // A board reset clears CPU overshoot but does not rewind the calendar.
    pub(super) fn rebase(&mut self, at: u64) {
        self.last = at;
    }

    /// One device update, including at frame end. The pin uses 32-bit counters
    /// and takes at most one calendar carry per update, even after a long gap.
    pub(super) fn advance(&mut self, cycles: u64) {
        let elapsed = cycles - self.last;
        self.last = cycles;
        let ticks = elapsed as u32;
        if self.pulse != Pulse::Stopped {
            self.phase = self.phase.wrapping_add(ticks);
            if self.phase >= self.period {
                self.phase %= self.period;
                self.pulse = Pulse::Running;
            }
            if self.pulse == Pulse::Running {
                self.tp = self.phase >= self.period / 2;
            }
        }

        self.fraction = self.fraction.wrapping_add(ticks);
        if self.fraction >= SECOND {
            // Deliberately the TP period, not SECOND, in the pinned device.
            self.fraction %= self.period;
            self.time.tick();
        }
    }

    // No phase wrap or second carry may be skipped, even if the
    // corresponding output pin is currently masked by the guest.
    pub(super) fn stable_pins(&self) -> Option<(u8, u64)> {
        if self.pulse != Pulse::Running || self.tp != (self.phase >= self.period / 2) {
            return None;
        }
        let pulse = if self.tp {
            self.period
        } else {
            self.period / 2
        };
        let clock = if self.fraction < SECOND / 2 {
            SECOND / 2
        } else {
            SECOND
        };
        let ticks = (pulse - self.phase).min(clock.checked_sub(self.fraction)?);
        Some((self.pins_out(), self.last.checked_add(ticks.into())?))
    }

    pub(super) fn read(&mut self, cycles: u64) -> u8 {
        self.advance(cycles);
        self.pins_out()
    }

    fn pins_out(&self) -> u8 {
        let data = match self.output {
            Output::Clock => self.fraction >= SECOND / 2,
            Output::Shift | Output::Set => self.register & 1 != 0,
        };
        (u8::from(data) << 1) | u8::from(self.tp)
    }

    pub(super) fn write(&mut self, cycles: u64, value: u8) {
        self.advance(cycles);
        let rising = value & !self.pins;
        self.pins = value;
        if rising & STB != 0 {
            self.execute();
        } else if value & STB == 0 && rising & CLK != 0 {
            // DATA passes through the four command bits before entering bit 47.
            if self.output == Output::Shift {
                self.register = (self.register >> 1) | (u64::from(self.command & 1) << 47);
            }
            self.command = (self.command >> 1) | ((value & 1) << 3);
        }
    }

    fn execute(&mut self) {
        let index = usize::from(self.command & 3);
        match self.command {
            0 | 4..=7 => {
                if self.command == 0 {
                    self.output = Output::Clock;
                }
                self.period = SECOND / [64, 256, 2048, 4096][index];
                self.phase %= self.period;
                self.pulse = Pulse::Running;
            }
            1 => self.output = Output::Shift,
            2 => {
                self.output = Output::Set;
                self.time = Time::decode(self.register);
            }
            3 => {
                self.output = Output::Clock;
                self.register = self.time.encode();
            }
            8..=11 => {
                self.period = SECOND * [1, 10, 30, 60][index];
                self.phase = 0;
                self.pulse = Pulse::Running;
            }
            12 => {
                self.pulse = Pulse::HighUntilWrap;
                self.tp = true;
            }
            13 => self.pulse = Pulse::Running,
            14 => self.pulse = Pulse::Stopped,
            _ => {} // Test mode has no effect in the pin.
        }
    }
}

struct Time {
    second: u8,
    minute: u8,
    hour: u8,
    day: u8,
    weekday: u8,
    month: u8,
    year: u8,
}

impl Time {
    fn decode(register: u64) -> Self {
        let [second, minute, hour, day, date, year, ..] = register.to_le_bytes();
        let decimal = |b: u8| (b >> 4) * 10 + (b & 15);
        Self {
            second: decimal(second),
            minute: decimal(minute),
            hour: decimal(hour),
            day: decimal(day),
            weekday: date & 15,
            month: date >> 4,
            year: decimal(year),
        }
    }

    fn encode(&self) -> u64 {
        // Invalid serial digits can produce a ninth bit. The pin ORs fields
        // into two separate words, so day cannot spill into weekday.
        let bcd = |n: u8| (u32::from(n / 10) << 4) | u32::from(n % 10);
        let low = bcd(self.second)
            | (bcd(self.minute) << 8)
            | (bcd(self.hour) << 16)
            | (bcd(self.day) << 24);
        let high = u32::from((self.month << 4) | self.weekday) | (bcd(self.year) << 8);
        // The shift path discards any extra year bit before it can be read.
        u64::from(low) | (u64::from(high & 0xffff) << 32)
    }

    fn tick(&mut self) {
        for (field, limit) in [
            (&mut self.second, 60),
            (&mut self.minute, 60),
            (&mut self.hour, 24),
        ] {
            *field += 1;
            if *field < limit {
                return;
            }
            *field = 0;
        }
        self.weekday += 1;
        if self.weekday >= 7 {
            self.weekday = 0;
        }
        // The pin indexes a January-first table with a one-based month and
        // adds leap day at index 2. December is out of bounds there; use 31.
        let days = match self.month {
            1 => 28,
            2 if self.year & 3 == 0 => 32,
            3 | 5 | 8 | 10 => 30,
            _ => 31,
        };
        self.day += 1;
        if self.day > days {
            self.day = 1;
            self.month += 1;
            if self.month > 12 {
                self.month = 1;
                self.year = if self.year >= 99 { 0 } else { self.year + 1 };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u64 = 12_000_000;

    fn send(rtc: &mut Calendar, at: u64, bits: u64, count: u32) {
        for i in 0..count {
            let data = u8::from(bits & (1 << i) != 0);
            rtc.write(at, data);
            rtc.write(at, data | 2);
        }
    }

    fn command(rtc: &mut Calendar, at: u64, code: u64) {
        send(rtc, at, code, 4);
        rtc.write(at, 4);
        rtc.write(at, 0);
    }

    fn snapshot(rtc: &mut Calendar, at: u64) -> u64 {
        command(rtc, at, 3);
        command(rtc, at, 1);
        let mut bits = 0;
        for i in 0..48 {
            bits |= u64::from(rtc.read(at) >> 1) << i;
            send(rtc, at, 0, 1);
        }
        bits
    }

    #[test]
    fn host_epoch_handles_leap_day_and_rollover_without_the_chip_month_quirk() {
        let mut rtc = Calendar::verification();
        rtc.set_utc(0).unwrap();
        assert_eq!(snapshot(&mut rtc, 0), 0x7014_0100_0000);
        rtc.set_utc(951_782_400).unwrap();
        assert_eq!(snapshot(&mut rtc, 0), 0x0022_2900_0000);
        rtc.set_utc(1_527_811_200).unwrap();
        assert_eq!(snapshot(&mut rtc, 0), 0x1865_0100_0000);
        assert!(rtc.set_utc(u64::MAX).is_err());
    }

    #[test]
    fn verification_epoch_and_irregular_updates_keep_the_pinned_fraction() {
        let mut rtc = Calendar::verification();
        assert_eq!(snapshot(&mut rtc, 0), 0x1865_0100_0000);
        command(&mut rtc, 0, 0);
        for (at, pins) in [
            (93_749, 0),
            (93_750, 1),
            (187_500, 0),
            (5_999_999, 1),
            (6_000_000, 2),
            (HZ - 1, 3),
            (HZ + 200_000, 0),
        ] {
            assert_eq!(rtc.read(at), pins, "cycle {at}");
        }
        // 200,000 late leaves only 12,500 after reduction by the TP period.
        assert_eq!(rtc.read(HZ + 6_187_499) >> 1, 0);
        assert_eq!(rtc.read(HZ + 6_187_500) >> 1, 1);
        rtc.advance(4 * HZ);
        assert_eq!(snapshot(&mut rtc, 4 * HZ), 0x1865_0100_0002);
    }

    #[test]
    fn strobe_masks_clock_and_only_rising_edges_count() {
        let mut rtc = Calendar::verification();
        rtc.advance(HZ);
        command(&mut rtc, HZ, 3);
        send(&mut rtc, HZ, 1, 4);
        for value in [0, 6, 4, 6, 2, 3, 0xfa] {
            rtc.write(HZ, value);
            assert_eq!(rtc.read(HZ) >> 1, u8::from(value != 0));
        }
        // The latched second stays 01 even after the live clock ticks again.
        assert_eq!(rtc.read(2 * HZ) >> 1, 1);
        rtc.write(2 * HZ, 0);
        rtc.write(2 * HZ, 2);
        assert_eq!(rtc.read(2 * HZ) >> 1, 0);
    }

    #[test]
    fn serial_set_preserves_fraction_and_rolls_through_midnight() {
        for (before, after) in [
            (0x1866_3023_5959, 0x1860_3100_0000), // June has 31 days in the pin.
            (0x1865_3123_5959, 0x1876_0100_0000),
            (0x2021_3123_5959, 0x2022_3200_0000),
            (0x99c6_3123_5959, 0x0010_0100_0000),
        ] {
            let mut rtc = Calendar::verification();
            command(&mut rtc, HZ - 1, 1);
            send(&mut rtc, HZ - 1, before, 48);
            command(&mut rtc, HZ - 1, 2);
            assert_eq!(rtc.read(HZ) >> 1, 1); // Set still exposes the old LSB.
            assert_eq!(snapshot(&mut rtc, HZ), after);
        }
    }

    #[test]
    fn time_read_packs_non_decimal_digits_in_two_words_not_individual_bytes() {
        let mut rtc = Calendar::verification();
        command(&mut rtc, 0, 1);
        send(&mut rtc, 0, 0xfa64_fafa_fafa, 48);
        command(&mut rtc, 0, 2);
        // FA decodes to 160. Its packed 0x100 overlaps the next field,
        // except at the day (32-bit boundary) and year (shifted out).
        assert_eq!(snapshot(&mut rtc, 0), 0x0064_0101_0100);
    }

    #[test]
    fn restore_rejects_unknown_output_and_pulse_modes() {
        let mut bytes = [0; 64];
        let mut writer = Writer::new(&mut bytes);
        Calendar::verification().save(&mut writer).unwrap();
        let end = writer.position();
        // The last two bytes select the output, then the pulse mode.
        for index in [end - 2, end - 1] {
            assert!(Calendar::load(&mut Reader::new(&bytes), 0).is_ok());
            let mode = std::mem::replace(&mut bytes[index], 3);
            assert!(Calendar::load(&mut Reader::new(&bytes), 0).is_err());
            bytes[index] = mode;
        }
    }

    #[test]
    fn scan_restores_partial_shift_edge_history_and_pulse_deadline() {
        let mut rtc = Calendar::verification();
        command(&mut rtc, 0, 12);
        command(&mut rtc, 0, 1);
        let date = 0x2353_1709_2846;
        send(&mut rtc, 93_749, date, 23);
        let mut bytes = [0; 32];
        rtc.save(&mut Writer::new(&mut bytes)).unwrap();
        let mut restored = Calendar::load(&mut Reader::new(&bytes), 93_749).unwrap();
        for chip in [&mut rtc, &mut restored] {
            chip.write(93_749, CLK); // already high, not another bit
            assert_eq!(chip.read(93_749) & 1, 1);
            assert_eq!(chip.read(187_500) & 1, 0);
            send(chip, 187_500, date >> 23, 25);
            command(chip, 187_500, 2);
            assert_eq!(snapshot(chip, HZ), date + 1);
        }
        bytes[22] = 0; // TP cannot be low while forced high until wrap.
        assert!(Calendar::load(&mut Reader::new(&bytes), 93_749).is_err());
    }

    #[test]
    fn host_and_watchdog_resets_preserve_the_interval_on_the_main_bus() {
        use crate::mvs::{Boot, Inputs, ProgramBus};

        let mut program = ProgramBus::self_test();
        let mut words: Vec<u16> = vec![
            0x13f9, 0x0033, 0xffff, 0x0010, 1, // MOVE.B mirrored coin/RTC port,RAM+1
        ];
        // Select a one-second interval and force TP high until wrap. Use
        // both aliases and widths; the first read after reset must see TP.
        for code in [8, 12] {
            for bit in 0..4 {
                let data = (code >> bit) & 1;
                words.extend([0x13fc, data, 0x0038, 0x0051]);
                words.extend([0x33fc, data | 2, 0x0038, 0xffd0]);
            }
            words.extend([0x13fc, 4, 0x0038, 0x0051]);
        }
        words.push(0x60fe); // BRA here; no watchdog kicks
        for (slot, word) in program.bios[0x80..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(words)
        {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        let mut boot = Boot::verification(program);
        boot.advance(Inputs::default()).unwrap();
        assert_eq!(boot.system_ram()[0] & 0xc0, 0);
        boot.reset();
        boot.advance(Inputs::default()).unwrap();
        assert_eq!(boot.system_ram()[0] & 0xc0, 0x40);
        for _ in 0..10 {
            if boot.advance(Inputs::default()).unwrap().watchdog_reset {
                assert_eq!(boot.system_ram()[0] & 0xc0, 0x40);
                return;
            }
        }
        panic!("expected watchdog reset");
    }

    #[test]
    fn pulse_periods_truncate_and_stop_and_reset_preserve_phase() {
        let mut rtc = Calendar::verification();
        command(&mut rtc, 0, 7); // 4096 Hz: 2929 cycles, half at 1464.
        assert_eq!(rtc.read(1463), 0);
        assert_eq!(rtc.read(1464), 1);
        command(&mut rtc, 1500, 14);
        assert_eq!(rtc.read(3000), 1);
        command(&mut rtc, 3000, 13);
        assert_eq!(rtc.read(4428), 1);
        assert_eq!(rtc.read(4429), 0);
        command(&mut rtc, 4500, 12);
        assert_eq!(rtc.read(4500), 1);
        assert_eq!(rtc.read(7358), 0);
        command(&mut rtc, 8000, 8);
        assert_eq!(rtc.read(8000 + HZ / 2 - 1) & 1, 0);
        assert_eq!(rtc.read(8000 + HZ / 2) & 1, 1);
    }
}
