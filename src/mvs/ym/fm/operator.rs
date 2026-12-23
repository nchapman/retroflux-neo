//! Source-guided Rust port: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/snd/{fm.c,fm.h,ym2151.c}.
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! Local noncommercial diagnostic. See LICENSE-FBNeo for full terms and notices
//! (Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors),
//! including source and redistribution conditions. See docs/reference.md.

/// Fold the quarter wave and expand the octaves once. The low bit of
/// each log entry selects the sign in the interleaved amplitude table.
pub(super) struct Wave {
    log_sine: [u16; 1024],
    linear: Box<[i16; 8192]>,
}

impl Wave {
    pub(super) fn new() -> Self {
        let quarter: [u16; 256] = std::array::from_fn(|i| {
            let angle = (i as f64 + 0.5) * std::f64::consts::TAU / 1024.0;
            (-256.0 * angle.sin().log2()).round() as u16
        });
        let octave: [i16; 256] = std::array::from_fn(|i| {
            let gain = (-(i as f64 + 1.0) / 256.0).exp2();
            (2048.0 * gain).round() as i16 * 4
        });
        Self {
            log_sine: std::array::from_fn(|pos| {
                let index = if pos & 256 == 0 { pos } else { !pos } & 255;
                2 * quarter[index] + (pos >> 9) as u16
            }),
            linear: Box::new(std::array::from_fn(|i| {
                let magnitude = octave[i >> 1 & 255] >> (i >> 9);
                if i & 1 == 0 { magnitude } else { -magnitude }
            })),
        }
    }

    pub(super) fn sample(&self, pos: usize, attenuation: i32) -> i32 {
        let index = usize::from(self.log_sine[pos & 1023]) + 8 * attenuation as usize;
        // Both signs are zero from octave 13 onward.
        i32::from(self.linear[index.min(8191)])
    }
}

// Address the YM2610 operators by physical
// register order (M1, M2, C1, C2 indices), with phase offsets in sine-table units.
#[inline(always)]
pub(super) fn route(
    algorithm: u8,
    feedback: u8,
    history: &mut [i32; 2],
    delay: &mut i32,
    output: impl Fn(usize, i32) -> i32,
) -> i32 {
    let [older, a] = *history;
    let feedback = if feedback == 0 {
        0
    } else {
        (older + a) >> (10 - feedback)
    };
    *history = [a, output(0, feedback)];
    // The first operator always arrives one sample late. A second delay
    // sits on different edges and retains its value when disconnected.
    let d = *delay;
    let b = output(
        2,
        match algorithm {
            1 | 2 | 7 => 0,
            _ => a >> 1,
        },
    );
    let c = output(
        1,
        match algorithm {
            0..=2 | 5 => d >> 1,
            _ => 0,
        },
    );
    let (next_delay, carriers, modulation) = match algorithm {
        0 => (b, 0, c),
        1 => (a + b, 0, c),
        2 => (b, 0, a + c),
        3 => (b, 0, d + c),
        4 => (d, b, c),
        5 => (a, b + c, a),
        6 => (d, b + c, 0),
        _ => (d, a + b + c, 0),
    };
    *delay = next_delay;
    carriers + output(3, modulation >> 1)
}

/// None means the divider didn't fire; a zero step still tests transitions.
pub(super) fn increment(rate: u8, tick: u32, attacking: bool) -> Option<i32> {
    if rate == 0 {
        return Some(0);
    }
    if attacking && rate >= 62 {
        return Some(16);
    }
    if rate >= 60 {
        return Some(8);
    }
    let octave = rate / 4;
    let shift = 11_u8.saturating_sub(octave);
    if tick & ((1 << shift) - 1) != 0 {
        return None;
    }
    let cycle = tick >> shift & 7;
    let fraction = if rate == 1 { 0 } else { rate & 3 };
    if octave < 12 {
        let extra = match cycle {
            4 => fraction & 1 != 0,
            2 | 6 => fraction >= 2,
            _ => false,
        };
        Some(i32::from(cycle & 1 != 0 || extra))
    } else {
        let double = match fraction {
            1 => cycle & 3 == 3,
            2 => cycle & 1 != 0,
            3 => cycle & 3 != 0,
            _ => false,
        };
        Some(1 << (octave - 12 + u8::from(double)))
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

pub(super) fn detune(code: u8, setting: u8) -> i32 {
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
