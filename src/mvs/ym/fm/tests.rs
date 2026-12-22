use super::*;

fn tone(fm: &mut Fm, channel: u8, pan: u8) {
    let upper = channel & 4 != 0;
    let selector = channel & 3;
    // Four carriers, nominally one turn per eight samples, fastest attack.
    for slot in [0, 4, 8, 12] {
        fm.write(upper, 0x30 + slot + selector, 2);
        fm.write(upper, 0x50 + slot + selector, 31);
    }
    fm.write(upper, 0xb0 + selector, 7);
    fm.write(upper, 0xb4 + selector, pan);
    fm.write(upper, 0xa4 + selector, 0x3c);
    fm.write(upper, 0xa0 + selector, 0);
    fm.write(false, 0x28, 0xf0 | channel);
}

#[test]
fn only_four_voices_and_no_early_clip() {
    let mut fm = Fm::new();
    for id in [0, 3, 4, 7] {
        tone(&mut fm, id, 0xc0);
    }
    for _ in 0..12 {
        assert_eq!(fm.sample(), [0; 2]);
    }
    for id in [1, 2, 5, 6] {
        tone(&mut fm, id, if id == 6 { 0x80 } else { 0xc0 });
    }
    assert_eq!(fm.sample(), [0; 2]);
    assert_eq!(fm.sample(), [0; 2]);
    // First carrier is still in the pipeline; the others are at +peak.
    assert_eq!(fm.sample(), [4 * 3 * 4084, 3 * 3 * 4084]);
    for _ in 0..3 {
        fm.sample();
    }
    assert!(fm.sample()[0] < -32768);
}

#[test]
fn tl_is_clocked_and_pan_is_immediate() {
    let mut fm = Fm::new();
    fm.write(false, 0x5d, 31);
    fm.write(false, 0x28, 0x81);
    for _ in 0..2 {
        assert_eq!(fm.sample(), [0; 2]);
    }
    assert_eq!(fm.sample(), [12, 12]);
    fm.write(false, 0x4d, 127);
    fm.write(false, 0xb5, 0x40);
    for _ in 0..2 {
        assert_eq!(fm.sample(), [0, 12]);
    }
    assert_eq!(fm.sample(), [0; 2]);
}

#[test]
fn shared_latch_and_operator_order() {
    let mut fm = Fm::new();
    fm.write(true, 0xa4, 0xff);
    fm.write(false, 0xa7, 0);
    fm.write(false, 0xa1, 0xff);
    fm.write(false, 0x35, 1);
    fm.write(true, 0x28, 0x41);
    assert!(!fm.channels[0].ops[1].env.keyed);
    fm.write(false, 0x28, 0x41);
    fm.sample();
    let ops = &fm.channels[0].ops;
    assert!(ops[1].env.keyed && !ops[2].env.keyed);
    let step = (4094.0_f64 * 2048.0 * 8_000_000.0 / (55_555.0 * 144.0)) as u32;
    assert_eq!(ops[1].phase, step);
    assert_eq!(ops[2].phase, step / 2);
    fm.write(false, 0x28, 0x41);
    fm.sample();
    assert_eq!(fm.channels[0].ops[1].phase, step * 2);
}

#[test]
fn split_pitch_refresh_and_csm_only_pulse_unkeyed_slots() {
    let mut fm = Fm::new();
    for i in 0..3 {
        fm.write(false, 0xa8 + i, i + 1);
    }
    fm.write(false, 0xa2, 4);
    fm.write(false, 0x27, 0x40);
    fm.write(false, 0x28, 0x12);
    fm.sample();
    assert_eq!(
        fm.channels[1].ops.each_ref().map(|op| op.phase),
        [32, 16, 48, 64]
    );
    fm.timer_a_over();
    fm.write(false, 0x27, 0);
    fm.sample();
    assert_eq!(
        fm.channels[1].ops.each_ref().map(|op| op.phase),
        [64, 32, 96, 128]
    );
    fm.write(false, 0x27, 0x80);
    fm.timer_a_over();
    assert_eq!(
        fm.channels[1].ops.each_ref().map(|op| op.phase),
        [64, 0, 0, 0]
    );
}

#[test]
fn release_of_ssg_shape_changes_later_key_on() {
    let mut fm = Fm::new();
    fm.write(false, 0x91, 8);
    fm.write(false, 0x81, 15);
    fm.write(false, 0x28, 0x11);
    fm.write(false, 0x28, 1);
    for _ in 0..3 {
        fm.sample();
    }
    assert!(fm.eg_2612);
    fm.write(false, 0x5e, 31);
    fm.write(false, 0x6e, 31);
    fm.write(false, 0x8e, 0x20);
    fm.write(false, 0x28, 0x82);
    for _ in 0..3 {
        fm.sample();
    }
    assert_eq!(fm.channels[1].ops[3].env.attenuation(0), 8);
}

#[test]
fn pitch_wrap_modulation_and_lfo_freeze() {
    assert_eq!(Pitch(0).increment(0x71, 0), ((1 << 23) + 83 - 128, 0));
    assert_eq!(Pitch(0x3fff).increment(0x31, 2), (128, 0));
    let pitch = Pitch(0x7ff);
    for depth in 0..8 {
        for x in 0..8 {
            let delta = pitch.modulation(depth, x);
            assert_eq!(pitch.modulation(depth, 15 - x), delta);
            assert_eq!(pitch.modulation(depth, 16 + x), -delta);
            assert_eq!(pitch.modulation(depth, 31 - x), -delta);
        }
    }
    assert_eq!(pitch.modulation(7, 7), 190);
    let mut lfo = Lfo::default();
    lfo.write(15);
    for _ in 0..19 {
        lfo.advance();
    }
    lfo.write(0);
    for _ in 0..20 {
        assert_eq!(lfo.advance(), (0, 0));
    }
    lfo.write(15);
    assert_eq!(lfo.advance(), (8, 1));
}

#[test]
fn steady_state_routing_of_all_eight_algorithms() {
    // Zero frequency and identical envelopes remove time dependence once
    // both pipeline stages are primed. Evaluate the static signal graphs.
    let wave = Wave::new();
    let sine = |input: i32| wave.sample((input >> 1) as usize, 0);
    let a = sine(0);
    let b = sine(a);
    let outputs = [
        sine(sine(b)),
        sine(sine(2 * a)),
        sine(a + b),
        sine(b + a),
        2 * b,
        3 * b,
        b + 2 * a,
        4 * a,
    ];
    for (algorithm, output) in outputs.into_iter().enumerate() {
        let mut fm = Fm::new();
        tone(&mut fm, 1, 0xc0);
        fm.write(false, 0xa5, 0);
        fm.write(false, 0xa1, 0);
        fm.write(false, 0xb1, algorithm as u8);
        for _ in 0..5 {
            fm.sample();
        }
        assert_eq!(fm.sample(), [output >> 1; 2], "algorithm {algorithm}");
    }
}

#[test]
fn delayed_feedback_uses_two_previous_samples() {
    let mut fm = Fm::new();
    fm.write(false, 0x51, 31);
    fm.write(false, 0xb1, 0x3f);
    fm.write(false, 0x28, 0x11);
    for _ in 0..3 {
        assert_eq!(fm.sample(), [0; 2]);
    }
    let first = fm.wave.sample(0, 0);
    let second = fm.wave.sample((first >> 3) as usize, 0);
    let third = fm.wave.sample(((first + second) >> 3) as usize, 0);
    for expected in [first, second, third] {
        assert_eq!(fm.sample(), [expected >> 1; 2]);
    }
}

#[test]
fn alternating_ssg_restarts_phase_before_inverting() {
    let mut fm = Fm::new();
    fm.write(false, 0x5d, 31);
    fm.write(false, 0x7d, 31);
    fm.write(false, 0x9d, 10);
    fm.write(false, 0xa1, 1);
    fm.write(false, 0x28, 0x81);
    // Attack and decay each take one tick. After 26 sustain ticks of 32
    // units, the counter reaches the quiet threshold and the wave restarts.
    for _ in 0..84 {
        fm.sample();
    }
    let op = &fm.channels[0].ops[3];
    assert_eq!(op.phase, 16);
    assert_eq!(op.env.attenuation(0), 511);
    for _ in 0..3 {
        fm.sample();
    }
    assert_eq!(fm.channels[0].ops[3].env.attenuation(0), 1023);
}

#[test]
fn am_requires_both_operator_enable_and_channel_sensitivity() {
    let mut fm = Fm::new();
    fm.write(false, 0x22, 15);
    fm.write(false, 0x5d, 31);
    fm.write(false, 0x6d, 0x80);
    fm.write(false, 0x28, 0x81);
    for _ in 0..159 {
        fm.sample();
    }
    // Step 32 of the triangle gives 64 attenuation units (one octave).
    assert_eq!(fm.sample(), [12; 2]);
    fm.write(false, 0xb5, 0xf0);
    assert_eq!(fm.sample(), [6; 2]);
    fm.write(false, 0x6d, 0);
    assert_eq!(fm.sample(), [12; 2]);
}
