//! One attenuation counter per operator, clocked against the global EG tick.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

const SILENT: i32 = 1023;
pub(super) const QUIET: i32 = 13 * 64;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

#[derive(Clone)]
pub(super) struct Envelope {
    pub(super) keyed: bool,
    stage: Stage,
    volume: i32,
    output: i32,
    total: i32,
    sustain: i32,
    am: bool,
    shape: u8,
    polarity: u8,
    shift: u8,
    key_rate: u8,
    rates: [u8; 4],
    effective: [u8; 4],
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            keyed: false,
            stage: Stage::Off,
            volume: SILENT,
            output: SILENT,
            total: 0,
            sustain: 0,
            am: false,
            shape: 0,
            polarity: 0,
            shift: 3,
            key_rate: 0,
            rates: [0, 0, 0, 2],
            effective: [0, 0, 0, 2],
        }
    }
}

impl Envelope {
    registers!(
        keyed, volume, output, total, sustain, am, shape, polarity, shift, key_rate, rates,
        effective
    );

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        w.write(&(self.stage as u8))
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.load_registers(r)?;
        self.stage = match r.read::<u8>()? {
            0 => Stage::Attack,
            1 => Stage::Decay,
            2 => Stage::Sustain,
            3 => Stage::Release,
            4 => Stage::Off,
            _ => return Err("invalid FM stage".into()),
        };
        // SSG hold can wrap the volume counter; it is not a ten-bit latch.
        if self.shift > 3
            || self.shape > 15
            || self.polarity > 3
            || self.key_rate > 31
            || !(0..=1016).contains(&self.total)
            || !(0..=992).contains(&self.sustain)
            || self.rates.iter().any(|&v| v > 62)
            || self.effective.iter().any(|&v| v > 93)
        {
            return Err("invalid FM envelope".into());
        }
        Ok(())
    }
}

impl Envelope {
    pub(super) fn reset(&mut self) {
        // reset_channels stops the EG without sending a key-off. KSR is
        // refreshed at the next render, not by the reset register writes.
        self.stage = Stage::Off;
        self.volume = SILENT;
        self.output = SILENT;
    }

    pub(super) fn ssg(&self) -> bool {
        self.shape & 8 != 0
    }
    pub(super) fn dormant(&self) -> bool {
        self.stage == Stage::Off
            && self.volume == SILENT
            && (QUIET..=SILENT + 1016).contains(&self.output)
    }

    pub(super) fn attenuation(&self, am: i32) -> i32 {
        self.output.wrapping_add(if self.am { am } else { 0 })
    }

    pub(super) fn key(&mut self, on: bool, variant: bool) {
        if self.keyed == on {
            return;
        }
        self.keyed = on;
        if on {
            self.polarity = (self.shape & 4) >> 1;
            if variant && self.effective[0] >= 62 {
                self.volume = 0;
                self.stage = Stage::Decay;
            } else {
                self.stage = Stage::Attack;
            }
        } else if self.stage != Stage::Off {
            self.stage = Stage::Release;
        }
    }

    /// Returns whether key scaling needs a frequency refresh.
    pub(super) fn write(&mut self, group: u8, value: u8, variant: bool) -> bool {
        let mut dirty = false;
        match group {
            4 => self.total = i32::from(value & 127) * 8,
            5..=8 => {
                let index = usize::from(group - 5);
                self.rates[index] = (value & 31) * 2;
                match group {
                    5 => {
                        let shift = 3 - (value >> 6);
                        dirty = self.shift != shift;
                        self.shift = shift;
                    }
                    6 => self.am = value & 128 != 0,
                    8 => {
                        let level = value >> 4;
                        self.sustain = if level == 15 {
                            992
                        } else {
                            i32::from(level) * 32
                        };
                        self.rates[index] = (value & 15) * 4 + 2;
                    }
                    _ => {}
                }
                self.refresh(index, variant);
            }
            9 => {
                self.shape = value & 15;
                self.polarity = (value & 4) >> 1;
            }
            _ => {}
        }
        dirty
    }

    pub(super) fn scale(&mut self, code: u8, variant: bool) {
        let rate = code >> self.shift;
        if self.key_rate != rate {
            self.key_rate = rate;
            for index in 0..4 {
                self.refresh(index, variant);
            }
        }
    }

    fn refresh(&mut self, index: usize, variant: bool) {
        let base = self.rates[index];
        let rate = base + self.key_rate;
        self.effective[index] = match rate {
            _ if base == 0 => 0,
            // The alternate EG selects coarser patterns for the slowest rates.
            2..=3 if variant => 1, // reserved code for octave zero, pattern zero
            4..=7 if variant => rate & !1,
            _ => rate,
        };
    }

    pub(super) fn advance(&mut self, tick: u32, phase: &mut u32, variant: &mut bool) {
        let ssg = self.shape & 8 != 0;
        let mut flip = 0;
        if self.stage != Stage::Off {
            let rate = self.effective[self.stage as usize];
            let step = super::operator::increment(rate, tick, self.stage == Stage::Attack);
            match self.stage {
                Stage::Attack => {
                    if let Some(step) = step {
                        // In alternate mode a sustained SSG hold can keep
                        // counting indefinitely. Preserve 32-bit arithmetic.
                        let delta = (!self.volume).wrapping_mul(step) >> 4;
                        self.volume = self.volume.wrapping_add(delta);
                        if self.volume <= 0 {
                            self.volume = 0;
                            self.stage = Stage::Decay;
                        }
                    }
                }
                Stage::Decay => {
                    self.volume =
                        self.volume
                            .wrapping_add(scaled(step.unwrap_or(0), ssg, *variant));
                    if (*variant || step.is_some()) && self.volume >= self.sustain {
                        if *variant {
                            self.volume = self.sustain;
                        }
                        self.stage = Stage::Sustain;
                    }
                }
                Stage::Sustain => {
                    if let Some(step) = step {
                        self.volume = self.volume.wrapping_add(scaled(step, ssg, *variant));
                        if !ssg {
                            self.volume = self.volume.min(SILENT);
                        } else if self.volume >= QUIET {
                            flip = self.repeat(phase, *variant);
                        }
                    }
                }
                Stage::Release => {
                    if let Some(step) = step {
                        *variant |= ssg;
                        self.volume = self.volume.wrapping_add(scaled(step, ssg, *variant));
                        if self.volume >= SILENT {
                            self.volume = SILENT;
                            self.stage = Stage::Off;
                        }
                    }
                }
                Stage::Off => unreachable!(),
            }
        }
        // TL and shape changes become audible only on the envelope clock.
        let inverted =
            ssg && self.polarity & 2 != 0 && !matches!(self.stage, Stage::Release | Stage::Off);
        self.output = self.total.wrapping_add(if inverted {
            self.volume ^ SILENT
        } else {
            self.volume
        });
        self.polarity ^= flip;
    }

    fn repeat(&mut self, phase: &mut u32, variant: bool) -> u8 {
        if !variant {
            self.volume = SILENT;
        }
        if self.shape & 1 != 0 {
            return if self.polarity & 1 == 0 {
                self.shape & 3
            } else {
                0
            };
        }
        *phase = 0;
        self.stage = Stage::Attack;
        if !variant {
            self.volume = 511;
        } else if self.effective[0] >= 62 {
            self.volume = 0;
            self.stage = if self.sustain == 0 {
                Stage::Sustain
            } else {
                Stage::Decay
            };
        }
        self.shape & 2
    }
}

fn scaled(step: i32, ssg: bool, variant: bool) -> i32 {
    if !ssg {
        step
    } else if variant {
        6 * step
    } else {
        4 * step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_accepts_every_stage_and_rejects_impossible_registers() {
        let save = |envelope: &Envelope| {
            let mut bytes = [0; 64];
            let mut writer = Writer::new(&mut bytes);
            envelope.save(&mut writer).unwrap();
            let end = writer.position();
            (bytes, end)
        };
        for stage in [
            Stage::Attack,
            Stage::Decay,
            Stage::Sustain,
            Stage::Release,
            Stage::Off,
        ] {
            let source = Envelope {
                stage,
                ..Envelope::default()
            };
            let mut restored = Envelope::default();
            let (mut bytes, end) = save(&source);
            restored.load(&mut Reader::new(&bytes)).unwrap();
            assert!(restored.stage == stage);
            bytes[end - 1] = 5;
            assert!(restored.load(&mut Reader::new(&bytes)).is_err());
        }
        let cases: [fn(&mut Envelope); 10] = [
            |e| e.shift = 4,
            |e| e.shape = 16,
            |e| e.polarity = 4,
            |e| e.key_rate = 32,
            |e| e.total = 1017,
            |e| e.total = -1,
            |e| e.sustain = 993,
            |e| e.sustain = -1,
            |e| e.rates[3] = 63,
            |e| e.effective[0] = 94,
        ];
        for (i, corrupt) in cases.into_iter().enumerate() {
            let mut envelope = Envelope::default();
            corrupt(&mut envelope);
            let (bytes, _) = save(&envelope);
            assert!(
                Envelope::default().load(&mut Reader::new(&bytes)).is_err(),
                "case {i}"
            );
        }
    }
}
