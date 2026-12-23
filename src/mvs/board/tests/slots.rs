use super::*;

fn rack(last: usize) -> Boot {
    let mut slots: Vec<_> = (0..last).map(|_| None).collect();
    slots[0] = Some(ProgramBus::self_test());
    let mut other = banked();
    other.set = "second";
    other.sound = vec![0x76];
    slots[last - 1] = Some(other);
    Boot::verification_slots(slots).unwrap()
}

#[test]
fn text_strobes_switch_only_the_fixed_sound_window_on_sm1_boards() {
    fn reply(value: u8) -> Vec<u8> {
        vec![0x3e, value, 0xd3, 0x0c, 0xc3, 0, 0] // LD A,n; OUT (reply),A; JP 0
    }
    let mut program = ProgramBus::self_test();
    program.sound = reply(0x11);
    program.sm1 = reply(0x22);
    program.bios_index = 2;
    let mut board = Boot::verification(program);
    board.bus.write8(0, 0x3a000b, 0);
    board.advance(Inputs::default()).unwrap();
    assert_eq!(board.bus.read8(board.cpu.ticks, 0x320000), 0x22);
    let mut bytes = vec![0; 240 * 1024];
    board.save(&mut Writer::new(&mut bytes)).unwrap();
    let mut other = Boot::verification(ProgramBus::self_test());
    assert!(
        other
            .restore(Reader::new(&bytes), bytes.len(), true)
            .is_err()
    );
    board.bus.write8(board.cpu.ticks, 0x3a001b, 0);
    board.advance(Inputs::default()).unwrap();
    assert_eq!(board.bus.read8(board.cpu.ticks, 0x320000), 0x11);
    board
        .restore(Reader::new(&bytes), bytes.len(), true)
        .unwrap();
    board.advance(Inputs::default()).unwrap();
    assert_eq!(board.bus.read8(board.cpu.ticks, 0x320000), 0x22);
}

#[test]
fn slot_sense_follows_the_highest_populated_connector() {
    for (last, switch, coin) in [(2, 0, 0), (3, 64, 0), (4, 64, 0), (5, 64, 32), (6, 64, 32)] {
        let mut board = rack(last);
        assert_eq!(board.bus.read8(0, 0x300081) & 64, switch);
        assert_eq!(board.bus.read8(0, 0x320001) & 32, coin);
        assert_eq!(board.screen().0, 320);
    }
}

#[test]
fn populated_slots_switch_cartridge_but_not_vector_latch_or_ram() {
    let mut board = rack(2);
    let bus = &mut board.bus;
    bus.write16(0, 0x100000, 0x1234);
    bus.write8(0, 0x3a0013, 0);
    bus.write8(0, 0x380021, 1);
    assert_eq!(bus.read16(0, 0), 0x7777);
    bus.write8(0, 0x2ffff0, 1);
    assert_eq!(bus.read16(0, 0x200000), 0xaaaa);
    bus.write8(0, 0x380021, 255);
    assert_eq!(bus.read16(0, 0), 0);
    bus.write8(0, 0x380021, 1);
    assert_eq!(bus.read16(0, 0x200000), 0x6666);
    assert_eq!(bus.read16(0, 0x100000), 0x1234);
    board.reset();
    assert_eq!(board.bus.read16(0, 0x400), 0x7777);
    assert_eq!(board.bus.read16(0, 0), 0x0010);
}

#[test]
fn empty_slot_exposes_only_the_board_vectors_and_bios() {
    let mut board = rack(3);
    let bus = &mut board.bus;
    bus.write8(0, 0x3a0013, 0);
    bus.write8(0, 0x380021, 3);
    assert_eq!(bus.read16(0, 0), 0x0010);
    assert_eq!(bus.read16(0, 0x80), 0);
    assert_eq!(bus.read16(0, 0x400), 0xffff);
    assert_eq!(bus.read32(0, 0x200000), u32::MAX);
    assert_eq!(bus.read16(0, 0xc00000), 0x0010);
    bus.write8(0, 0x380021, 2);
    assert_eq!(bus.read16(0, 0), 0x0010);
    assert_eq!(bus.read16(0, 0x80), 0x7777);
}

#[test]
fn restore_rejects_reordered_cartridges_and_unoccupied_resident_without_switching() {
    let mut board = rack(3);
    board.advance(Inputs::default()).unwrap();
    let mut bytes = vec![0; 240 * 1024];
    board.save(&mut Writer::new(&mut bytes)).unwrap();
    let last_id = bytes.windows(7).rposition(|s| s == b"second\0").unwrap();
    let mut invalid = bytes.clone();
    invalid[last_id] = b'X';
    assert!(
        board
            .restore(Reader::new(&invalid), invalid.len(), true)
            .is_err()
    );
    for pair in [[0, 2], [1, 1], [4, 0], [0, 255]] {
        invalid.copy_from_slice(&bytes);
        invalid[last_id + 7..last_id + 9].copy_from_slice(&pair);
        assert!(
            board
                .restore(Reader::new(&invalid), invalid.len(), true)
                .is_err()
        );
        let mut after = vec![0; bytes.len()];
        board.save(&mut Writer::new(&mut after)).unwrap();
        assert!(after == bytes);
    }
}

#[test]
fn checkpoint_restores_selected_and_last_populated_slot_independently() {
    for select in [2, 3] {
        let mut board = rack(3);
        board.advance(Inputs::default()).unwrap();
        let at = board.cpu.ticks;
        board.bus.write8(at, 0x380021, 2);
        board.bus.write8(at, 0x380021, select);
        if select == 2 {
            board.bus.write8(at, 0x2ffff0, 1);
        }
        let mut bytes = vec![0; 240 * 1024];
        board.save(&mut Writer::new(&mut bytes)).unwrap();
        let mut fresh = rack(3);
        fresh
            .restore(Reader::new(&bytes), bytes.len(), true)
            .unwrap();
        assert_eq!(
            fresh.bus.read16(at, 0x200000),
            if select == 2 { 0xaaaa } else { 0xffff }
        );
        assert_eq!(fresh.bus.program.set, "second");
        let expected = board.advance(Inputs::default()).unwrap();
        let actual = fresh.advance(Inputs::default()).unwrap();
        assert_eq!(actual.sound_pc, expected.sound_pc);
        assert_eq!(board.audio(), fresh.audio());
        assert_eq!(board.screen(), fresh.screen());
        assert!(
            rack(2)
                .restore(Reader::new(&bytes), bytes.len(), true)
                .is_err()
        );
    }
}
