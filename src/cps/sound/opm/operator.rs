//! OPM operator with ten-bit attenuation, with separate key sources.

use super::measurements::OCTAVE;
use crate::yamaha::{self, Wave};

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

pub(super) struct Operator {
    phase: u32,
    step: u32,
    tuning: u8,
    coarse: u8,
    keys: u8,
    stage: Stage,
    envelope: i32,
    total: i32,
    modulation: bool,
    sustain: i32,
    shift: u8,
    rates: [u8; 4],
}

impl Default for Operator {
    fn default() -> Self {
        Self {
            phase: 0,
            step: 0,
            tuning: 0,
            coarse: 0,
            keys: 0,
            stage: Stage::Off,
            envelope: 1023,
            total: 0,
            modulation: false,
            sustain: 0,
            shift: 5,
            rates: [0, 0, 0, 2],
        }
    }
}

impl Operator {
    // The phase step is derived from the channel and slot settings.
    registers!(
        phase, tuning, coarse, keys, envelope, total, modulation, sustain, shift, rates
    );
    pub fn save(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        w.write(&(self.stage as u8))
    }

    pub fn load(
        &mut self,
        r: &mut retroflux_state::Reader<'_>,
    ) -> Result<(), retroflux_sdk::CoreError> {
        self.load_registers(r)?;
        self.stage = match r.read::<u8>()? {
            0 => Stage::Attack,
            1 => Stage::Decay,
            2 => Stage::Sustain,
            3 => Stage::Release,
            4 => Stage::Off,
            _ => return Err("invalid OPM stage".into()),
        };
        if self.tuning > 127
            || self.coarse > 3
            || self.keys > 3
            || !(0..=1023).contains(&self.envelope)
            || !(0..=1016).contains(&self.total)
            || self.total % 8 != 0
            || (!(0..=448).contains(&self.sustain) && self.sustain != 992)
            || self.sustain % 32 != 0
            || !(2..=5).contains(&self.shift)
            || self.rates.iter().any(|&v| v > 62 || v % 2 != 0)
            || self.rates[3] % 4 != 2
        {
            return Err("invalid OPM operator".into());
        }
        Ok(())
    }

    pub fn write(&mut self, reg: u8, v: u8) {
        let rate = (v & 31) * 2;
        match reg & 0xe0 {
            0x40 => self.tuning = v & 127,
            0x60 => self.total = i32::from(v & 127) * 8,
            0x80 => {
                self.shift = 5 - (v >> 6);
                self.rates[0] = rate;
            }
            0xa0 => {
                self.modulation = v & 128 != 0;
                self.rates[1] = rate;
            }
            0xc0 => {
                self.coarse = v >> 6;
                self.rates[2] = rate;
            }
            _ => {
                self.sustain = if v >= 240 {
                    992
                } else {
                    i32::from(v >> 4) * 32
                };
                self.rates[3] = 2 + 4 * (v & 15);
            }
        }
    }

    fn pitch(&self, code: u8, index: i32) -> u32 {
        // The calibration is at octave two. Quantize to 10 fractional
        // bits after octave division, before adding signed fine detune.
        let spread = [0, 384, 500, 608][usize::from(self.coarse)];
        let note = (index + spread).clamp(0, 8 * 768 - 1) as usize;
        let base = (u32::from(OCTAVE[note % 768]) << (note / 768)) >> 2;
        let fine = yamaha::detune(code >> 2, self.tuning >> 4);
        let multiple = (2 * u32::from(self.tuning & 15)).max(1);
        (base * 64).wrapping_add_signed(fine) * multiple / 2
    }

    pub fn tune(&mut self, code: u8, index: i32) {
        self.step = self.pitch(code, index);
    }

    pub fn advance(&mut self, code: u8, index: i32, pm: i32) {
        let step = if pm == 0 {
            self.step
        } else {
            self.pitch(code, index + pm)
        };
        self.phase = self.phase.wrapping_add(step);
    }

    pub fn key(&mut self, source: u8, on: bool, code: u8, tick: u32) {
        if on {
            if self.keys == 0 {
                self.phase = 0;
                self.stage = Stage::Attack;
                self.clock(code, tick, true);
            }
            self.keys |= source;
        } else if self.keys & source != 0 {
            self.keys &= !source;
            if self.keys == 0 && self.stage != Stage::Off {
                self.stage = Stage::Release;
            }
        }
    }

    pub fn clock(&mut self, code: u8, tick: u32, immediate: bool) {
        if self.stage == Stage::Off {
            return;
        }
        if self.stage == Stage::Decay && self.envelope >= self.sustain {
            self.stage = Stage::Sustain;
        }
        let base = self.rates[self.stage as usize];
        let rate = if base == 0 {
            0
        } else {
            base + (code >> self.shift)
        };
        let attack = self.stage == Stage::Attack;
        let Some(delta) = yamaha::increment(rate, tick, attack, immediate) else {
            return;
        };
        if attack {
            self.envelope -= ((self.envelope + 1) * delta + 15) / 16;
            if self.envelope <= 0 {
                self.envelope = 0;
                self.stage = Stage::Decay;
            }
        } else {
            self.envelope += delta;
            if self.stage == Stage::Decay && self.envelope >= self.sustain {
                self.stage = Stage::Sustain;
            }
            if self.envelope >= 1023 {
                self.envelope = 1023;
                self.stage = Stage::Off;
            }
        }
    }

    pub fn sample(&self, wave: &Wave, offset: i32, am: i32, noise: Option<i32>) -> i32 {
        let level = self.envelope + self.total + if self.modulation { am } else { 0 };
        if let Some(sign) = noise {
            return sign * 2 * (1023 - level).max(0);
        }
        if level >= 13 * 64 {
            return 0;
        }
        wave.sample(((self.phase >> 16) as i32 + offset) as usize, level)
    }
}
