use super::*;

pub(super) fn fixture(placement: Placement) -> ProgramBus {
    let mut bios = vec![0; 0x20000];
    // SSP 0x0010_ff00, PC 0x00c0_0080, first word NOP.
    bios[..8].copy_from_slice(&[0x10, 0, 0x00, 0xff, 0xc0, 0x00, 0x80, 0]);
    bios[0x7e..0x82].copy_from_slice(&[0xab, 0xcd, 0x71, 0x4e]);
    let cart = match placement {
        Placement::Linear => vec![0x55; BANK / 2],
        Placement::ExchangeHalves => [vec![0x66; BANK], vec![0x77; BANK]].concat(),
    };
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
    assert!(!bus.write_byte(0x3a0011, 1));
    assert!(bus.write_byte(0x3a0013, 0));
    assert_eq!(bus.read_word(0x7e), Some(0x7777));
    assert_eq!(bus.read_word(0xc0007e), Some(0xcdab));
    assert_eq!(bus.read_word(0x80), Some(0x7777));
    assert_eq!(bus.read_word(0xc00080), Some(0x4e71));
    assert!(bus.write_byte(0x3a0023, 0xff));
    assert_eq!(bus.read_word(0x7e), Some(0xcdab));
    assert!(bus.write_byte(0x3a0013, 1));
    assert_eq!(bus.reset_fetch().unwrap(), first);
}

#[test]
fn exchanged_halves_have_independent_fixed_and_initial_banked_windows() {
    let bus = fixture(Placement::ExchangeHalves);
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
