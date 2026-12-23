//! Four-point PCM interpolation for the FBNeo 88e7f4a5 sound wrappers.
//! See src/burn/burn_sound.{cpp,h}, docs/reference.md and LICENSE-FBNeo.
//! The device owns its sample clock, history, routing and clipping points.

/// Evaluate a stereo window at a 12-bit phase. Leave headroom for route
/// gains: even signed 16-bit inputs can overshoot the PCM range here.
#[inline]
pub(super) fn interpolate(phase: usize, tap: impl Fn(usize) -> [i32; 2]) -> [i32; 2] {
    debug_assert!(phase < 4096);
    let mut mix = [0; 2];
    for (i, weight) in coefficients(phase).into_iter().enumerate() {
        let [left, right] = tap(i);
        mix[0] += left * weight;
        mix[1] += right * weight;
    }
    // FBNeo divides toward zero. An arithmetic shift would floor negatives.
    mix.map(|sum| sum / 16384)
}

// Cubic through samples at -1, 0, 1, 2. Quantize each power and each
// rational term separately, as in the pin's Q14 coefficient generator.
fn coefficients(phase: usize) -> [i32; 4] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_phases_match_the_pinned_four_point_table() {
        let mut hash = blake3::Hasher::new();
        for phase in 0..4096 {
            for weight in coefficients(phase) {
                hash.update(&i16::try_from(weight).unwrap().to_le_bytes());
            }
        }
        assert_eq!(
            hash.finalize().to_hex().as_str(),
            "0d6e1b79a5beff12af9986edfcd42e7f7b157f28e3306e3a6a7055674531f2b8"
        );
    }

    #[test]
    fn interpolation_preserves_overshoot_until_the_board_applies_gain() {
        let outer = [-32768, 32767];
        let inner = [32767, -32768];
        let taps = [outer, inner, inner, outer];
        assert_eq!(interpolate(0, |i| taps[i]), inner);
        assert_eq!(interpolate(2048, |i| taps[i]), [40956, -40957]);
    }
}
