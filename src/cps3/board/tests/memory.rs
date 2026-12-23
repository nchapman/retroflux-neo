//! Generated data cycles through the same bus used by MOV and the DMAC.
use super::*;

#[test]
fn mixed_width_program_updates_live_ram_and_score_overlay() {
    let mut p = Program::new();
    p.load(8, WORK);
    for address in [0x2407_fffc, 0x241f_fffc, 0x2504_fffc] {
        p.load(1, address);
        p.load(0, 0x1234_5678);
        p.emit(&[
            0x2102, // MOV.L R0,@R1
            0xe0ab, 0x8011, // MOV.B R0,@(1,R1)
            0x6212, 0x2822, // MOV.L @R1,R2; MOV.L R2,@R8
            0x7804, 0x8411, 0x2802, // MOV.B @(1,R1),R0; store sign-extended
            0x7804,
        ]);
    }
    p.store(0x0408_0402, 31); // page 1, pen 1: red
    for address in [0x0505_0020, 0x0505_0025] {
        p.load(1, address);
        p.emit(&[0xe001, 0x2100]); // select first score map and palette page 1
    }
    for (address, value) in [(0x0504_0000, 0x0001_0000), (0x0504_8040, 0x0021_0000)] {
        p.load(1, address);
        p.load(0, value);
        p.emit(&[0x2102]);
    }
    p.emit(&[0xaffe, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    let frame = board.advance(Cabinet::default()).unwrap();
    assert_eq!(&frame.screen[..2], &[0xf800, 0]);
    assert_eq!(
        board.system_ram()[..6],
        [0x12ab_5678, 0xffff_ffab].repeat(3)
    );
}

#[test]
fn mapped_ram_and_word_ports_have_distinct_bus_widths() {
    let mut bus = test_bus(&[]);
    for a in [
        0x0400_0000,
        0x0407_fffc,
        0x0410_0000,
        0x041f_fffc,
        0x0504_0000,
        0x0504_fffc,
    ] {
        bus.store_long(a, 0x0123_4567).unwrap();
        for (i, byte) in [1, 0x23, 0x45, 0x67].into_iter().enumerate() {
            assert_eq!(bus.byte(a + i as u32), Ok(byte));
            bus.store_byte(a + i as u32, !byte).unwrap();
        }
        assert_eq!(bus.word(a), Ok(0xfedc));
        assert_eq!(bus.word(a + 2), Ok(0xba98));
        bus.store_word(a + 2, 0x1234).unwrap();
        assert_eq!(bus.long(a | 0x3800_0000), Ok(0xfedc_1234));
        assert!(bus.store_long(a + 2, 0).is_err());
        assert!(bus.word(a + 1).is_err());
    }
    for a in [0x0408_0000, 0x040b_fffc] {
        bus.store_word(a, 0xface).unwrap();
        bus.store_word(a + 2, 0xcafe).unwrap();
        bus.store_byte(a, 1).unwrap();
        bus.store_long(a, 0).unwrap();
        assert_eq!(bus.long(a), Ok(0xface_cafe));
        assert_eq!(bus.byte(a + 3), Ok(0xfe));
    }
    for a in [0x040e_0000, 0x040e_01fe, 0x040e_0200] {
        bus.store_word(a | 0xfc00, 0x3456).unwrap();
        bus.store_long(a & !3, 0).unwrap();
        bus.store_byte(a, 0).unwrap();
        assert_eq!(bus.word(a), Ok(0x3456));
        assert_eq!(bus.long(a & !3), Ok(0));
        assert_eq!(bus.byte(a), Ok(0));
    }
}

#[test]
fn all_mirrors_and_character_banks_match_pinned_data_handlers() {
    // FBNeo 88e7f4a5: WL/WW/WB through Sh2MapMemory + Sh2MapHandler,
    // then RL/RW/RB at the unmirrored address. Capture each result as a
    // zero-extended little-endian u32, followed by the live video controls.
    let mut trace = blake3::Hasher::new();
    let mut emit = |v: u32| {
        trace.update(&v.to_le_bytes());
    };
    let mut bus = test_bus(&[]);
    for i in 0..64 {
        let mirror = (i % 8) << 27;
        bus.store_word(0x040c_0086 | mirror, (i / 8) as u16)
            .unwrap();
        for base in [
            0x0400_0000,
            0x0407_fffc,
            0x0408_0000,
            0x040b_fffc,
            0x040c_0000,
            0x040c_006c,
            0x040c_00fc,
            0x040e_0000,
            0x040e_01fc,
            0x040e_0200,
            0x040e_fc00,
            0x0410_0000,
            0x041f_fffc,
            0x0420_0000,
            0x043f_fffc,
            0x0500_0000,
            0x0500_1080,
            0x0500_1100,
            0x0500_1200,
            0x0504_0000,
            0x0504_fffc,
            0x0505_0020,
            0x0505_0024,
        ] {
            let a = mirror | base;
            let v = (base ^ 0x89ab_cdef) + i * 0x11_2233;
            bus.store_long(a, v).unwrap();
            bus.store_word(a + (i & 2), (v >> 7) as u16).unwrap();
            bus.store_byte(a + (i & 3), (v >> 13) as u8).unwrap();
            emit(bus.long(base).unwrap());
            emit(u32::from(bus.word(base).unwrap()));
            emit(u32::from(bus.word(base + 2).unwrap()));
            for lane in 0..4 {
                emit(u32::from(bus.byte(base + lane).unwrap()));
            }
        }
        let d = &bus.devices;
        let frame = d.video.frame(d.characters.bytes(), d.colors());
        emit(frame.score_bank);
        emit(u32::from(frame.score_page));
        for &v in frame.registers {
            emit(v);
        }
    }
    for bank in 0..8 {
        bus.store_word(0x040c_0086, bank).unwrap();
        emit(bus.long(0x0410_0000).unwrap());
        emit(bus.long(0x041f_fffc).unwrap());
    }
    assert_eq!(
        trace.finalize().to_hex().as_str(),
        "5f2cdc825b286bcce1d011b82f2c8ea769ef9604377d34009f00a8e4d9b2ec08"
    );
}

#[test]
fn only_word_cycles_select_eeprom_start_dma_and_acknowledge_interrupts() {
    let mut bus = test_bus(&[]);
    bus.store_word(0x0500_1080, 0x1234).unwrap();
    bus.store_word(0x0500_1082, 0x5678).unwrap();
    assert_eq!(bus.word(0x0500_1102), Ok(0));
    assert_eq!(bus.byte(0x0500_1100), Ok(0));
    assert_eq!(bus.long(0x0500_1100), Ok(0));
    assert_eq!(bus.word(0x0500_1202), Ok(0x5678));
    bus.store_long(0x040c_00ac, 2).unwrap();
    bus.store_byte(0x040c_00af, 2).unwrap();
    assert_eq!(bus.delay, None);
    assert_eq!(bus.transfers, 0);
    assert_eq!(bus.word(0x040c_000c), Ok(0));
    bus.store_word(0x040c_00ae, 2).unwrap();
    assert_eq!(bus.word(0x040c_000c), Ok(4));
    assert_eq!(bus.long(0x040c_000c), Ok(0));
    assert_eq!(bus.byte(0x040c_000d), Ok(0));
    bus.pending = (1 << 12) | (1 << 10);
    for (a, level) in [(0x2510_0000, 12), (0x2511_0000, 10)] {
        bus.store_long(a, 0).unwrap();
        bus.store_byte(a, 0).unwrap();
        assert_eq!(bus.level(), level);
        bus.store_word(a, 0).unwrap();
    }
    assert_eq!(bus.level(), 0);
}

#[test]
fn dmac_burst_feeds_sprite_latch_from_selected_character_bank() {
    let mut bus = test_bus(&[]);
    bus.store_word(0x040c_0086, 0xffff).unwrap();
    let header = [0x8000_0000, 0x1234_5678, 0x89ab_cdef, 0x1010_2020];
    for (i, value) in header.into_iter().enumerate() {
        bus.store_long(0x041f_fff0 + 4 * i as u32, value).unwrap();
    }
    for (a, v) in [
        (0xffff_ff80, 0x241f_fff0),
        (0xffff_ff84, 0x2400_0000),
        (0xffff_ff88, 1),
        (0xffff_ff8c, 0x0e01),
        (0xffff_ffb0, 1),
    ] {
        bus.store_long(a, v).unwrap();
    }
    bus.retire(2).unwrap();
    bus.store_word(0x040c_0000, 0x4567).unwrap();
    bus.store_word(0x040c_0082, 9).unwrap();
    bus.store_word(0x040c_0082, 8).unwrap();
    bus.store_byte(0x0400_0007, 0xff).unwrap();
    bus.store_word(0x040c_0086, 0).unwrap();
    assert_eq!(bus.long(0x041f_fff0), Ok(0));
    assert_eq!(bus.long(0x0400_0004), Ok(0x1234_56ff));
    let d = &bus.devices;
    let frame = d.video.frame(d.characters.bytes(), d.colors());
    assert_eq!(&frame.list[..4], &header);
    assert_eq!(frame.scroll[0], 0x4567_0000);
}

#[test]
fn graphics_aperture_is_id_only_and_does_not_expand_instruction_memory() {
    let mut bus = test_bus(&[]);
    for bank in [0, 2, 7, 0xffff] {
        bus.store_word(0x040c_0088, bank).unwrap();
        bus.store_word(0x0420_0554, 0xaa).unwrap();
        bus.store_word(0x0420_0aaa, 0x55).unwrap();
        assert_eq!(bus.long(0x2420_0000), Ok(0x0404_adad));
        assert_eq!(bus.word(0x0420_0000), Ok(0));
        assert_eq!(bus.byte(0x0420_0000), Ok(0));
        assert_eq!(bus.long(0x0420_0004), Ok(0));
    }
    assert!(bus.fetch(0x0420_0000).is_err());
    assert!(bus.long(0x0440_0000).is_err());
    assert!(bus.store_byte(0x0506_0000, 1).is_err());
    assert_eq!(bus.word(0x0514_0002), Ok(0));
    for a in [0x07ff_000c, 0x07ff_0048] {
        bus.store_long(a, 1).unwrap();
        assert!(bus.long(a).is_err());
    }
}
