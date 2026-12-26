use super::*;

fn machine(panel: Panel) -> Boot {
    let mut board = program(&[0x60fe]);
    board.set_panel(panel);
    board
}

fn controls() -> Inputs {
    Inputs {
        players: [0x11, 0x22],
        extra_players: [0x44, 0x88],
        buttons: 0x05,
        extra_buttons: 0x0a,
        coins: 1,
        extra_coins: 2,
        test: [false, true],
        dips: [0xab, 0xcd],
        ..Inputs::default()
    }
}

#[test]
fn watchdog_preserves_this_frames_encoder_sample_but_resets_the_accumulator() {
    let mut board = machine(Panel::Trackball);
    let input = Inputs {
        axes: [256, 0],
        ..Inputs::default()
    };
    board.advance(input).unwrap();
    board.bus.watchdog = 8 * FRAME + 1;
    let boundary = board.advance(input).unwrap();
    assert!(boundary.watchdog_reset);
    assert_eq!(board.bus.read8(boundary.cycles, 0x300000), !2);
    let next = board.advance(Inputs::default()).unwrap();
    assert_eq!(board.bus.read8(next.cycles, 0x300000), 0xff);
}

#[test]
fn gambling_connector_has_independent_backup_ram_and_word_input_handlers() {
    let mut board = machine(Panel::Gambling);
    board.mount_card(Card::Wide);
    assert_eq!(board.storage_bytes(), 0x32000);
    let bus = &mut board.bus;
    bus.input.coins = 0x31;
    assert_eq!(bus.read8(0, 0x280001), 0xce);
    assert_eq!(bus.read16(0, 0x280000), 0xce);
    assert_eq!(bus.read16(0, 0x2c0000), 3);
    assert_eq!(bus.read8(0, 0x2c0000), 0xff);
    assert_eq!(bus.read16(0, 0x202000), 0xffff);
    // Fetch remains backed by P-ROM over the data-only input handler.
    assert_eq!(bus.fetch16(0, 0x280000), 0);
    bus.write32(0, 0x200000, 0x1122_3344);
    bus.write16(0, 0x800000, 0xabcd);
    assert_eq!(bus.backup[0x10000..0x10004], [0x22, 0x11, 0x44, 0x33]);
    assert_eq!(bus.backup[0x12000..0x12002], [0xab, 0xcd]);
    board.reset();
    assert_eq!(board.bus.read32(0, 0x200000), 0x1122_3344);
    assert_eq!(board.bus.read16(0, 0xd00000), 0);
}

#[test]
fn extra_sram_long_spills_into_card_allocation_even_without_a_mounted_card() {
    for card in [Card::Absent, Card::Wide] {
        let mut board = machine(Panel::Gambling);
        board.mount_card(card);
        board.bus.write32(0, 0x201ffe, 0x1234_5678);
        assert_eq!(board.bus.read32(0, 0x201ffe), 0x1234_5678);
        assert_eq!(board.bus.read16(0, 0x202000), 0xffff);
        if card == Card::Wide {
            assert_eq!(board.bus.read16(0, 0x800000), 0x7856);
        } else {
            assert_eq!(board.bus.read16(0, 0x800000), 0xffff);
            assert_eq!(board.storage_bytes(), 0x12000);
            let bytes = snapshot(&board);
            board.bus.write32(0, 0x201ffe, 0xabcd_0000);
            board
                .restore(Reader::new(&bytes), bytes.len(), false)
                .unwrap();
            // Backup bytes remain host-owned; unmounted scratch is volatile.
            assert_eq!(board.bus.read32(0, 0x201ffe), 0xabcd_5678);
        }
    }
}

#[test]
fn led_latch_is_inverted_scanned_and_not_cleared_by_reset_or_display_strobe() {
    let mut board = machine(Panel::Standard);
    let cold = snapshot(&board);
    board.bus.write8(0, 0x380041, 0x35);
    let latched = snapshot(&board);
    let changes: Vec<_> = cold.iter().zip(&latched).filter(|(a, b)| a != b).collect();
    assert_eq!(changes, [(&0, &0xca)]);
    board.bus.write8(0, 0x380041, 0xff);
    assert!(snapshot(&board) == cold);
    board
        .restore(Reader::new(&latched), latched.len(), false)
        .unwrap();
    board.bus.write8(0, 0x380031, 0);
    assert!(snapshot(&board) == latched);
    board.reset();
    let reset = snapshot(&board);
    board.bus.write8(0, 0x380041, 0x35);
    assert!(snapshot(&board) == reset);
}

#[test]
fn lockout_strobes_switch_the_entire_second_cabinet() {
    let mut board = machine(Panel::FourPlayer);
    board.mount_card(Card::Wide);
    let at = board.advance(controls()).unwrap().cycles;
    let bus = &mut board.bus;
    for (strobe, expected) in [
        (0xe1, [0x44, 0x88, 0x0a, 0xcd, 0x80, 0x02]),
        (0x61, [0x11, 0x22, 0x75, 0xab, 0x40, 0x21]),
    ] {
        bus.write8(at, 0x380000 | strobe, 0);
        let mut got =
            [0x300000, 0x340000, 0x380000, 0x300001, 0x300081, 0x320001].map(|a| !bus.read8(at, a));
        got[5] &= 0x3f;
        assert_eq!(got, expected);
    }
}

#[test]
fn splitters_route_pair_select_and_echo_to_different_lines() {
    for (panel, select, expected) in [
        (Panel::NeoTap, 6, [0x44, 0x22, 6]),
        (Panel::NeoTap, 2 << 3 | 4, [0x11, 0x88, 11]),
        (Panel::Ftc1b, 4, [0x11, 0x32, 5]),
        (Panel::Ftc1b, 5, [0x64, 0xa8, 0]),
    ] {
        let mut board = machine(panel);
        board.advance(controls()).unwrap();
        board.bus.write16(FRAME, 0x380000, select);
        assert_eq!(
            [0x300000, 0x340000, 0x380000].map(|a| !board.bus.read8(FRAME, a)),
            expected
        );
    }
}

#[test]
fn mahjong_uses_one_hot_rows_and_keeps_the_second_stick() {
    let mut board = machine(Panel::Mahjong);
    let mut input = controls();
    input.rows = [0x81, 0x42, 0x38];
    board.advance(input).unwrap();
    for (select, row) in [(0, 0x11), (1, 1), (2, 0x42), (3, 0x11), (4, 0x38)] {
        board.bus.write8(FRAME, 0x380001, select);
        assert_eq!(!board.bus.read8(FRAME, 0x300000), row);
        assert_eq!(!board.bus.read8(FRAME, 0x340000), 0x22);
    }
}

#[test]
fn encoder_fraction_and_selector_survive_restore_but_not_reset() {
    let mut input = controls();
    input.axes = [128, -128];
    for (panel, expected) in [(Panel::Paddle, 0xff), (Panel::Trackball, 1)] {
        let mut board = machine(panel);
        board.advance(input).unwrap();
        board.bus.write8(FRAME, 0x380001, 2);
        let bytes = snapshot(&board);
        let mut fresh = machine(panel);
        fresh
            .restore(Reader::new(&bytes), bytes.len(), true)
            .unwrap();
        fresh.advance(input).unwrap();
        let selected = if panel == Panel::Paddle { 0x11 } else { 0x29 };
        assert_eq!(!fresh.bus.read8(2 * FRAME, 0x300000), selected);
        fresh.bus.write8(2 * FRAME, 0x380001, 0);
        assert_eq!(!fresh.bus.read8(2 * FRAME, 0x300000), expected);
        fresh.reset();
        assert_eq!(!fresh.bus.read8(2 * FRAME, 0x300000), 0);
    }
}

#[test]
fn restore_rejects_latches_the_connected_panel_does_not_have() {
    // Panel, selector, second bank, then two encoder positions.
    let decode = |panel, second, position| {
        let mut cabinet = Cabinet::default();
        cabinet.panel = panel;
        let bytes = [panel as u8, 7, second, position, 0, 0, 0];
        cabinet.decode(&mut Reader::new(&bytes)).is_ok()
    };
    assert!(decode(Panel::Standard, 0, 0));
    assert!(decode(Panel::FourPlayer, 1, 0));
    assert!(decode(Panel::Paddle, 0, 9));
    assert!(decode(Panel::Trackball, 0, 9));
    assert!(!decode(Panel::NeoTap, 1, 0));
    assert!(!decode(Panel::Standard, 0, 9));
    let bytes = [Panel::Paddle as u8, 0, 0, 0, 0, 0, 0];
    assert!(Cabinet::default().decode(&mut Reader::new(&bytes)).is_err());
}
