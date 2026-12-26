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

fn state(chip: &Fm) -> [u8; 4096] {
    let mut bytes = [0; 4096];
    chip.save(&mut Writer::new(&mut bytes)).unwrap();
    bytes
}

#[test]
fn channel_blocks_preserve_clock_phase_mix_and_saved_latches() {
    let mut fm = Fm::new();
    fm.tick = u32::MAX - 5;
    for (i, n) in [12, 17, 31, 1, 128, 13, 127, 99].into_iter().enumerate() {
        if i == 1 {
            tone(&mut fm, 1, 0x80);
        }
        if i == 2 {
            tone(&mut fm, 6, 0xc0);
        }
        fm.write(false, 0x42, 7 * i as u8);
        fm.write(false, 0xb1, i as u8);
        let mut scalar = fm.clone();
        let mut block = vec![[1; 2]; n];
        fm.render(&mut block);
        for pair in block {
            assert_eq!(pair, scalar.sample());
        }
        assert!(state(&fm) == state(&scalar));
    }
}

#[test]
fn blocks_with_modulation_or_shared_state_match_clocked_samples() {
    // Vibrato and tremolo from a running LFO.
    let lfo = |fm: &mut Fm| {
        tone(fm, 1, 0xf7);
        fm.write(false, 0xa5, 0x26);
        fm.write(false, 0xa1, 0xff);
        fm.write(false, 0x6d, 0x80);
        fm.write(false, 0x22, 15);
    };
    // Releasing an SSG shape switches every envelope chip-wide. That ends
    // a decay already at its sustain level without waiting for a slow step,
    // even on a channel clocked before the one released.
    let ssg = |fm: &mut Fm| {
        tone(fm, 2, 0xc0);
        for (addr, value) in [(0x9e, 8), (0x8e, 15), (0x6d, 1)] {
            fm.write(false, addr, value);
        }
        tone(fm, 1, 0xc0);
        fm.render(&mut [[0; 2]; 7]);
        fm.write(false, 0x28, 2);
    };
    let split = |fm: &mut Fm| {
        tone(fm, 2, 0xc0);
        for i in 0..3 {
            fm.write(false, 0xac + i, 0x20 + i);
            fm.write(false, 0xa8 + i, 0x55 + i);
        }
        fm.write(false, 0x27, 0x40);
    };
    type Setup = fn(&mut Fm);
    let cases: [(&str, Setup); 3] = [("lfo", lfo), ("ssg", ssg), ("split", split)];
    for (name, setup) in cases {
        // Either side of the shortest block, then across many envelope clocks.
        for lengths in [[11, 12, 13], [128, 1, 128]] {
            let mut fm = Fm::new();
            setup(&mut fm);
            let mut scalar = fm.clone();
            for n in lengths {
                let mut block = vec![[1; 2]; n];
                fm.render(&mut block);
                for pair in block {
                    assert_eq!(pair, scalar.sample(), "{name}");
                }
                assert!(state(&fm) == state(&scalar), "{name}");
            }
        }
    }
}

#[test]
fn restore_rejects_values_the_registers_cannot_hold() {
    let cases: [fn(&mut Fm); 9] = [
        |fm| fm.divider = 3,
        |fm| fm.high = 0x4000,
        |fm| fm.split_high = 1,
        |fm| fm.split[2] = Pitch(0x4000),
        |fm| fm.channels[3].pitch = Pitch(0x4000),
        |fm| fm.channels[0].feedback = 8,
        |fm| fm.channels[0].algorithm = 8,
        |fm| fm.channels[0].history[1] = -8193,
        |fm| fm.channels[0].delay = 16385,
    ];
    for (i, corrupt) in cases.into_iter().enumerate() {
        let mut fm = Fm::new();
        assert!(Fm::new().load(&mut Reader::new(&state(&fm))).is_ok());
        corrupt(&mut fm);
        assert!(
            Fm::new().load(&mut Reader::new(&state(&fm))).is_err(),
            "case {i}"
        );
    }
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

#[test]
fn dynamic_routing_vibrato_and_restore_match_original_stream() {
    let mut fm = Fm::new();
    tone(&mut fm, 2, 0xf7);
    fm.write(false, 0x22, 15);
    fm.write(false, 0xa6, 0x3f);
    fm.write(false, 0xa2, 0xff);
    for slot in 0..3 {
        fm.write(false, 0xac + slot, 0x26 + slot);
        fm.write(false, 0xa8 + slot, 0x55 + slot);
        fm.write(false, 0x62 + slot * 4, 0x80);
    }
    let mut restored = Fm::new();
    let mut hash = blake3::Hasher::new();
    for frame in 0..1280 {
        if frame % 37 == 0 {
            let mut bytes = [0; 1024];
            fm.save(&mut Writer::new(&mut bytes)).unwrap();
            hash.update(&bytes);
            restored.load(&mut Reader::new(&bytes)).unwrap();
        }
        for chip in [&mut fm, &mut restored] {
            let n = (frame / 17) as u8;
            match frame % 17 {
                0 => chip.write(false, 0xb2, n | 0x38),
                2 => chip.write(false, 0x27, n << 6),
                5 => chip.write(false, 0xb6, 0xf0 | (n & 7)),
                8 => chip.write(false, 0x36, n),
                9 => chip.write(false, 0xa9, !n),
                12 => chip.write(false, 0x22, if n.is_multiple_of(4) { 0 } else { 15 }),
                _ => {}
            }
        }
        let sample = fm.sample();
        assert_eq!(sample, restored.sample(), "frame {frame}");
        for side in sample {
            hash.update(&side.to_le_bytes());
        }
    }
    // Captured from the original scalar operator and phase paths.
    assert_eq!(
        hash.finalize().to_hex().as_str(),
        "239f9bd693387abecf08443ec57c2f7f37e3b0ef96a1cc1e10f44bdcfa5939e0"
    );
}

#[test]
fn wave_matches_folded_sine_and_integer_octave_shift() {
    let wave = Wave::new();
    let linear: [i32; 256] = std::array::from_fn(|i| {
        let gain = (-(i as f64 + 1.0) / 256.0).exp2();
        (2048.0 * gain).round() as i32 * 4
    });
    for pos in 0..1024 {
        let index = if pos & 256 == 0 { pos } else { !pos } & 255;
        let angle = (index as f64 + 0.5) * std::f64::consts::TAU / 1024.0;
        let log = (-256.0 * angle.sin().log2()).round() as i32;
        for attenuation in 0..envelope::QUIET {
            let level = log + 4 * attenuation;
            let magnitude = linear[level as usize & 255] >> (level >> 8);
            let expected = if pos < 512 { magnitude } else { -magnitude };
            assert_eq!(wave.sample(pos, attenuation), expected);
        }
    }
}

#[test]
fn restoring_clean_pitch_replaces_cached_steps_at_same_lfo_position() {
    let mut fm = Fm::new();
    tone(&mut fm, 1, 0xc0);
    fm.sample();
    let mut bytes = [0; 1024];
    fm.save(&mut Writer::new(&mut bytes)).unwrap();
    let mut restored = Fm::new();
    restored.sample();
    restored.load(&mut Reader::new(&bytes)).unwrap();
    for _ in 0..16 {
        assert_eq!(restored.sample(), fm.sample());
    }
}
