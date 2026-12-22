//! Pitch in register units; phase in 16.16 sine steps. The integer stream
//! rate gives a clock ratio of 100000/99999, not unity.

const fn scaled(n: u32) -> u32 {
    n + n / 99_999
}

#[derive(Clone, Copy)]
pub(super) struct Pitch(pub(super) u16);

impl Pitch {
    pub(super) fn increment(self, tuning: u8, offset: i32) -> (u32, u8) {
        // Vibrato has one extra bit of precision and can carry into block.
        let pitch = (2 * i32::from(self.0) + offset) as u32;
        let block = (pitch >> 12 & 7) as u8;
        let number = pitch & 4095;
        let code = block * 4
            + match number >> 8 {
                0..=6 => 0,
                7 => 1,
                8 => 2,
                _ => 3,
            };
        let base = scaled(number << 11) >> (7 - block);
        let mut step = base as i32 + detune(code, tuning >> 4 & 7);
        if step < 0 {
            step += scaled(1 << 23) as i32;
        }
        let multiplier = u32::from(tuning & 15);
        (step as u32 * (multiplier * 2).max(1) / 2, code)
    }

    pub(super) fn modulation(self, depth: u8, pm: u8) -> i32 {
        if depth == 0 {
            return 0;
        }
        let x = i32::from((pm & 15).min(15 - (pm & 15)));
        // Quarter-cycle displacement of FNUM bit 10. Lower bits contribute
        // individually truncated fractions, not a single rounded product.
        let peak_bit = match depth {
            1 => x / 4 * 4,
            2 => x / 3 * 4,
            3 => x / 2 * 4,
            4 => (x / 2 + i32::from(x % 4 == 3)) * 4,
            _ => (x - i32::from(x == 1 || x >= 5)) << (depth - 3),
        };
        let mut bits = self.0 >> 4 & 127;
        let mut delta = 0;
        while bits != 0 {
            delta += peak_bit >> (6 - bits.trailing_zeros());
            bits &= bits - 1;
        }
        if pm & 16 != 0 { -delta } else { delta }
    }
}

// floor(2^(n/8)), generated as integer eighth roots to keep the modulated
// pitch path independent of floating-point rounding.
const DETUNE: [i32; 37] = {
    let mut levels = [0; 37];
    let mut root = 1_u64;
    let mut n = 0;
    while n < levels.len() {
        while (root + 1).pow(8) <= 1 << n {
            root += 1;
        }
        levels[n] = root as i32;
        n += 1;
    }
    levels
};

fn detune(code: u8, setting: u8) -> i32 {
    // An octave every eight key codes, with the three curves separated
    // by one octave and half an octave. Clamp before applying the offset.
    let origin = match setting & 3 {
        0 => return 0,
        1 => -4,
        2 => 4,
        _ => 8,
    };
    let exponent = i32::from(code.min(28)) + origin;
    let units = if exponent < 0 {
        0
    } else {
        DETUNE[exponent as usize]
    };
    if setting & 4 != 0 {
        -64 * units
    } else {
        64 * units
    }
}

#[derive(Default)]
pub(super) struct Lfo {
    phase: u32,
    increment: u32,
}

impl Lfo {
    pub(super) fn save(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&[self.phase, self.increment])
    }

    pub(super) fn load(
        &mut self,
        r: &mut retroflux_state::Reader<'_>,
    ) -> retroflux_state::Result<()> {
        [self.phase, self.increment] = r.read::<[u32; 2]>()?;
        Ok(())
    }

    pub(super) fn write(&mut self, value: u8) {
        // Disabling freezes the counter but forces both modulation signals low.
        self.increment = if value & 8 == 0 {
            0
        } else {
            // Register 22 selects the number of OPN samples per triangle step.
            let period = match value & 7 {
                0 => 108,
                1 => 77,
                2 => 71,
                3 => 67,
                4 => 62,
                5 => 44,
                6 => 8,
                _ => 5,
            };
            scaled(1 << 24) / period
        };
    }

    pub(super) fn advance(&mut self) -> (i32, u8) {
        if self.increment == 0 {
            return (0, 0);
        }
        self.phase = self.phase.wrapping_add(self.increment);
        let pos = (self.phase >> 24) as u8 & 127;
        (2 * i32::from(pos.min(127 - pos)), pos >> 2)
    }
}
