use super::*;

#[test]
fn half_megabyte_p1_has_zero_padding_for_data_and_prefetch() {
    let mut bus = main_bus();
    assert_eq!(bus.read16(0, 0x7fffe), 0x5555);
    for addr in [0x80000, 0xffffe] {
        assert_eq!(bus.read16(0, addr), 0);
        assert_eq!(bus.fetch16(0, addr), 0);
    }
}

#[test]
fn word_reads_respect_vectors_empty_sockets_and_the_last_cartridge_word() {
    let mut bus = MainBus::new(banked());
    for empty in [false, true] {
        bus.program.empty = empty;
        for vectors in [false, true] {
            bus.program.board_vectors = vectors;
            for addr in [0x7e, 0x80, 0x3fe, 0x400, 0x0ffffe, 0xff000080] {
                let word = bus.program.read_word(addr).unwrap();
                assert_eq!(bus.read16(0, addr), word);
                assert_eq!(bus.fetch16(0, addr), word);
            }
        }
    }
}

#[test]
fn banked_words_follow_page_strobes_for_both_fetch_and_data() {
    for mut bus in [main_bus(), MainBus::new(banked())] {
        for bank in [0, 1, 7] {
            bus.write8(0, 0x2ffff1, bank);
            for address in [0x200000, 0x201ffe, 0x202000, 0x2ffffe] {
                let expected = bus.program.read_word(address).unwrap();
                assert_eq!(bus.fetch16(0, address), expected);
                assert_eq!(bus.read16(0, address), expected);
            }
        }
    }
}

#[test]
fn direct_long_reads_follow_the_starting_rom_even_across_pages() {
    let mut bus = MainBus::new(banked());
    assert_eq!(bus.read32(0, 0x0ffffe), 0x7777_6666);
    assert_eq!(bus.fetch32(0, 0x2ffffe), 0x6666_aaaa);
    assert_eq!(bus.program.read_word(0xc20000), Some(0));
    assert_eq!(bus.program.read_word(0xc80000), None);
    bus.program.bios[0x400] = 0xfe;
    assert_eq!(bus.read32(0, 0x3fe), 0x7777_0000);
    assert_eq!(bus.read32(0, 0xc003fe), 0);
    bus.write8(0, 0x3a0013, 0);
    assert_eq!(bus.fetch32(0, 0x3fe), 0x7777_7777);
    assert_eq!(bus.read32(0, 0xc003fe), 0xfe);
}

#[test]
fn work_ram_long_spills_into_sound_ram_instead_of_wrapping() {
    let mut bus = main_bus();
    bus.write32(0, 0x10fffe, 0x1234_abcd);
    assert_eq!(bus.read16(0, 0x100000), 0);
    assert_eq!(bus.read32(0, 0x1ffffe), 0x1234_abcd);
    assert_eq!(bus.fetch32(0, 0x10fffe), 0x1234_abcd);
}

#[test]
fn both_halves_of_a_bank_long_use_the_bank_handler() {
    let mut bus = MainBus::new(banked());
    bus.write32(80, 0x2ffffe, 1);
    assert_eq!(bus.read16(80, 0x200000), 0xaaaa);
    assert_eq!(bus.kick, None);
}

#[test]
fn sram_words_use_raw_offsets_while_reads_are_direct_mappings() {
    let mut bus = main_bus();
    bus.write16(0, 0xd00001, 0xabcd);
    assert_eq!(bus.backup[..4], [0; 4]);
    bus.write8(0, 0x3a001d, 0);
    bus.write16(0, 0xd00001, 0xabcd);
    assert_eq!(bus.backup[..4], [0, 0xcd, 0xab, 0]);
    bus.write32(0, 0xdffffe, 0x1234_5678);
    assert_eq!(bus.read16(0, 0xd00000), 0x5678);
    assert_eq!(bus.read32(0, 0xd0fffe), 0x1234_0000);
}

#[test]
fn word_handlers_keep_their_lane_and_region_at_the_last_address() {
    let mut bus = main_bus();
    bus.write16(0, 0x400001, 0x1234);
    assert_eq!(bus.read16(0, 0x400000), 0x1234);
    bus.write32(0, 0x7ffffe, 0xabcd_5678);
    assert_eq!(bus.read16(0, 0x400000), 0x5678);
    assert_eq!(bus.read32(0, 0xbffffe), u32::MAX);
}

#[test]
fn card_longs_transfer_each_connected_byte_through_the_first_handler() {
    for (card, expected) in [
        (Card::Absent, 0xffff_ffff),
        (Card::Normal, 0xff34_ff78),
        (Card::Wide, 0x1234_5678),
        (Card::WideProtected, 0),
    ] {
        let mut machine = program(&[0x60fe]);
        machine.mount_card(card);
        machine.bus.write32(0, 0x800010, 0x1234_5678);
        assert_eq!(machine.bus.read32(0, 0x820010), expected);
    }
}

#[test]
fn a_long_past_palette_ram_reads_the_next_allocation() {
    let mut bus = main_bus();
    bus.write16(0, 0x3c0000, 0);
    bus.write16(0, 0x3c0002, 0x4321); // first word of graphics RAM
    bus.write16(0, 0x401ffe, 0x1111);
    bus.write8(0, 0x3a000f, 0); // second palette bank
    bus.write16(0, 0x400000, 0x2222);
    bus.write16(0, 0x401ffe, 0x3333);
    assert_eq!(bus.read32(0, 0x401ffe), 0x3333_4321);
    bus.write8(0, 0x3a001f, 0); // back to the first
    assert_eq!(bus.read32(0, 0x401ffe), 0x1111_2222);
}

#[test]
fn gambling_inputs_cover_data_reads_but_not_instruction_fetches() {
    let mut machine = program(&[0x60fe]);
    machine.set_panel(Panel::Gambling);
    let bus = &mut machine.bus;
    // The fixture's short P1 mirrors its $55 fill into the banked window.
    for address in [0x202000, 0x240000] {
        assert_eq!(bus.read16(0, address), 0xffff);
        assert_eq!(bus.fetch8(0, address), 0x55);
        assert_eq!(bus.fetch16(0, address), 0x5555);
        assert_eq!(bus.fetch32(0, address), 0x5555_5555);
    }
}

// FBNeo 88e7f4a5 picks one handler from the first address. Expected values
// were observed from the pinned core with generated media, except the empty
// socket and wide card, which its libretro build cannot select.
#[test]
fn odd_reads_from_unmapped_space_do_not_reach_the_next_device() {
    let mut bus = main_bus();
    bus.write16(0, 0x3c0000, 0);
    bus.write16(0, 0x3c0002, 0x7777);
    bus.write16(0, 0x3c0000, 0);
    bus.write16(0, 0x400000, 0x6666);
    bus.write8(0, 0x3a001d, 0);
    bus.write16(0, 0xd00000, 0x3333);
    for next in [0x3c0000, 0x400000, 0x420000, 0xc00000, 0xd00000, 0x1000000] {
        assert_eq!(bus.read16(0, next - 1), 0xffff, "{next:x}");
        assert_eq!(bus.read32(0, next - 1), 0xffff_ffff, "{next:x}");
        assert_eq!(bus.read32(0, next - 3), 0xffff_ffff, "{next:x}");
    }
}

#[test]
fn odd_writes_to_unmapped_space_do_not_reach_the_next_device() {
    let mut bus = main_bus();
    bus.write8(0, 0x3a001d, 0);
    for next in [0x100000, 0x3c0002, 0x400000, 0xd00000] {
        bus.write16(0, next, 0x1111);
    }
    let before = [0x100000, 0x3c0000, 0x400000, 0xd00000].map(|a| bus.read16(0, a));
    for next in [0x100000, 0x3c0000, 0x400000, 0xd00000] {
        bus.write16(0, next - 1, 0xa1b2);
        bus.write32(0, next - 1, 0xa1b2_c3d4);
        bus.write32(0, next - 3, 0xa1b2_c3d4);
    }
    let after = [0x100000, 0x3c0000, 0x400000, 0xd00000].map(|a| bus.read16(0, a));
    assert_eq!(after, before);
}

#[test]
fn odd_words_between_direct_mappings_still_split_into_bytes() {
    let mut bus = main_bus();
    bus.write16(0, 0x100000, 0x1111);
    bus.program.cart.fill(0x55);
    bus.program.cart.resize(0x100000, 0x55);
    assert_eq!(bus.read16(0, 0x0fffff), 0x5511);
    bus.write16(0, 0x10ffff, 0xa1b2);
    assert_eq!(bus.read8(0, 0x10ffff), 0xa1);
    assert_eq!(bus.read16(0, 0x100000), 0xb211);
}

#[test]
fn an_odd_word_at_the_end_of_the_card_window_wraps_within_the_card() {
    for (card, expected) in [
        (Card::Absent, 0xffff),
        (Card::Normal, 0xa1ff),
        (Card::Wide, 0xa1b2),
    ] {
        let mut machine = program(&[0x60fe]);
        machine.mount_card(card);
        machine.bus.write16(0, 0xbfffff, 0xa1b2);
        assert_eq!(machine.bus.read16(0, 0xbfffff), expected);
    }
}

#[test]
fn transfers_out_of_an_empty_socket_stay_on_the_open_bus() {
    let mut bus = MainBus::new(banked());
    bus.program.empty = true;
    bus.write16(0, 0x100000, 0x1111);
    assert_eq!(bus.read16(0, 0x0fffff), 0xffff);
    assert_eq!(bus.read32(0, 0x0ffffe), 0xffff_ffff);
    assert_eq!(bus.read32(0, 0x0ffffd), 0xffff_ffff);
    bus.input.players[0] = 0x5a;
    assert_eq!(bus.read16(0, 0x2fffff), 0xffff);
    // The empty bank shares neogeoReadWord with the controls above it.
    let controls = u32::from(bus.read16(0, 0x300001));
    assert_eq!(controls >> 8, !0x5a & 0xff);
    assert_eq!(bus.read32(0, 0x2fffff), 0xffff_0000 | controls);
}

// Both cases differed from FBNeo 88e7f4a5 in `mise run probe -- edges`.
#[test]
fn an_odd_word_below_the_system_buttons_stays_on_the_open_bus() {
    let mut bus = main_bus();
    bus.input.buttons = 0x0f;
    assert_ne!(bus.read8(0, 0x380000), 0xff);
    assert_eq!(bus.read16(0, 0x37ffff), 0xffff);
    assert_eq!(bus.read32(0, 0x37fffd), 0xffff_ffff);
}

#[test]
fn an_odd_long_off_the_cartridge_reads_each_byte_from_its_own_device() {
    let mut bus = main_bus();
    bus.program.cart.fill(0x55);
    bus.input.players[0] = 0x84;
    let bytes: [u8; 4] = std::array::from_fn(|i| bus.read8(0, 0x2fffff + i as u32));
    assert_eq!(bytes[..2], [0x55, 0x7b]);
    assert_ne!(bytes[2], bytes[1]);
    assert_eq!(bus.read32(0, 0x2fffff), u32::from_be_bytes(bytes));
}

#[test]
fn a_guarded_long_reads_its_device_twice_and_fetches_skip_data_only_devices() {
    let mut bus = MainBus::new(protected(Board::Garou, 9 * crate::mvs::BANK));
    assert_eq!(bus.read32(0, 0x2ffff0), 0x2345_fff0);
    assert_eq!(bus.read32(0, 0x2fffcc), 0x468a_ffcc);
    assert_eq!(bus.fetch16(0, 0x2fffcc), 0x8d14);
    assert_eq!(bus.read8(0, 0x2fffcd), 0x29);
    bus.write32(0, 0x2fffbe, 0x0020);
    assert_eq!(bus.read32(0, 0x200000), 0x20_0000);

    let mut link = MainBus::new(protected(Board::Link, 2 * crate::mvs::BANK));
    assert_eq!(link.read16(0, 0x200000), 0x0800);
    assert_eq!(link.fetch16(0, 0x200000), 0x10);
    assert_eq!(link.fetch32(0, 0x200000), 0x10_0000);
    link.write16(0, 0x200000, 1);
    assert_eq!(link.read16(0, 0x200002), 0);
}

#[test]
fn coins_only_reach_the_gambling_port_of_a_board_without_the_usual_wires() {
    let mut bus = main_bus();
    bus.input.coins = 3;
    assert_eq!(bus.read8(0, 0x320001) & 3, 0);
    bus.program.no_coins = true;
    assert_eq!(bus.read8(0, 0x320001) & 0x3f, 0x3f);
    // The rest of that page is open. Later mirrors are the usual port.
    assert_eq!(bus.read16(0, 0x320002), 0xffff);
    assert_eq!(bus.stable_input(0x320003), None);
    assert_eq!(bus.read8(0, 0x320401) & 3, 0);
    bus.cabinet.panel = Panel::Gambling;
    assert_eq!(bus.read8(0, 0x280001) & 3, 0);
}

#[test]
fn a_jamma_board_has_no_card_connector() {
    let mut machine = program(&[0x60fe]);
    machine.bus.program.dedicated = true;
    machine.mount_card(Card::Wide);
    machine.bus.write8(0, 0x800001, 0x12);
    assert_eq!(machine.bus.read8(0, 0x800001), 0xff);
    assert_eq!(machine.storage_bytes(), 0x10000);
}

#[test]
fn a_jamma_board_reads_and_runs_its_repeated_bios_bank() {
    let mut machine = program(&[0x60fe]);
    machine.bus.program.dedicated = true;
    machine.bus.program.bios = vec![0; 0x80000];
    machine.bus.program.bios[0x60010..0x60014].copy_from_slice(&[0x34, 0x12, 0x78, 0x56]);
    let bus = &mut machine.bus;
    assert_eq!(bus.read8(0, 0xca0011), 0x34);
    assert_eq!(bus.read16(0, 0xca0010), 0x1234);
    assert_eq!(bus.read32(0, 0xca0010), 0x1234_5678);
    assert_eq!(bus.fetch16(0, 0xca0012), 0x5678);
    bus.program.dedicated = false;
    assert_eq!(bus.read16(0, 0xca0010), 0xffff);
}
