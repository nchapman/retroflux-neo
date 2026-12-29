use super::*;

pub(super) fn fixture(placement: Placement) -> ProgramBus {
    let cart = match placement {
        Placement::Linear => vec![0x55; BANK / 2],
        Placement::ExchangeHalves => [vec![0x66; BANK], vec![0x77; BANK]].concat(),
        _ => unreachable!("not a one-chip board"),
    };
    with_program(placement, vec![cart])
}

pub(super) fn banked() -> ProgramBus {
    with_program(
        Placement::Linear,
        vec![
            vec![0x77; BANK],
            [vec![0x66; BANK], vec![0xaa; BANK]].concat(),
        ],
    )
}

/// A cartridge whose program space is `size` bytes, each long holding its
/// own address, with one of the catalog's boards around it.
pub(crate) fn protected(board: Board, size: usize) -> ProgramBus {
    let cart = (0..size as u32 / 4)
        .flat_map(|i| (i * 4).rotate_left(16).to_le_bytes())
        .collect();
    let mut bus = with_program(Placement::Linear, vec![cart]);
    bus.protect(Protection::new(board, &bus.cart));
    bus
}

fn with_program(placement: Placement, cart: Vec<Vec<u8>>) -> ProgramBus {
    let mut bios = vec![0; 0x20000];
    // SSP 0x0010_ff00, PC 0x00c0_0080, first word NOP.
    bios[..8].copy_from_slice(&[0x10, 0, 0x00, 0xff, 0xc0, 0x00, 0x80, 0]);
    bios[0x7e..0x82].copy_from_slice(&[0xab, 0xcd, 0x71, 0x4e]);
    let graphics = video::Graphics::new(
        320,
        vec![0; 0x20000],
        vec![0; 0x20000],
        vec![vec![0; 64]; 2],
    );
    ProgramBus::assemble(
        "fixture",
        placement,
        cart,
        bios,
        Vec::new(),
        vec![0; 256],
        graphics,
    )
}

#[test]
fn reset_uses_board_vectors_and_fetches_the_first_instruction_in_word_order() {
    let mut bus = fixture(Placement::Linear);
    assert_eq!(
        bus.reset_fetch().unwrap(),
        ResetFetch {
            set: "fixture",
            stack: 0x10ff00,
            pc: 0xc00080,
            word: 0x4e71,
        }
    );
    assert_eq!(bus.read_word(0xffc00080), Some(0x4e71));
    assert_eq!(bus.read_word(0xc00081), None);
    assert_eq!(bus.read_word(0x100000), None);
}

#[test]
fn switching_vectors_only_exchanges_the_first_128_bytes_and_reset_restores_them() {
    let mut bus = fixture(Placement::ExchangeHalves);
    let first = bus.reset_fetch().unwrap();
    assert_eq!(bus.read_word(0x7e), Some(0xcdab));
    assert_eq!(bus.read_word(0xc0007e), Some(0x7777));
    assert!(!bus.vector_strobe(0x3a0011));
    assert!(bus.vector_strobe(0x3a0013));
    assert_eq!(bus.read_word(0x7e), Some(0x7777));
    assert_eq!(bus.read_word(0xc0007e), Some(0xcdab));
    assert_eq!(bus.read_word(0x80), Some(0x7777));
    assert_eq!(bus.read_word(0xc00080), Some(0x4e71));
    assert!(bus.vector_strobe(0x3a0023));
    assert_eq!(bus.read_word(0x7e), Some(0xcdab));
    assert!(bus.vector_strobe(0x3a0013));
    assert_eq!(bus.reset_fetch().unwrap(), first);
}

#[test]
fn exchanged_halves_have_independent_fixed_and_initial_banked_windows() {
    let mut bus = fixture(Placement::ExchangeHalves);
    // Selector 1 starts at 2 MiB, beyond this board's last byte.
    bus.write_window(0x2ffff0, 1, false);
    assert_eq!(bus.read_word(0x80), Some(0x7777));
    assert_eq!(bus.read_word(0x0ffffe), Some(0x7777));
    assert_eq!(bus.read_word(0x200000), Some(0x6666));
    assert_eq!(bus.read_word(0x2ffffe), Some(0x6666));
}

#[test]
fn short_program_is_padded_before_mapping_both_windows() {
    let bus = fixture(Placement::Linear);
    for base in [0, 0x200000] {
        assert_eq!(bus.read_word(base + 0x7fffe), Some(0x5555));
        assert_eq!(bus.read_word(base + 0x80000), Some(0));
        assert_eq!(bus.read_word(base + 0xffffe), Some(0));
    }
}

#[test]
fn invalid_reset_fetch_fails_instead_of_fabricating_a_word() {
    let mut bus = fixture(Placement::Linear);
    bus.bios[6] = 0x81;
    assert!(bus.reset_fetch().is_err());
    bus.bios[4] = 0x30;
    bus.bios[6] = 0;
    assert!(bus.reset_fetch().is_err());
}

#[test]
fn first_socket_exchange_precedes_concatenation_and_final_page_padding() {
    let mut bus = with_program(
        Placement::ExchangeHalves,
        vec![
            [vec![0x11; BANK], vec![0x22; BANK]].concat(),
            vec![0x33; BANK / 2],
        ],
    );
    assert_eq!(bus.read_word(0xffffe), Some(0x2222));
    assert_eq!(bus.read_word(0x2ffffe), Some(0x1111));
    bus.write_window(0x2ffff1, 1, false);
    assert_eq!(bus.read_word(0x27fffe), Some(0x3333));
    assert_eq!(bus.read_word(0x280000), Some(0));
    bus.reset_fetch().unwrap();
    assert_eq!(bus.read_word(0x200000), Some(0x1111));
}

#[test]
fn sample_chips_use_v1_stride_and_leave_the_short_final_socket_zero_filled() {
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [("second", b"abc".as_slice()), ("first", b"123456789")] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let mut game = Archive::open(&bytes).unwrap();
    let chips = [Member::new(9, 0xcbf43926), Member::new(3, 0x352441c2)];
    let samples = ProgramBus::read_samples(&mut game, &chips).unwrap();
    assert_eq!(&samples[..12], b"123456789abc");
    assert_eq!(&samples[12..], &[0; 6]);
    assert!(ProgramBus::read_samples(&mut game, &[chips[0], Member::new(3, 1)]).is_err());
}

#[test]
fn a_complete_cartridge_loads_every_region_with_either_firmware_layout() {
    use crate::catalog::tests::{cartridge, firmware};

    // One program, two sprite chips, one sample chip, then fixed and sound.
    let game = cartridge("puzzledp");
    for (index, size) in [(0, 0x20000), (1, 0x20000), (11, 0x80000), (15, 0x20000)] {
        let system = firmware(index, &[0x4e71]);
        let mut bus = ProgramBus::load_with_bios(&game, &system, index as u8).unwrap();
        assert_eq!(
            bus.reset_fetch().unwrap(),
            ResetFetch {
                set: "puzzledp",
                stack: 0x10ff00,
                pc: 0xc00080,
                word: 0x4e71,
            }
        );
        assert_eq!(bus.read_word(0x80), Some(0x0101));
        assert_eq!(bus.graphics.width, 304);
        assert!(bus.samples[..1024].iter().all(|&v| v == 4));
        assert_eq!((bus.sound.len(), bus.sound[0]), (0x20000, 6));
        assert!(bus.delta.is_none());
        assert_eq!(usize::from(bus.bios_index), index);
        // Only an alternate BIOS mounts the board's own sound program.
        assert_eq!(bus.sm1.first().copied(), (index != 0).then_some(0x76));
        assert!(size == 0x80000 || bus.bios[size..].iter().all(|&v| v == 0));
        assert!(ProgramBus::load_with_bios(&game, &system, 28).is_err());
    }
}

#[test]
fn a_substituted_bios_is_the_one_the_board_reports() {
    use crate::catalog::tests::{cartridge, firmware};

    let game = cartridge("puzzledp");
    let system = firmware(4, &[0x4e71]);
    for (wanted, found) in [(4, 4), (3, 4), (1, 0), (8, 0), (15, 0)] {
        let bus = ProgramBus::load_with_bios(&game, &system, wanted).unwrap();
        assert_eq!(bus.bios_index, found, "{wanted}");
        assert_eq!(bus.sm1.is_empty(), found == 0);
    }
}

#[test]
fn missing_system_roms_are_all_named() {
    use crate::catalog::{SYSTEM_ROMS, tests::cartridge};
    use crate::media::tests::{fixture, generated};

    let game = cartridge("puzzledp");
    let load = |chips: &[Vec<u8>]| {
        let system = fixture(&chips.iter().map(Vec::as_slice).collect::<Vec<_>>());
        ProgramBus::load(&game, &system).err().unwrap()
    };
    let [default, usa] = [0, 3].map(|i: usize| generated(SYSTEM_ROMS[i].1, vec![0; 64]));
    let sound = generated(catalog::SM1, vec![0; 64]);
    assert_eq!(
        load(&[usa, sound.clone()]),
        "neogeo.zip: missing sp-s3.sp1 (CRC 91b64be3), sfix.sfix (CRC c2ea0cfd)"
    );
    // A chip of the wrong length is no better than an absent one.
    let text = generated(Member::new(0x10000, catalog::SFIX.crc), vec![0; 64]);
    assert_eq!(
        load(&[default, sound, text]),
        "neogeo.zip: missing sfix.sfix (CRC c2ea0cfd)"
    );
}

#[test]
fn a_separate_delta_region_loads_beside_the_first_sample_region() {
    use crate::catalog::{PLAIN, Set, tests::firmware};
    use crate::media::tests::{fixture, generated};

    // Only the largest catalog entries have dedicated Delta-T chips.
    const CHIPS: [Member; 7] = [
        Member::new(0x80000, 1),
        Member::new(64, 2),
        Member::new(64, 3),
        Member::new(512, 4),
        Member::new(256, 5),
        Member::new(0x20000, 6),
        Member::new(0x20000, 7),
    ];
    let set = Set {
        id: "generated",
        width: 320,
        program: &[CHIPS[0]],
        sprites: &[CHIPS[1], CHIPS[2]],
        samples: &[CHIPS[3]],
        delta: &[CHIPS[4]],
        fixed: Some(CHIPS[5]),
        sound: CHIPS[6],
        ..PLAIN
    };
    let chips = CHIPS.map(|m| generated(m, vec![m.crc as u8; m.size - 4]));
    let game = fixture(&chips.each_ref().map(Vec::as_slice));
    let mut archive = Archive::open(&game).unwrap();
    let bus = ProgramBus::load_cartridge(&mut archive, &set, &firmware(0, &[]), 0).unwrap();
    let delta = bus.delta.expect("dedicated Delta-T chips");
    assert_eq!((bus.samples.len(), bus.samples[0]), (512, 4));
    assert_eq!((delta.len(), delta[0]), (256, 5));
}

#[test]
fn interleaved_program_chips_alternate_words_before_the_banked_chip() {
    let mut bus = with_program(
        Placement::Interleaved,
        vec![
            [0x11, 0x22].repeat(BANK / 4),
            [0x33, 0x44].repeat(BANK / 4),
            vec![0x55; BANK],
        ],
    );
    assert_eq!(bus.rom_long(0x80), Some(0x22114433));
    assert_eq!(bus.rom_long(0xffffc), Some(0x22114433));
    assert_eq!(bus.read_word(0x200000), Some(0x5555));
    bus.write_window(0x2ffff0, 1, true);
    assert_eq!(bus.read_word(0x200000), Some(0x5555));
}

#[test]
fn byte_wide_program_chips_alternate_bytes_before_the_banked_chip() {
    let bus = with_program(
        Placement::Bytes,
        vec![
            [0x11, 0x22].repeat(BANK / 4),
            [0x33, 0x44].repeat(BANK / 4),
            vec![0x55; BANK],
        ],
    );
    assert_eq!(bus.rom_long(0x80), Some(0x33114422));
    assert_eq!(bus.rom_long(0xffffc), Some(0x33114422));
    assert_eq!(bus.read_word(0x200000), Some(0x5555));
}

#[test]
fn overlay_chips_replace_the_start_of_the_program_and_an_undumped_sample_is_silent() {
    use crate::catalog::{PLAIN, Set, tests::firmware};
    use crate::media::tests::{fixture, generated};

    const UNDUMPED: Member = Member::new(256, 0);
    const CHIPS: [Member; 7] = [
        Member::new(0x100000, 1),
        Member::new(0x20000, 2),
        Member::new(0x20000, 3),
        Member::new(64, 4),
        Member::new(64, 5),
        Member::new(0x20000, 6),
        Member::new(0x20000, 7),
    ];
    let set = Set {
        id: "generated",
        program: &[CHIPS[0]],
        overlay: &[CHIPS[1], CHIPS[2]],
        sprites: &[CHIPS[3], CHIPS[4]],
        fixed: Some(CHIPS[5]),
        sound: CHIPS[6],
        samples: &[UNDUMPED],
        ..PLAIN
    };
    let chips = CHIPS.map(|m| generated(m, vec![m.crc as u8; m.size - 4]));
    let game = fixture(&chips.each_ref().map(Vec::as_slice));
    let mut archive = Archive::open(&game).unwrap();
    let bus = ProgramBus::load_cartridge(&mut archive, &set, &firmware(0, &[]), 0).unwrap();
    let words = [0x80, 0x1ff00, 0x20000, 0x3ff00, 0x40000].map(|at| bus.read_word(at).unwrap());
    assert_eq!(words, [0x0202, 0x0202, 0x0303, 0x0303, 0x0101]);
    assert_eq!(bus.samples, [0; 256]);
}

#[test]
fn a_jamma_board_loads_its_own_bios_banks_and_never_shows_the_game_vectors() {
    use crate::catalog::{PLAIN, Set, tests::firmware};
    use crate::media::tests::{fixture, generated};

    const CHIPS: [Member; 5] = [
        Member::new(0x80000, 1),
        Member::new(0x100000, 2),
        Member::new(0x400000, 3),
        Member::new(0x400000, 4),
        Member::new(0x80000, 5),
    ];
    let set = Set {
        id: "generated",
        wiring: Wiring::Dedicated,
        bios: Some(CHIPS[0]),
        program: &[CHIPS[1]],
        sprites: &[CHIPS[2], CHIPS[3]],
        sound: CHIPS[4],
        ..PLAIN
    };
    let raw = CHIPS.map(|m| {
        // Each 128 KiB of the system ROM holds its own number.
        let byte = |i: usize| if m == CHIPS[0] { i >> 17 } else { i ^ (i >> 9) } as u8;
        generated(m, (0..m.size - 4).map(byte).collect())
    });
    let game = fixture(&raw.each_ref().map(Vec::as_slice));
    let mut archive = Archive::open(&game).unwrap();
    // Not even a Universe BIOS replaces the board's own.
    for index in [0, 19] {
        let system = firmware(usize::from(index), &[]);
        let mut bus = ProgramBus::load_cartridge(&mut archive, &set, &system, index).unwrap();
        assert_eq!(
            [0xc00000, 0xc20000, 0xc40000, 0xc60000].map(|at| bus.read_word(at)),
            [0x0101, 0x0202, 0x0202, 0x0202].map(Some)
        );
        // The last bank repeats through the rest of the megabyte.
        assert_eq!(bus.read_word(0xc80000), Some(0x0202));
        assert_eq!(bus.read_word(0xce0000), Some(0x0202));
        assert_eq!(bus.rom_long(0xc7fffe), Some(0x0202_0202));
        for board in [false, true] {
            bus.map_vectors(board);
            assert_eq!(bus.read_word(0xc00000), Some(0x0101));
        }
        assert_eq!(bus.bios_index, 0);
        assert!(bus.sound == cipher::sound(raw[4].clone()));
    }
}

#[test]
fn the_sma_program_sits_at_the_end_of_the_fixed_page() {
    let bus = with_program(
        Placement::Sma,
        vec![vec![0x11; 0x40000], vec![0x22; BANK], vec![0x33; BANK]],
    );
    assert_eq!(bus.read_word(0xbfffe), Some(0));
    assert_eq!(bus.read_word(0xc0000), Some(0x1111));
    assert_eq!(bus.read_word(0xffffe), Some(0x1111));
    assert_eq!(bus.read_word(0x200000), Some(0x2222));
    assert_eq!(bus.cart.len(), 3 * BANK);
}

#[test]
fn a_game_with_its_own_bios_runs_it_unless_a_universe_bios_is_chosen() {
    use crate::catalog::tests::{cartridge, firmware};

    let game = cartridge("irrmaze");
    let load = |index| {
        ProgramBus::load_with_bios(&game, &firmware(index, &[0x4e71]), index as u8).unwrap()
    };
    for (index, kept, own) in [(0, 0, true), (3, 0, true), (19, 19, false)] {
        let bus = load(index);
        assert_eq!(bus.bios[0x80..0x82] != [0x71, 0x4e], own, "{index}");
        assert_eq!(usize::from(bus.bios_index), kept);
        assert!(bus.sm1.is_empty());
        assert!(bus.panel == Panel::Trackball);
    }
}

#[test]
fn a_scrambled_cartridge_is_plain_once_loaded() {
    use crate::catalog::{PLAIN, Set, tests::firmware};
    use crate::media::tests::{fixture, generated};

    const CHIPS: [Member; 5] = [
        Member::new(0x100000, 1),
        Member::new(0x80000, 2),
        Member::new(0x80000, 3),
        Member::new(0x80000, 4),
        Member::new(0x400000, 5),
    ];
    let set = Set {
        id: "generated",
        width: 320,
        wiring: Wiring::Cmc50,
        board: Board::Pnyaa,
        program: &[CHIPS[0]],
        sprites: &[CHIPS[1], CHIPS[2]],
        sound: CHIPS[3],
        samples: &[CHIPS[4]],
        ..PLAIN
    };
    let raw = CHIPS.map(|m| {
        generated(
            m,
            (0..m.size - 4)
                .map(|i| (i ^ (i >> 8) ^ (i >> 16)) as u8)
                .collect(),
        )
    });
    let game = fixture(&raw.each_ref().map(Vec::as_slice));
    let mut archive = Archive::open(&game).unwrap();
    let bus = ProgramBus::load_cartridge(&mut archive, &set, &firmware(0, &[]), 0).unwrap();
    let sound = cipher::sound(raw[3].clone());
    assert!(bus.sound == sound);
    let mut samples = raw[4].clone();
    cipher::samples(set.board, &mut samples);
    assert!(bus.samples == samples && samples != raw[4]);
}
