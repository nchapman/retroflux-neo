use super::*;

fn set(devices: &mut Devices<'_>, address: u32, words: &[u16]) {
    for (i, &word) in words.iter().enumerate() {
        assert_eq!(devices.write_word(address + 2 * i as u32, word), Ok(None));
    }
}

#[test]
fn generated_stereo_blocks_match_the_pinned_sound_device() {
    let data: Vec<_> = (0..65536).map(|i| (i * 73 + (i >> 5) * 29) as u8).collect();
    let mut d = Devices::new(&data);
    for i in 0..16u16 {
        let start = i * 2048;
        let regs = [
            0,
            0,
            start,
            64,
            0,
            i % 3,
            i * 4181 + 999,
            start + 31,
            0,
            64,
            start + 128 + i * 101,
            64,
            0,
            0,
            32767 - i * 1481,
            (2091 * i).wrapping_sub(31594),
        ];
        set(&mut d, SOUND + u32::from(i) * 32, &regs);
    }
    // cps3snd.o at 88e7f4a5, 48 kHz, native refresh. Hash both channels
    // in order, including clipped peaks and the final silent block.
    let expected = [
        0x32c514b9, 0x662cc668, 0x2d182a9c, 0xd4d86e3b, 0x6d16e196, 0x6870e812, 0x412b55f4,
        0x3e0d2460, 0x172a3f12, 0,
    ];
    assert_eq!(PAIRS, 806);
    for (frame, hash) in expected.into_iter().enumerate() {
        match frame {
            3 => d.reset(),
            5 => set(&mut d, SOUND + 20, &[1500]),
            7 => set(&mut d, SOUND + 32 + 12, &[65535]),
            _ => (),
        }
        let mask = match frame {
            0 => 1,
            4 => 0xaaaa,
            9 => 0,
            _ => 0xffff,
        };
        set(&mut d, SOUND + 0x200, &[mask]);
        let samples = d.audio_frame();
        assert_eq!(d.read_word(SOUND + 0x200), mask);
        let actual = samples.into_iter().flatten().fold(0u32, |h, s| {
            h.wrapping_mul(31).wrapping_add_signed(i32::from(s))
        });
        assert_eq!(actual, hash, "frame {frame}");
    }
}

#[test]
fn exhaustion_keeps_key_on_and_only_a_rising_edge_restarts_playback() {
    let mut d = Devices::new(&[0xfd, 11]);
    set(&mut d, SOUND + 4, &[0, 64, 0, 0, 5234]);
    set(&mut d, SOUND + 20, &[2, 64, 0, 0, 256, 65280]);
    set(&mut d, SOUND + 0x200, &[1]);
    assert_eq!(d.read_word(SOUND + 12), 5234);
    assert_eq!(&d.audio_frame()[..3], &[[11, -11], [-3, 3], [0, 0]]);
    assert_eq!(d.read_word(SOUND + 0x200), 1);
    set(&mut d, SOUND + 0x200, &[1]);
    assert_eq!(d.audio_frame(), [[0, 0]; PAIRS]);
    set(&mut d, SOUND + 0x200, &[0]);
    set(&mut d, SOUND + 0x200, &[1]);
    assert_eq!(d.audio_frame()[0], [11, -11]);
}

#[test]
fn missing_sample_bytes_are_silent() {
    let mut d = Devices::new(&[]);
    set(&mut d, SOUND + 0x200, &[1]);
    set(&mut d, SOUND + 4, &[0, 64]);
    set(&mut d, SOUND + 20, &[0xffff, 0xffff]);
    assert_eq!(d.audio_frame(), [[0, 0]; PAIRS]);
}

#[test]
fn palette_dma_and_direct_writes_differ_in_green_expansion() {
    let mut d = Devices::new(&[0, 0, 0x83, 0xe0, 0x7c, 0x1f]);
    set(&mut d, DMA, &[0x20, 1, 1, 0xfffe, 0, 0, 2]);
    set(&mut d, DMA + 14, &[1]);
    assert_eq!(d.read_word(DMA_STATUS), 0);
    assert_eq!(d.write_word(DMA + 14, 2), Ok(Some(Dma::Yield(2500))));
    assert_eq!(d.read_word(DMA_STATUS), 4);
    assert_eq!(d.read_word(0x240b_fffc), 0x83e0);
    assert_eq!(&d.colors()[0x1fffe..], &[0x07c0, 0xf81f]);
    assert!(d.complete_dma());
    assert_eq!(d.read_word(DMA_STATUS), 0);
    assert!(!d.complete_dma());
    set(&mut d, 0x040b_fffc, &[0x83e0]);
    assert_eq!(d.colors()[0x1fffe], 0x07e0);
}

#[test]
fn independent_fades_preserve_bit_fifteen_and_ignore_unused_control_bits() {
    let mut d = Devices::new(&[0x80, 0x1f, 0x83, 0xe0]);
    // Red half strength, green untouched, blue full inverted fade.
    set(&mut d, DMA, &[0x20, 0, 0, 15, 0xd03f, 0xffff, 2]);
    assert_eq!(d.write_word(DMA + 14, 3), Ok(Some(Dma::Yield(2500))));
    assert_eq!(d.read_word(COLORS + 30), 0xfc0f);
    assert_eq!(d.read_word(COLORS + 32), 0xffe0);
    d.reset();
    assert_eq!(d.read_word(COLORS + 30), 0);
    assert!(!d.complete_dma());
    assert_eq!(
        d.write_word(DMA + 14, 2),
        Ok(Some(Dma::Yield(2500))),
        "empty transfer"
    );
    assert_eq!(d.read_word(COLORS + 30), 0);
}

#[test]
fn palette_sweeps_match_raw_and_display_planes() {
    let data: Vec<_> = (0..=u16::MAX).flat_map(u16::to_be_bytes).collect();
    let mut d = Devices::new(&data);
    for word in 0..=u16::MAX {
        set(&mut d, COLORS + 2 * u32::from(word), &[word]);
    }
    let observe = |d: &Devices<'_>| {
        let raw = (0..65536).map(|i| d.read_word(COLORS + 2 * i));
        (checksum(raw), checksum(d.colors()[..65536].iter().copied()))
    };
    assert_eq!(observe(&d), (0x7aa3cf8e, 0xf2338aa5));
    for (fade, raw, rgb) in [
        (0u32, 0x7aa3cf8e, 0x54d00454),
        (0x40400040, 0xc44277d7, 0),
        (0x7f5a0062, 0xcd0a3f6b, 0x24e85124),
        (0xd5cbfa7e, 0xb0cd51b4, 0x48720ba6),
        (0x4033427f, 0x479ff512, 0xbb745c8b),
        (0x70220046, 0x2bffb9ba, 0x1fc486e8),
        (0x41410041, 0xc44277d7, 0),
        (0xff00ffff, 0x7a95e096, 0xcf10499f),
    ] {
        for offset in [0, 32768] {
            set(
                &mut d,
                DMA,
                &[
                    0x20,
                    offset,
                    0,
                    offset,
                    (fade >> 16) as u16,
                    fade as u16,
                    32768,
                ],
            );
            assert_eq!(d.write_word(DMA + 14, 2), Ok(Some(Dma::Yield(2500))));
            assert!(d.complete_dma());
        }
        assert_eq!(observe(&d), (raw, rgb), "fade {fade:08x}");
    }
}

fn checksum(values: impl Iterator<Item = u16>) -> u32 {
    values.fold(0u32, |h, v| {
        (h ^ (h >> 15))
            .wrapping_mul(16777619)
            .wrapping_add(u32::from(v))
    })
}

#[test]
fn character_list_matches_raw_six_and_eight_bit_transfers() {
    let data: Vec<_> = (0..65536)
        .map(|i| (i * 17 + (i >> 4) * 13 + 4) as u8)
        .collect();
    let mut d = Devices::new(&data);
    set(&mut d, 0x040c0086, &[6]);
    let commands = [
        [0x00800000u32, 0, 0x200000],
        [0, 0, 0x200001],
        [0x004000ff, 512, 0x200200],
        [0x006000ff, 1024, 0x200800],
        [0x01000000, 0, 0],
    ];
    for (i, &word) in commands.iter().flatten().enumerate() {
        set(
            &mut d,
            WINDOW + 4 * i as u32,
            &[(word >> 16) as u16, word as u16],
        );
    }
    set(&mut d, 0x040c0086, &[0]);
    set(&mut d, 0x040c0096, &[0, 0x18]);
    assert_eq!(d.read_word(WINDOW), 0);
    assert_eq!(d.write_word(0x040c0098, 0x58), Ok(Some(Dma::Irq10)));
    assert_eq!(d.read_word(DMA_STATUS), 0);
    for (base, expected) in [(0, 0x715b9d42), (4096, 0x6edea806), (8192, 0xd8b15d6b)] {
        let bytes = (0..2048).flat_map(|i| d.read_word(WINDOW + base + 2 * i).to_be_bytes());
        assert_eq!(checksum(bytes.map(u16::from)), expected, "page {base}");
    }
    d.reset();
    set(&mut d, 0x040c0086, &[6]);
    assert_eq!(d.read_word(WINDOW), 0);
}

#[test]
fn six_bit_runs_finish_beyond_the_budget_but_stop_before_the_next_token() {
    // Dictionary pair: run of nine, then a literal. One prior literal
    // supplies the repeated color, and only eight pixels were requested.
    let mut d = Devices::new(&[0x48, 5, 12, 0x80]);
    set(
        &mut d,
        WINDOW,
        &[0x40, 0, 0, 4, 0x20, 1, 0x100, 0, 0, 0, 0, 0],
    );
    assert_eq!(d.write_word(0x040c0098, 0x40), Ok(Some(Dma::Irq10)));
    assert_eq!(d.read_word(WINDOW + 40), 0x0c0c);
    assert_eq!(d.read_word(WINDOW + 42), 0);
}

#[test]
fn eight_bit_runs_wrap_to_bank_zero_and_finish_a_dictionary_pair() {
    // First two bytes are equal, so the first byte in the dictionary is
    // a repeat count. The second still emits even as the run wraps.
    let mut d = Devices::new(&[7, 11, 0x20, 3, 3, 0x80]);
    set(&mut d, 0x040c0086, &[1]);
    set(
        &mut d,
        WINDOW,
        &[0x60, 0, 15, 0xffff, 0x20, 1, 0x100, 0, 0, 0, 0, 0],
    );
    assert_eq!(d.write_word(0x040c0098, 0x44), Ok(Some(Dma::Irq10)));
    set(&mut d, 0x040c0086, &[7]);
    assert_eq!(d.read_word(WINDOW + 0xffffe), 0x0303);
    set(&mut d, 0x040c0086, &[0]);
    assert_eq!(d.read_word(WINDOW), 0x0303);
    assert_eq!(d.read_word(WINDOW + 2), 0x0b00);
}

#[test]
fn truncated_character_lists_and_streams_return_errors() {
    let mut d = Devices::new(&[0x80, 0]);
    set(&mut d, 0x040c0096, &[0xffff]);
    assert!(d.write_word(0x040c0098, 0x5f).is_err());
    set(&mut d, 0x040c0096, &[0]);
    set(&mut d, WINDOW, &[0x40, 0, 0, 2, 0x20, 0]);
    assert!(d.write_word(0x040c0098, 0x40).is_err());
    set(&mut d, WINDOW, &[0x100, 0]);
    assert_eq!(d.write_word(0x040c0098, 0x40), Ok(None));
}

#[test]
fn invalid_transfers_do_not_partially_paint_or_schedule_completion() {
    let mut d = Devices::new(&[0xff; 4]);
    for (src, dst, len) in [
        (0, 0, 1),
        (0x20, 0, 3),
        (0xffff, 0, 1),
        (0x20, 1, 2),
        (0x20, 0xffff, 1),
    ] {
        set(&mut d, DMA, &[src, 0, dst, 0xffff, 0, 0, len]);
        assert!(d.write_word(DMA + 14, 2).is_err());
        assert!(!d.complete_dma());
    }
    assert!(d.colors().iter().all(|&color| color == 0));
}
