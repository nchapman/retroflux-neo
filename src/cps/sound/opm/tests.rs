use super::*;

// Checksums from separate YM2151UpdateOne runs in an observer-only
// relink at 88e7f4a5, with the register programs below (no game data).
#[test]
fn algorithms_with_detune_feedback_lfo_noise_and_release() {
    let expected = [
        300363800, 1788064313, 1318611971, 2848553537, 3268755454, 3221358700, 215628984,
        4228839761,
    ];
    let mut hashes = [0u32; 8];
    for kind in 0..8u8 {
        let mut chip = Chip::new();
        for (reg, v) in [
            (0x18, 255),
            (0x19, 83),
            (0x19, 239),
            (0x1b, kind & 3),
            (15, if kind == 4 { 159 } else { 0 }),
            (0x27, 0x78 | kind),
            (0x2f, 0x4a),
            (0x37, 0x74),
            (0x3f, 0x71),
        ] {
            chip.write(reg, v);
        }
        for j in 0..4 {
            let slot = 7 + 8 * j;
            for (reg, v) in [
                (0x40, 0x11 * (j + 1)),
                (0x60, 7 * j),
                (0x80, 31 - j),
                (0xa0, 0x8a + j),
                (0xc0, 64 * j + 11),
                (0xe0, 0x6d),
            ] {
                chip.write(reg + slot, v);
            }
        }
        let hash = &mut hashes[usize::from(kind)];
        for key in [127, 7] {
            chip.write(8, key);
            for _ in 0..2048 {
                let [left, right] = chip.sample();
                assert_eq!(right, 0);
                *hash = hash.wrapping_mul(31).wrapping_add_signed(i32::from(left));
            }
        }
    }
    assert_eq!(hashes, expected);
}

#[test]
fn buffered_pan_change_carries_fraction_and_history_across_frames() {
    let mut stream = Stream::new();
    let mut stereo = [[0; 2]; 805];
    for (reg, v) in [(0x20, 0x47), (0x28, 0x41), (0x98, 31), (8, 64)] {
        stream.write(0, reg, v);
    }
    stream.write(40_000, 0x20, 0x87);
    stream.mix(&[0; 805], &mut stereo);
    assert!(stereo[..480].iter().all(|s| s[1] == 0));
    assert!(stereo[..480].iter().any(|s| s[0] != 0));
    assert!(stereo[485..].iter().all(|s| s[0] == 0));
    assert!(stereo[485..].iter().any(|s| s[1] != 0));
    let mut split = Stream::new();
    for (reg, v) in [(0x20, 0x87), (0x28, 0x41), (0x98, 31), (8, 64)] {
        split.write(0, reg, v);
    }
    let mut other = stereo;
    split.mix(&[0; 805], &mut other);
    split.write(96000, 0x20, 0x87);
    split.mix(&[12; 805], &mut other);
    stream.mix(&[12; 805], &mut stereo);
    assert_eq!(stereo, other);
}

#[test]
fn csm_pulse_cannot_release_a_manually_held_carrier() {
    let mut stream = Stream::new();
    let mut control = Chip::new();
    for chip in [&mut stream.chip, &mut control] {
        chip.write(0x20, 0xc7);
        chip.write(0x98, 31);
        chip.write(0xf8, 15);
        chip.write(8, 64);
    }
    stream.timer_a();
    for _ in 0..256 {
        assert_eq!(stream.chip.sample(), control.sample());
    }
}
