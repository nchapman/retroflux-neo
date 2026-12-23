//! Source-guided Rust port: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/{snd/{fm.c,fm.h,ym2151.c},burn_sound.cpp}.
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! Local noncommercial diagnostic. See LICENSE-FBNeo for full terms and notices
//! (Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors),
//! including source and redistribution conditions. See docs/reference.md.

/// Quarter-wave log attenuation and one octave of linear amplitudes. Only
/// initialization uses floating point; sign and octave are applied separately.
pub(crate) struct Wave {
    log_sine: [i32; 256],
    linear: [i32; 256],
}

impl Wave {
    pub(crate) fn new() -> Self {
        Self {
            log_sine: std::array::from_fn(|i| {
                let angle = (i as f64 + 0.5) * std::f64::consts::TAU / 1024.0;
                (-256.0 * angle.sin().log2()).round() as i32
            }),
            linear: std::array::from_fn(|i| {
                let gain = (-(i as f64 + 1.0) / 256.0).exp2();
                (2048.0 * gain).round() as i32 * 4
            }),
        }
    }

    pub(crate) fn sample(&self, pos: usize, attenuation: i32) -> i32 {
        let index = if pos & 256 == 0 { pos } else { !pos } & 255;
        let level = self.log_sine[index] + 4 * attenuation;
        let magnitude = self.linear[level as usize & 255] >> (level >> 8);
        if pos & 512 == 0 {
            magnitude
        } else {
            -magnitude
        }
    }
}

// The two chips wire their four operators identically. Address slots by physical
// register order (M1, M2, C1, C2 indices), with phase offsets in sine-table units.
pub(crate) fn route(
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
    *delay = match algorithm {
        0 | 2 | 3 => b,
        1 => a + b,
        5 => a,
        _ => d,
    };
    let (carriers, modulation) = match algorithm {
        0 | 1 => (0, c),
        2 => (0, a + c),
        3 => (0, d + c),
        4 => (b, c),
        5 => (b + c, a),
        6 => (b + c, 0),
        _ => (a + b + c, 0),
    };
    carriers + output(3, modulation >> 1)
}

/// None means the divider didn't fire; a zero step still tests transitions.
pub(crate) fn increment(rate: u8, tick: u32, attacking: bool, immediate: bool) -> Option<i32> {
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
    if !immediate && tick & ((1 << shift) - 1) != 0 {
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

pub(crate) fn detune(code: u8, setting: u8) -> i32 {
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

// Cubic through samples at -1, 0, 1, 2. Quantize each power and each
// rational term separately, as in the pin's Q14 coefficient generator.
pub(crate) fn coefficients(phase: usize) -> [i32; 4] {
    let x = (phase as i32) << 2;
    let square = (x * x) >> 14;
    let cube = (square * x) >> 14;
    let middle = square / 2;
    let skew = cube / 2;
    [
        middle - x / 3 - cube / 6,
        16384 - square + skew - x / 2,
        x + middle - skew,
        cube / 6 - x / 6,
    ]
}
