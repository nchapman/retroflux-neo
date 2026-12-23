use super::*;

fn configure(chip: &mut QSound<'_>, cycle: u32, frame: usize, poll: usize) {
    let mut write = |r: u8, v: i32| chip.write(cycle, r, v as u16);
    match (frame, poll) {
        (0 | 7, 23) => {
            for channel in 0..16u8 {
                let i = i32::from(channel);
                let r = channel * 8;
                write((channel.wrapping_sub(1) & 15) * 8, 0x8000 + (i & 1));
                write(r + 1, 512 * i - 1500);
                write(r + 2, 731 * i + 1707);
                write(r + 3, i * 3702);
                write(r + 4, 803);
                write(r + 5, 512 * i - 600);
                write(r + 6, 1207 + i * 233);
                write(
                    0x80 + channel,
                    if i < 11 {
                        0x110 + 3 * i
                    } else {
                        0x140 + 7 * (i - 11)
                    },
                );
                write(0xba + channel, 300 * i - 750);
            }
            write(0x93, 0x1800);
            write(0xd9, if frame == 0 { 0x5f3 } else { 0x62a });
        }
        (1 | 8, 174) => {
            for channel in 0..3u8 {
                let i = i32::from(channel);
                let r = 0xca + 4 * channel;
                write(r, 8000 * i);
                write(r + 1, 8000 * i + 251);
                write(r + 2, 0x8000 + i);
                write(r + 3, 17000 + i * 7000);
                write(0xd6 + channel, 1);
                write(0x90 + channel, 0x110 + i * 16);
            }
        }
        (2, 360) => {
            write(0xdf, 12);
            write(0xe0, 23);
            write(0xe2, 1);
            write(0xe5, 0x2000);
        }
        (2, 670) => {
            // Reload with an unmapped left selector and a right selector
            // just below preset zero (signed division truncates to zero).
            write(0xda, 0);
            write(0xdc, 0xd52);
            write(0xe3, 0x39);
        }
        (3, 45) => {
            write(0xda, 0xd53);
            write(0xdc, 0xe70);
            write(0xe3, 0x39);
        }
        (4, 99) => {
            write(0xda, 0xecf);
            write(0xdc, 0xfa0);
            write(0xe3, 0x39);
        }
        (5, 289) => {
            write(0xda, 0xf2e);
            write(0xe3, 0x39);
        }
        (6, 790) => write(0xe3, 0x61a),
        (9, 505) => {
            write(0xdd, 0xf73);
            write(0xdb, 0xfa4);
            write(0xe3, 0x4f);
        }
        (10, 118) | (11, 10) => {
            for i in 0..16 {
                write(8 * i + 6, if frame == 10 { 0x7fff } else { 0 });
            }
        }
        (12, 801) => write(0xe3, 0x288),
        (_, 320) => write(7, 0),
        _ => (),
    }
}

#[test]
fn generated_register_sequence_matches_fbneo_status_and_stereo_across_modes() {
    // FBNeo 88e7f4a5 qs_c.o + burn_sound.o, no game content or CPU.
    // The two columns cover all 1,610 samples and 2,200 ready reads per block.
    let expected = [
        (0xeb869519, 0x95518f00),
        (0x4d581493, 0x1f017f00),
        (0xab2607b8, 0x6845fe80),
        (0x862c5b29, 0x493faf00),
        (0xc9dba35e, 0x0ea0ff00),
        (0xbaece871, 0x47a52f00),
        (0x7b74375f, 0x1057df00),
        (0xfd6fe78a, 0x27268f00),
        (0x620c1c37, 0x2301af00),
        (0xbccf0676, 0xbc5a3f00),
        (0x734e3e5c, 0x85787f00),
        (0xfe41c911, 0xf09dff00),
        (0x4cb44119, 0x13fc6f00),
        (0, 0x885bff80),
    ];
    let rom: Vec<_> = (0..131072)
        .map(|i| ((i * 37) ^ (i >> 6) ^ ((i >> 12) * 11)) as u8)
        .collect();
    let mut chip = QSound::new(&rom);
    for (frame, (audio, status)) in expected.into_iter().enumerate() {
        let mut ready = 0u32;
        for poll in 0..1100 {
            let cycle = poll as u32 * 123;
            ready = ready
                .wrapping_mul(31)
                .wrapping_add(u32::from(chip.status(cycle)));
            configure(&mut chip, cycle, frame, poll);
            ready = ready
                .wrapping_mul(31)
                .wrapping_add(u32::from(chip.status(cycle)));
        }
        let output = chip.finish();
        let actual = output.iter().flatten().fold(0u32, |h, &s| {
            (h ^ (h >> 15))
                .wrapping_mul(16777619)
                .wrapping_add_signed(i32::from(s))
        });
        assert_eq!(ready, status, "frame {frame} ready");
        assert_eq!(actual, audio, "frame {frame} stereo, first {:?}", output[0]);
    }
}

#[test]
fn resampling_truncates_negative_fractions_and_clips_after_summing() {
    let mut chip = QSound::new(&[]);
    // Advance across a DSP tick into the half-sample phase. The tick
    // supplies zero as the last tap; the other three come from history.
    chip.phase = 4096 + 2048 - STEP;
    chip.previous = [[0; 2], [1, i16::MIN], [0, i16::MAX], [0, i16::MAX]];
    assert_eq!(chip.finish()[0], [0, i16::MAX]);
}

#[test]
fn command_busy_waits_for_a_dsp_tick_and_not_just_a_host_sample() {
    let mut chip = QSound::new(&[]);
    let at = |samples: u32| (samples * CYCLES).div_ceil(PAIRS as u32);
    assert_eq!(chip.status(at(9)), 0);
    assert_eq!(chip.status(at(10)), 128);
    chip.write(at(10), 7, 0);
    assert_eq!(chip.status(at(11)), 0);
    assert_eq!(chip.status(at(12)), 128);
    assert_eq!(chip.finish(), &[[0; 2]; PAIRS]);
}

#[test]
fn frame_end_command_cannot_change_samples_already_rendered() {
    let mut chip = QSound::new(&[64, 64]);
    chip.write(CYCLES + 3, 6, 0x2000);
    assert_eq!(chip.status(CYCLES + 4), 0);
    assert_eq!(chip.finish(), &[[0; 2]; PAIRS]);
    assert!(chip.finish().iter().any(|pair| *pair != [0, 0]));
}
