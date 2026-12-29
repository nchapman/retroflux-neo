use super::*;
use crate::mvs::tests::protected;

static RAM: [u8; 0x10000] = [0; 0x10000];

fn word(bus: &mut ProgramBus, addr: u32) -> u16 {
    assert!(bus.guards_read(addr), "{addr:06x}");
    bus.guarded_read(&RAM, addr)
}

fn byte(bus: &mut ProgramBus, addr: u32) -> u8 {
    assert!(bus.guards_read(addr), "{addr:06x}");
    bus.guarded_read_byte(&RAM, addr)
}

/// The banked long at `addr`, which `protected` fills with its own offset.
fn shown(bus: &ProgramBus) -> u32 {
    bus.rom_long(0x200000).unwrap()
}

#[test]
fn ordinary_cartridges_have_no_device_in_the_window() {
    let bus = protected(Board::Standard, 2 * BANK);
    assert!(!bus.guards_read(0x200000) && !bus.guards_read(0x2ffffe));
}

#[test]
fn an_unselected_cartridge_does_not_answer_or_change() {
    let mut bus = protected(Board::Kof99, 9 * BANK);
    bus.empty = true;
    assert!(!bus.guards_read(0x2ffff8));
    bus.write_window(0x2ffff0, 0x4000, true);
    assert_eq!(bus.bank, 0);
}

#[test]
fn the_link_status_alternates_and_only_covers_data_in_its_first_page() {
    let mut bus = protected(Board::Link, 2 * BANK);
    assert_eq!([(); 3].map(|()| byte(&mut bus, 0x200000)), [8, 0, 8]);
    assert_eq!(word(&mut bus, 0x200000), 0);
    assert_eq!(word(&mut bus, 0x200002), 0);
    assert!(!bus.guards_read(0x200400));
    assert!(!bus.guards_fetch(0x200000));
}

#[test]
fn an_answer_is_read_from_the_top_with_some_addresses_swapping_nibbles() {
    let mut bus = protected(Board::FatalFury2, BANK);
    assert_eq!(word(&mut bus, 0x2ffff0), 0);
    bus.write_window(0x256782, 0, true);
    assert_eq!(word(&mut bus, 0x236000), 0xf0);
    assert_eq!(byte(&mut bus, 0x236005), 0x0f);
    assert_eq!(word(&mut bus, 0x23600c), 0x0f);
    // A byte write moves on. A word write there, or an even address, doesn't.
    bus.write_window(0x236001, 0, true);
    bus.write_window(0x236000, 0, false);
    assert_eq!(byte(&mut bus, 0x255551), 0xf0);
    for expected in [0x5a, 0x36, 0x01, 0] {
        bus.write_window(0x236001, 0, false);
        assert_eq!(byte(&mut bus, 0x255551), expected);
    }
    assert_eq!(byte(&mut bus, 0x255550), 0);
    assert_eq!(word(&mut bus, 0x200002), 0);
    assert!(!bus.guards_fetch(0x200000));
}

#[test]
fn each_answer_command_loads_its_own_bytes() {
    let mut bus = protected(Board::FatalFury2, BANK);
    for (addr, first) in [
        (0x211112, 0xff),
        (0x233332, 0x00),
        (0x242812, 0x81),
        (0x244442, 0x00),
        (0x255552, 0xff),
        (0x256782, 0xf0),
    ] {
        bus.write_window(addr, 0, true);
        assert_eq!(word(&mut bus, 0x200000), first, "{addr:06x}");
    }
}

#[test]
fn the_replaceable_header_leaves_the_bank_switch_alone() {
    let mut bus = protected(Board::Kof98, 6 * BANK);
    let original = u32::from_be_bytes(*b"NEO-");
    assert_eq!(bus.rom_long(0x100), Some(original));
    assert_eq!(bus.rom_long(0x400), Some(0x400));
    // The pin stores a second copy over the program, words exchanged.
    bus.write_window(0x20aaaa, 0x0090, true);
    assert_eq!(bus.rom_long(0x100), Some(0x00c2_00fd));
    assert_eq!(bus.rom_long(0x400), Some(0x00fd_00c2));
    bus.write_window(0x20aaaa, 0x1234, true);
    assert_eq!(bus.rom_long(0x100), Some(0x00c2_00fd));
    bus.write_window(0x20aaaa, 0x00f0, true);
    assert_eq!(bus.rom_long(0x100), Some(original));
    assert_eq!(bus.rom_long(0x400), Some(original.rotate_left(16)));
    bus.write_window(0x2ffff0, 2, true);
    assert_eq!(shown(&bus), 0x300000);
}

#[test]
fn each_vector_table_keeps_its_own_header_across_restore() {
    let mut bus = protected(Board::Kof98, 6 * BANK);
    let [original, replaced] = [u32::from_be_bytes(*b"NEO-"), 0x00c2_00fd];
    let revision = bus.revision();
    bus.map_vectors(true);
    bus.write_window(0x20aaaa, 0x0090, true);
    assert_eq!(bus.rom_long(0x100), Some(replaced));
    assert_ne!(bus.revision(), revision);
    bus.map_vectors(false);
    assert_eq!(bus.rom_long(0x100), Some(original));
    assert_eq!(bus.rom_long(0x400), Some(0x00fd_00c2));

    let state = saved(&bus);
    let mut fresh = protected(Board::Kof98, 6 * BANK);
    let loaded = fresh.protection.load(&mut Reader::new(&state)).unwrap();
    fresh.map_vectors(false);
    fresh.protect(loaded);
    assert_eq!(fresh.rom_long(0x100), Some(original));
    fresh.map_vectors(true);
    assert_eq!(fresh.rom_long(0x100), Some(replaced));
    let plain = protected(Board::Kof98, 6 * BANK);
    let loaded = fresh.protection.load(&mut Reader::new(&saved(&plain)));
    fresh.protect(loaded.unwrap());
    assert!(fresh.cart == plain.cart);
}

#[test]
fn a_header_command_can_arrive_in_bytes() {
    let mut bus = protected(Board::Kof98, 6 * BANK);
    bus.write_window(0x20aaab, 0x90, false);
    assert_eq!(bus.rom_long(0x100), Some(0x00c2_00fd));
    // The upper byte passes through zero, then lands in both halves.
    bus.write_window(0x20aaab, 0xf0, false);
    bus.write_window(0x20aaaa, 0x90, false);
    bus.write_window(0x20aaab, 0x90, false);
    assert_eq!(bus.rom_long(0x100), Some(u32::from_be_bytes(*b"NEO-")));
    bus.write_window(0x20aaaa, 0, false);
    assert_eq!(bus.rom_long(0x100), Some(0x00c2_00fd));
}

#[test]
fn metal_slug_x_streams_program_bits_from_a_counter_or_from_work_ram() {
    let mut bus = protected(Board::MetalSlugX, 5 * BANK);
    bus.cart[0xdedd2 ^ 1] = 0b1010_0000;
    bus.cart[0xdedd3 ^ 1] = 0b1000_0000;
    assert_eq!(word(&mut bus, 0x2fffe8), 0);
    bus.write_window(0x2fffe2, 1, true);
    let bits = [(); 9].map(|()| word(&mut bus, 0x2fffe8));
    assert_eq!(bits, [1, 0, 1, 0, 0, 0, 0, 0, 1]);
    // Bytes see the program and don't count.
    let plain = bus.cart_word(BANK + 0xfffe8).to_be_bytes();
    assert_eq!([0x2fffe8, 0x2fffe9].map(|a| byte(&mut bus, a)), plain);
    bus.write_window(0x2fffea, 0, true);
    assert_eq!(word(&mut bus, 0x2fffe8), 1);

    bus.write_window(0x2fffe4, 0xfff, true);
    let mut ram = RAM;
    for (position, bit) in [(1, 1), (2, 0), (3, 1), (9, 1)] {
        ram[0xf00a] = position;
        assert_eq!(bus.guarded_read(&ram, 0x2fffe8), bit);
    }
    bus.write_window(0x2fffe0, 0, true);
    assert_eq!(word(&mut bus, 0x2fffe8), 0);
}

#[test]
fn metal_slug_x_only_switches_banks_at_the_exact_port() {
    let mut bus = protected(Board::MetalSlugX, 5 * BANK);
    bus.write_window(0x2ffff2, 2, true);
    assert_eq!(shown(&bus), 0x100000);
    bus.write_window(0x2ffff0, 2, true);
    assert_eq!(shown(&bus), 0x300000);
    bus.write_window(0x2ffff0, 9, false);
    assert_eq!(shown(&bus), 0x200000);
}

#[test]
fn an_sma_bank_number_is_spread_over_six_data_lines() {
    for (board, port, lines, banks) in [
        (
            Board::Kof99,
            0x2ffff0,
            [14, 6, 8, 10, 12, 5],
            [0x200000, 0x300000, 0x4cc000, 0x507800, 0x524800, 0x698000],
        ),
        (
            Board::Garou,
            0x2fffc0,
            [5, 9, 7, 6, 14, 12],
            [0x200000, 0x300000, 0x380000, 0x3f0000, 0x598000, 0x558000],
        ),
        (
            Board::MetalSlug3,
            0x2fffe4,
            [14, 12, 15, 6, 3, 9],
            [0x120000, 0x140000, 0x170000, 0x1e0000, 0x2a0000, 0x420000],
        ),
        (
            Board::Garouh,
            0x2fffc0,
            [4, 8, 14, 2, 11, 13],
            [0x200000, 0x300000, 0x380000, 0x3c8000, 0x698000, 0x558000],
        ),
        (
            Board::MetalSlug3a,
            0x2fffe4,
            [15, 3, 1, 6, 12, 11],
            [0x130000, 0x140000, 0x180000, 0x1f0000, 0x2b0000, 0x430000],
        ),
        (
            Board::Kof2000,
            0x2fffec,
            [15, 14, 7, 3, 10, 5],
            [0x200000, 0x300000, 0x4f7800, 0x507800, 0x524000, 0x718000],
        ),
    ] {
        let mut bus = protected(board, 9 * BANK);
        assert_eq!(shown(&bus), 0x100000);
        for (line, base) in lines.into_iter().zip(banks) {
            bus.write_window(port, 1 << line, true);
            assert_eq!(shown(&bus), base, "{port:06x} {line}");
        }
        // Bytes and other addresses do nothing.
        bus.write_window(port, 0, false);
        bus.write_window(port + 4, 0, true);
        assert_eq!(shown(&bus), banks[5]);
        // Most boards have no use for the highest numbers.
        bus.write_window(port, 0xffff, true);
        let highest = if board == Board::Garouh { 0x100000 } else { 0 };
        assert_eq!(shown(&bus), highest);
        bus.reset_bank();
        assert_eq!(shown(&bus), 0x100000);
    }
}

#[test]
fn an_sma_answers_its_check_address_over_the_bank() {
    let mut bus = protected(Board::MetalSlug3, 9 * BANK);
    assert_eq!(word(&mut bus, 0x2fe446), 0x9a37);
    assert_eq!(byte(&mut bus, 0x2fe447), 0x37);
    assert_eq!(word(&mut bus, 0x2fe448), 0x1f);
    assert_eq!(word(&mut bus, 0x2fe44a), 0xe448);
    assert!(bus.guards_fetch(0x2fe446));
}

#[test]
fn sma_random_numbers_shift_with_every_read_and_survive_reset() {
    let mut bus = protected(Board::Garou, 9 * BANK);
    let first = [(); 4].map(|()| word(&mut bus, 0x2fffcc));
    // The third value is the first with an odd number of tapped bits.
    assert_eq!(first, [0x2345, 0x468a, 0x8d14, 0x1a29]);
    bus.reset_bank();
    // Either address, and even a byte, moves the same register.
    let mut other = protected(Board::Garou, 9 * BANK);
    for _ in 0..4 {
        byte(&mut other, 0x2ffff1);
    }
    assert_eq!(word(&mut bus, 0x2ffff0), word(&mut other, 0x2fffcc));
}

#[test]
fn pvc_ram_covers_the_top_of_the_window_in_word_order() {
    let mut bus = protected(Board::Svc, 8 * BANK);
    bus.write_window(0x2fe000, 0x1234, true);
    assert_eq!(byte(&mut bus, 0x2fe000), 0x12);
    bus.write_window(0x2fe001, 0x56, false);
    assert_eq!(word(&mut bus, 0x2fe000), 0x1256);
    assert!(!bus.guards_read(0x2fdffe));
    bus.write_window(0x2fdffe, 0xffff, true);
    assert_eq!(bus.read_word(0x2fdffe), Some(0xdffc));
    bus.reset_bank();
    assert_eq!(word(&mut bus, 0x2fe000), 0x1256);
}

#[test]
fn a_pvc_unpacks_and_packs_colors() {
    let mut bus = protected(Board::Svc, 8 * BANK);
    // Dark, green low, red low; then blue 0xa, green 0xb and red 0xc.
    bus.write_window(0x2fffe0, 0b1101_1100_1011_1010, true);
    assert_eq!(word(&mut bus, 0x2fffe2), 0b1_0110 << 8 | 0b1_0101);
    assert_eq!(word(&mut bus, 0x2fffe4), 1 << 8 | 0b1_1001);
    // Packing takes the channels in the same layout.
    bus.write_window(0x2fffe8, 0b1_0110 << 8 | 0b1_0101, true);
    bus.write_window(0x2fffea, 1 << 8 | 0b1_1001, true);
    assert_eq!(word(&mut bus, 0x2fffec), 0b1101_1100_1011_1010);
}

#[test]
fn a_pvc_bank_is_any_offset_after_the_first() {
    let mut bus = protected(Board::MetalSlug5, 8 * BANK);
    assert_eq!(shown(&bus), 0x100000);
    bus.cart[0x108] &= !0x10;
    bus.write_window(0x2ffff2, 0x2300, true);
    bus.write_window(0x2ffff0, 0x0400, true);
    assert_eq!(shown(&bus), 0x230004);
    // The outer bits read back clear, yet they count when written.
    bus.write_window(0x2ffff0, 0x0500, true);
    assert_eq!(bus.window, 0x230005);
    assert_eq!(word(&mut bus, 0x2ffff0), 0x04a0);
    bus.write_window(0x2ffff2, 0xa300, true);
    assert_eq!(bus.window, 0xa30004);
    assert_eq!(word(&mut bus, 0x2ffff2), 0x2300);
    // Beyond the chips there is nothing to read.
    assert_eq!(bus.cart_word(bus.bank_offset(0x200000)), 0);
    // KOF 2003 has a header bit that counts from the second megabyte.
    bus.cart[0x108] |= 0x10;
    bus.write_window(0x2ffff2, 0x2300, true);
    assert_eq!(shown(&bus), 0x330004);
    bus.reset_bank();
    assert_eq!(shown(&bus), 0x100000);
}

fn saved(bus: &ProgramBus) -> Vec<u8> {
    let mut bytes = vec![0; 0x3000];
    let mut w = Writer::new(&mut bytes);
    bus.protection.save(&mut w).unwrap();
    bytes
}

#[test]
fn devices_resume_from_their_saved_state() {
    for (board, writes) in [
        (Board::Link, vec![]),
        (Board::FatalFury2, vec![(0x242812, 0)]),
        (Board::Kof98, vec![(0x20aaaa, 0x90)]),
        (Board::MetalSlugX, vec![(0x2fffe2, 1)]),
        (Board::Kof99, vec![(0x2ffff0, 0x4000)]),
        (Board::Kof2003, vec![(0x2ffff2, 0x0012), (0x2fe000, 0x1234)]),
    ] {
        let mut bus = protected(board, 9 * BANK);
        for (addr, value) in writes {
            bus.write_window(addr, value, true);
        }
        for addr in [0x200000, 0x2fffe8, 0x2ffff8] {
            if bus.guards_read(addr) {
                word(&mut bus, addr);
            }
        }
        let state = saved(&bus);
        let mut fresh = protected(board, 9 * BANK);
        assert!(saved(&fresh) != state);
        let loaded = fresh.protection.load(&mut Reader::new(&state)).unwrap();
        fresh.bank = bus.bank;
        fresh.protect(loaded);
        assert!(saved(&fresh) == state);
        assert_eq!(fresh.window, bus.window);
        assert!(fresh.cart == bus.cart);
    }
}

#[test]
fn impossible_device_states_are_rejected() {
    for (board, bytes) in [
        (Board::Link, 1u32),
        (Board::Kof98, 0x0300_0000),
        (Board::Kof99, 0x100000),
        (Board::Svc, 0x1100000),
    ] {
        let mut state = vec![0; 0x3000];
        state[..4].copy_from_slice(&bytes.to_le_bytes());
        let bus = protected(board, 9 * BANK);
        assert!(bus.protection.load(&mut Reader::new(&state)).is_err());
        assert!(bus.protection.load(&mut Reader::new(&[])).is_err());
    }
}

#[test]
fn a_header_word_command_needs_the_exact_address() {
    let mut bus = protected(Board::Kof98, 6 * BANK);
    bus.write_window(0x20aaab, 0x0090, true);
    assert_eq!(bus.rom_long(0x100), Some(u32::from_be_bytes(*b"NEO-")));
}

#[test]
fn a_reset_forgets_half_a_header_command_but_keeps_the_header() {
    let mut bus = protected(Board::Kof98, 6 * BANK);
    bus.write_window(0x20aaaa, 0x0090, true);
    bus.write_window(0x20aaaa, 0x1200, true);
    bus.reset_bank();
    assert_eq!(bus.rom_long(0x100), Some(0x00c2_00fd));
    // The upper byte is zero again, so the lower one completes a command.
    bus.write_window(0x20aaab, 0xf0, false);
    assert_eq!(bus.rom_long(0x100), Some(u32::from_be_bytes(*b"NEO-")));
}
