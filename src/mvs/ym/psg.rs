//! YM2610 SSG at the MVS pilot's internal sample rate, before route gain.
//!
//! Behavioral port from libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/snd/{ay8910.c, fm.c, burn_ym2610.cpp} and drv/neogeo/neo_run.cpp.
//! See LICENSE-FBNeo for terms and notices (Team FB Neo © 2004–2025,
//! Final Burn © 2001 Dave, MAME and contributors). MAME AY-3-8910/YM2149:
//! Ville Hallik, Michael Cuddy, Tatsuyuki Satoh, Fabrice Frances, Nicola
//! Salmoria; FBNeo modifications include dink.
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

const SAMPLE: u64 = 1 << 15;
const RATE: u64 = 8_000_000 / 144;
const CLOCK: u64 = 8_000_000 / 4;
// AY8910_set_clock uses the same rounding bias even for the noise divider.
const TICK: u64 = (SAMPLE * RATE * 8 + CLOCK / 2) / CLOCK;
const NOISE_TICK: u64 = (SAMPLE * RATE * 8 + CLOCK / 2) / (CLOCK / 2);

const LEVEL: [u64; 32] = {
    let mut table = [0; 32];
    let mut amplitude = 32767.0;
    let mut index = 31;
    while index > 0 {
        table[index] = (amplitude + 0.5) as u64;
        amplitude /= 1.188_502_227; // 1.5 dB
        index -= 1;
    }
    table
};

#[derive(Clone, Default)]
struct Divider {
    period: u64,
    left: u64,
}

impl Divider {
    fn tune(&mut self, period: u64) {
        // A deferred edge temporarily exceeds the period only inside render:
        // the same full segment is consumed before any register can retune it.
        let elapsed = self.period - self.left;
        self.period = period;
        self.left = period.saturating_sub(elapsed).max(1);
    }

    // Silent dividers run down only if no edge falls in this entire segment.
    fn defer_edge(&mut self, duration: u64) {
        if self.left <= duration {
            self.left += duration;
        }
    }
}

#[derive(Clone, Default)]
struct Tone {
    divider: Divider,
    high: bool,
}

impl Tone {
    fn high_time(&mut self, mut span: u64) -> u64 {
        let mut total = 0;
        while span != 0 {
            let part = span.min(self.divider.left);
            if self.high {
                total += part;
            }
            span -= part;
            self.divider.left -= part;
            if self.divider.left == 0 {
                self.high = !self.high;
                self.divider.left = self.divider.period;
            }
        }
        total
    }
}

#[derive(Clone, Default)]
struct Envelope {
    divider: Divider,
    phase: u8,
    shape: u8,
}

impl Envelope {
    fn restart(&mut self, shape: u8) {
        self.shape = match shape & 15 {
            0..=3 => 9,  // decay to silence
            4..=7 => 15, // rise then drop to silence
            other => other,
        };
        self.phase = 0;
        self.divider.left = self.divider.period;
    }

    fn sample(&mut self) -> u64 {
        let hold = self.shape & 1 != 0;
        if !hold || self.phase < 32 {
            let mut span = SAMPLE;
            while span >= self.divider.left {
                span -= self.divider.left;
                self.divider.left = self.divider.period;
                self.phase = (self.phase + 1) & 63;
            }
            self.divider.left -= span;
            if hold {
                self.phase = self.phase.min(32);
            }
        }
        // The second ramp of an alternating shape repeats the endpoint.
        // Held shapes stop on the last level, optionally inverted.
        let second = self.phase >= 32;
        let ascending = (self.shape & 4 != 0) ^ (second && self.shape & 2 != 0);
        let position = if hold && second { 31 } else { self.phase & 31 };
        LEVEL[usize::from(if ascending { position } else { 31 - position })]
    }
}

#[derive(Clone)]
pub(super) struct Psg {
    tone: [Tone; 3],
    noise: Divider,
    lfsr: u32,
    envelope: Envelope,
    mixer: u8,
    volume: [u8; 3],
    tone_period: [u16; 3],
    envelope_period: u16,
}

impl Divider {
    registers!(period, left);

    fn load(&mut self, r: &mut Reader<'_>, unit: u64, max: u64) -> Result<(), CoreError> {
        self.load_registers(r)?;
        if !self.period.is_multiple_of(unit)
            || self.period > unit * max
            || !(1..=self.period).contains(&self.left)
        {
            return Err("invalid PSG divider".into());
        }
        Ok(())
    }
}

impl Psg {
    registers!(lfsr, mixer, volume, tone_period, envelope_period);

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        for tone in &self.tone {
            tone.divider.save_registers(w)?;
            w.write(&tone.high)?;
        }
        self.noise.save_registers(w)?;
        self.envelope.divider.save_registers(w)?;
        w.write(&[self.envelope.phase, self.envelope.shape])
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.load_registers(r)?;
        if !(1..=0x1ffff).contains(&self.lfsr)
            || self.volume.iter().any(|&v| v > 31)
            || self.tone_period.iter().any(|&v| v > 4095)
        {
            return Err("invalid PSG registers".into());
        }
        for (tone, period) in self.tone.iter_mut().zip(self.tone_period) {
            tone.divider.load(r, u64::from(period.max(1)) * TICK, 1)?;
            tone.high = r.read()?;
        }
        self.noise.load(r, NOISE_TICK, 31)?;
        self.envelope
            .divider
            .load(r, (u64::from(self.envelope_period) * TICK).max(TICK / 2), 1)?;
        [self.envelope.phase, self.envelope.shape] = r.read::<[u8; 2]>()?;
        if self.envelope.phase > 63 || !(8..=15).contains(&self.envelope.shape) {
            return Err("invalid PSG envelope".into());
        }
        Ok(())
    }
}

impl Psg {
    pub(super) fn new() -> Self {
        let mut chip = Self {
            tone: Default::default(),
            noise: Divider::default(),
            lfsr: 1,
            envelope: Envelope::default(),
            mixer: 0,
            volume: [0; 3],
            tone_period: [0; 3],
            envelope_period: 0,
        };
        chip.reset();
        chip
    }

    pub(super) fn reset(&mut self) {
        self.lfsr = 1;
        for tone in &mut self.tone {
            tone.high = false;
        }
        // Warm reset retunes in register order, preserving elapsed time.
        for addr in 0..=13 {
            self.write(addr, 0);
        }
    }

    /// The caller flushes the old segment before a changed write or any
    /// shape write, comparing raw data against the masked readback latch.
    pub(super) fn write(&mut self, addr: u8, value: u8) {
        match addr {
            0..=5 => {
                let channel = usize::from(addr / 2);
                let period = &mut self.tone_period[channel];
                let mut bytes = period.to_le_bytes();
                bytes[usize::from(addr & 1)] = value;
                *period = u16::from_le_bytes(bytes) & 0xfff;
                self.tone[channel]
                    .divider
                    .tune(u64::from((*period).max(1)) * TICK);
            }
            6 => self.noise.tune(u64::from((value & 31).max(1)) * NOISE_TICK),
            7 => self.mixer = value,
            8..=10 => self.volume[usize::from(addr - 8)] = value & 31,
            11 | 12 => {
                let mut bytes = self.envelope_period.to_le_bytes();
                bytes[usize::from(addr - 11)] = value;
                self.envelope_period = u16::from_le_bytes(bytes);
                self.envelope
                    .divider
                    .tune((u64::from(self.envelope_period) * TICK).max(TICK / 2));
            }
            13 => self.envelope.restart(value),
            _ => {} // no audio from I/O ports
        }
    }

    /// One AY8910Update segment. Do not subdivide across silent dividers.
    pub(super) fn render(&mut self, dest: &mut [i16]) {
        if dest.is_empty() {
            return;
        }
        let duration = dest.len() as u64 * SAMPLE;
        for (i, tone) in self.tone.iter_mut().enumerate() {
            let disabled = self.mixer & (1 << i) != 0;
            tone.high |= disabled;
            if disabled || self.volume[i] == 0 {
                tone.divider.defer_edge(duration);
            }
        }
        if self.mixer & 0x38 == 0x38 {
            self.noise.defer_edge(duration);
        }
        for sample in dest {
            let mut high = [0; 3];
            let mut span = SAMPLE;
            while span != 0 {
                let part = span.min(self.noise.left);
                for (i, tone) in self.tone.iter_mut().enumerate() {
                    let time = tone.high_time(part);
                    if self.lfsr & 1 != 0 || self.mixer & (8 << i) != 0 {
                        high[i] += time;
                    }
                }
                span -= part;
                self.noise.left -= part;
                if self.noise.left == 0 {
                    // Galois form: the low bit is also the noise gate.
                    self.lfsr = (self.lfsr >> 1) ^ ((self.lfsr & 1) * 0x12000);
                    self.noise.left = self.noise.period;
                }
            }
            // End-of-sample envelope; truncate each DAC separately before mixing.
            let envelope = self.envelope.sample();
            let mut sum = 0;
            for (time, volume) in high.into_iter().zip(self.volume) {
                let level = match volume {
                    0 => 0,
                    1..=15 => LEVEL[usize::from(volume) * 2 + 1],
                    _ => envelope,
                };
                sum += time * level / SAMPLE;
            }
            *sample = sum.min(i16::MAX as u64) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Psg;

    #[test]
    fn reject_locked_or_oversized_noise_registers() {
        let mut chip = Psg::new();
        for invalid in [0, 1 << 17] {
            chip.lfsr = invalid;
            let mut bytes = [0; 256];
            chip.save(&mut super::Writer::new(&mut bytes)).unwrap();
            assert!(Psg::new().load(&mut super::Reader::new(&bytes)).is_err());
        }
    }

    #[test]
    fn reject_stalled_and_overrunning_dividers_before_synthesis() {
        let mut chip = Psg::new();
        for invalid in [0, chip.noise.period + 1] {
            chip.noise.left = invalid;
            let mut bytes = [0; 256];
            chip.save(&mut super::Writer::new(&mut bytes[..])).unwrap();
            assert!(
                Psg::new()
                    .load(&mut super::Reader::new(&bytes[..]))
                    .is_err()
            );
        }
    }

    fn samples<const N: usize>(chip: &mut Psg) -> [i16; N] {
        let mut out = [-1; N];
        chip.render(&mut out);
        out
    }

    #[test]
    fn silent_segment_consumes_the_deferral_before_retuning() {
        let mut chip = Psg::new();
        chip.write(7, 0x3f);
        for period in [2, 1, 4, 1] {
            assert_eq!(samples(&mut chip), [0]);
            chip.write(0, period);
            chip.write(6, period);
        }
        chip.write(7, 0x38);
        chip.write(8, 15);
        for (i, sample) in samples::<4>(&mut chip).into_iter().enumerate() {
            let start = i * 32768;
            let high = (start..start + 32768).filter(|t| t / 7282 % 2 == 0).count();
            assert_eq!(sample, (high * 32767 / 32768) as i16);
        }
    }

    #[test]
    fn fractional_edges_and_zero_period_alias() {
        for period in [0, 1] {
            let mut chip = Psg::new();
            chip.write(0, period);
            chip.write(1, 0xf0);
            chip.write(7, 0x38);
            chip.write(8, 0xef);
            assert_eq!(
                samples(&mut chip),
                [14563, 14563, 18201, 18203, 14567, 14563, 18197, 18203]
            );
        }
    }

    #[test]
    fn noise_only_and_disabled_noise_phase() {
        let mut chip = Psg::new();
        chip.write(7, 0x3f);
        chip.write(6, 0xe1);
        assert_eq!(samples(&mut chip), [0; 20]);
        chip.write(7, 0x37);
        chip.write(8, 15);
        assert_eq!(
            samples(&mut chip),
            [14563, 0, 0, 0, 0, 0, 14563, 14555, 7, 0]
        );
    }

    #[test]
    fn generated_mixed_gate_matches_single_unit_integration() {
        // A slow independent clock: Fibonacci output recurrence of the
        // 17-bit noise generator, with its initial 17 output bits.
        let mut bits = [false; 128];
        bits[0] = true;
        bits[14] = true;
        for i in 17..bits.len() {
            bits[i] = bits[i - 17] ^ bits[i - 14];
        }
        for (tone, noise) in [(1, 1), (3, 2), (17, 3)] {
            let mut chip = Psg::new();
            chip.write(2, tone);
            chip.write(6, noise);
            chip.write(9, 15);
            let block = samples::<48>(&mut chip);
            for (i, actual) in block.into_iter().enumerate() {
                let start = i * 32768;
                let high = (start..start + 32768)
                    .filter(|t| {
                        (t / (7282 * usize::from(tone))) & 1 != 0
                            && bits[t / (14564 * usize::from(noise))]
                    })
                    .count();
                assert_eq!(actual, (high * 32767 / 32768) as i16, "sample {i}");
            }
        }
    }

    #[test]
    fn dac_truncation_precedes_sum_and_clip() {
        let mut chip = Psg::new();
        chip.write(7, 0x38);
        for addr in 8..=10 {
            chip.write(addr, 1);
        }
        assert_eq!(samples(&mut chip), [3 * 115]);
        chip.write(7, 0x3f);
        assert_eq!(samples(&mut chip), [3 * 260]);
        chip.write(10, 15);
        assert_eq!(samples(&mut chip), [32767]);
    }

    #[test]
    fn all_shapes_after_first_wrap_and_retrigger() {
        // Period one: 35 steps by the eighth sample, 71 by the sixteenth.
        let second = [
            0, 0, 0, 0, 0, 0, 0, 0, 19518, 0, 260, 32767, 260, 32767, 19518, 0,
        ];
        for shape in 0..16 {
            let mut chip = Psg::new();
            chip.write(7, 0x3f);
            chip.write(9, 16);
            chip.write(11, 1);
            chip.write(13, shape);
            let block = samples::<16>(&mut chip);
            assert_eq!(block[7], second[usize::from(shape)], "shape {shape}");
            assert_eq!(
                block[15],
                match shape {
                    8 | 10 => 9782,
                    12 | 14 => 519,
                    11 | 13 => 32767,
                    _ => 0,
                }
            );
            chip.write(13, shape);
            assert_eq!(samples(&mut chip), block);
        }
    }

    #[test]
    fn envelope_zero_is_half_a_tick_even_with_no_listeners() {
        let mut chip = Psg::new();
        chip.write(7, 0x3f);
        chip.write(13, 12);
        assert_eq!(samples(&mut chip), [0]);
        chip.write(10, 0x1f);
        assert_eq!(samples(&mut chip), [2920]); // 17 steps
    }

    #[test]
    fn silent_segment_defers_only_edges_within_it() {
        let mut chip = Psg::new();
        chip.write(7, 0x38);
        chip.write(0, 5);
        assert_eq!(samples(&mut chip), [0]); // 3642 left
        assert_eq!(samples(&mut chip), [0; 3]); // still 3642
        chip.write(8, 15);
        assert_eq!(samples(&mut chip), [29125, 7283]);
    }

    #[test]
    fn warm_reset_shortens_period_without_erasing_elapsed_ticks() {
        let mut chip = Psg::new();
        chip.write(0, 5);
        chip.write(7, 0x38);
        chip.write(8, 15);
        assert_eq!(samples(&mut chip), [0]);
        chip.reset();
        chip.write(7, 0x38);
        chip.write(8, 15);
        // The first edge is one unit away rather than a full period.
        assert_eq!(samples(&mut chip), [18202]);
    }
}
