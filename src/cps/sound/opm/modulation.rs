//! Independent OPM low-frequency oscillator and percussion noise clocks.

#[derive(Default)]
pub(super) struct Modulation {
    held: bool,
    speed: u8,
    shape: u8,
    amplitude: u8,
    pitch: u8,
    divider: u32,
    phase: u16,
    noise: u8,
    fraction: u32,
    shift: u32,
    pub am: i32,
}

impl Modulation {
    registers!(
        held, speed, shape, amplitude, pitch, divider, phase, noise, fraction, shift, am
    );

    pub fn save(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)
    }

    pub fn load(
        &mut self,
        r: &mut retroflux_state::Reader<'_>,
    ) -> Result<(), retroflux_sdk::CoreError> {
        self.load_registers(r)?;
        if self.shape > 3
            || self.amplitude > 127
            || self.pitch > 127
            || self.divider >= 1 << 18
            || self.phase >= 4096
            || self.fraction >= 65536
            || self.shift >= 1 << 17
            || !(0..=253).contains(&self.am)
        {
            return Err("invalid OPM modulation".into());
        }
        Ok(())
    }

    pub fn write(&mut self, reg: u8, value: u8) {
        match reg {
            1 => {
                self.held = value & 2 != 0;
                if self.held {
                    self.phase &= 15;
                }
            }
            15 => self.noise = value,
            0x18 => self.speed = value,
            0x19 if value & 128 != 0 => self.pitch = value & 127,
            0x19 => self.amplitude = value,
            0x1b => self.shape = value & 3,
            _ => {}
        }
    }

    pub fn sign(&self) -> Option<i32> {
        (self.noise & 128 != 0).then_some(if self.shift & 0x10000 == 0 { -1 } else { 1 })
    }

    pub fn advance(&mut self) -> i32 {
        let period = 32 - (self.noise & 31).min(30);
        self.fraction += (2048 / u32::from(period)) * 64;
        if self.fraction >= 65536 {
            self.fraction -= 65536;
            let bit = 1 ^ (self.shift ^ (self.shift >> 3)) & 1;
            self.shift = (self.shift >> 1) | (bit << 16);
        }
        if !self.held {
            let period = 1 << (18 - (self.speed >> 4));
            self.divider += 1;
            if self.divider >= period {
                self.divider -= period;
                self.phase = (self.phase + 16 + u16::from(self.speed & 15)) & 4095;
            }
        }
        let i = i32::from(self.phase >> 4);
        let (am, pm) = match self.shape {
            0 => (255 - i, if i < 128 { i } else { i - 255 }),
            1 => {
                if i < 128 {
                    (255, 128)
                } else {
                    (0, -128)
                }
            }
            2 => {
                let ramp = 2 * i;
                match i / 64 {
                    0 => (255 - ramp, ramp),
                    1 => (255 - ramp, 255 - ramp),
                    2 => (ramp - 256, 256 - ramp),
                    _ => (ramp - 256, ramp - 511),
                }
            }
            _ => {
                let value = i32::from(super::measurements::RANDOM[i as usize]);
                (value, value - 128)
            }
        };
        self.am = am * i32::from(self.amplitude) / 128;
        pm * i32::from(self.pitch) / 128
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_pitch_is_bipolar_for_every_waveform_and_phase() {
        for shape in 0..4 {
            let mut lfo = Modulation {
                shape,
                amplitude: 127,
                pitch: 127,
                ..Default::default()
            };
            for i in 0..256 {
                lfo.phase = i << 4;
                let pm = lfo.advance();
                assert!((-127..=127).contains(&pm));
                assert!((0..=253).contains(&lfo.am));
            }
        }
    }
}
