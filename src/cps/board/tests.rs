use super::*;
use crate::cps::catalog::SETS;

pub(crate) fn machine(index: usize) -> Boot {
    with_audio(index, Default::default())
}

fn with_audio(index: usize, audio: crate::cps::sound::Roms) -> Boot {
    let set = &SETS[index];
    let mut words = vec![0; 0x100];
    words[..4].copy_from_slice(&[0x00ff, 0x1000, 0, 0x80]);
    words[0x34..0x36].copy_from_slice(&[0, 0x100]); // level 2
    words[0x40..0x43].copy_from_slice(&[0x46fc, 0x2000, 0x60fe]); // unmask, spin
    words[0x80..0x89].copy_from_slice(&[
        0x5279, 0x00ff, 0, // addq.w #1, work
        0x33f9, 0x0080, 0, 0x00ff, 2,      // move.w players, work+2
        0x4e73, // rte
    ]);
    Boot::new(ProgramBus {
        set: set.id,
        wiring: set.wiring,
        pixels: Vec::new(),
        stars: Vec::new(),
        audio,
        words,
    })
}

#[test]
fn frame_end_runs_the_sound_program_and_drains_the_sample_block() {
    let mut samples = vec![0; 0x40000];
    samples[8..14].copy_from_slice(&[0, 4, 0, 0, 4, 1]);
    samples[0x400] = 0x7f;
    let program = vec![
        0x3a, 8, 0xf0, 0x32, 2, 0xf0, // copy the command to the OKI
        0x3e, 0x10, 0x32, 2, 0xf0, // voice 0 at full volume
        0x76,
    ];
    let mut board = with_audio(0, crate::cps::sound::Roms { program, samples });
    board.bus.write8(0, 0x800181, 0x81);
    let boundary = board.advance(Inputs::default()).unwrap();
    assert!((67084..=67087).contains(&boundary.sound_cycles));
    assert_eq!((boundary.sound_pc, boundary.sample_status), (11, 0));
    assert_eq!(board.adpcm().len(), 805);
    assert!(
        board
            .audio()
            .iter()
            .zip(board.adpcm())
            .all(|(pair, &x)| *pair == [x, x])
    );
    assert_eq!(&board.adpcm()[7..10], &[14, 36, 58]);
    assert!(board.adpcm()[26..].iter().all(|&v| v == 0));
    board.advance(Inputs::default()).unwrap();
    assert!(board.adpcm().iter().all(|&v| v == 0));
}

#[test]
fn held_vblank_survives_the_reset_mask_and_clears_on_acknowledge() {
    let mut board = machine(0);
    for i in 1..=4 {
        let boundary = board
            .advance(Inputs {
                players: [i, 0x10],
                ..Inputs::default()
            })
            .unwrap();
        assert_eq!(boundary.pc, 0x84);
        assert_eq!(&board.system_ram()[..4], &[i, 0, !i, 0xef]);
        // BRA to itself yields the remaining slice, then charges ten cycles.
        assert_eq!(boundary.cycles, u64::from(i) * 167_700 + 10);
    }
}

#[test]
fn change_b_chip_without_moving_the_six_button_harness() {
    use crate::cps::catalog::Chip;
    let mut bus = machine(1).bus;
    bus.input.kicks = [2, 4];
    for (chip, port, id) in [
        (Chip::B01, 0x100, 0),
        (Chip::B02, 0x160, 2),
        (Chip::B03, 0x100, 0),
        (Chip::B04, 0x160, 4),
        (Chip::B05, 0x160, 5),
        (Chip::B11, 0x172, 0x401),
        (Chip::B12, 0x160, 0x402),
        (Chip::B13, 0x16e, 0x403),
        (Chip::B14, 0x15e, 0x404),
        (Chip::B15, 0x14e, 0x405),
        (Chip::B17, 0x148, 0x407),
        (Chip::B18, 0x1d0, 0x408),
    ] {
        bus.program.wiring = SETS[1].wiring.with_chip(chip);
        assert_eq!(bus.read16(0, 0x800000 + port), id);
        assert_eq!(bus.read16(0, 0x807e00 + port), id);
        assert_eq!(bus.read8(0, 0x800177), 0xbd);
        if port != 0x172 {
            assert_eq!(bus.read16(0, 0x800172), 0xffff);
        }
    }
}

#[test]
fn alternate_kick_port_moves_both_players_without_driving_the_old_port() {
    let mut board = machine(1);
    board.bus.program.wiring = SETS[1].wiring.with_kick_port(0x1fd);
    assert!(board.kick_harness());
    board.bus.input.kicks = [5, 3];
    assert_eq!(board.bus.read16(0, 0x8001fc), 0xffca);
    assert_eq!(board.bus.read8(0, 0x807ffd), 0xca);
    assert_eq!(board.bus.read8(0, 0x800177), 0xff);
}

#[test]
fn mirrored_ports_select_the_matching_board_and_harness() {
    for (i, id_addr, id, switches, kicks) in
        [(0, 0x160, 4, 0xf4, 0xff), (1, 0x172, 0x401, 0xfc, 0xbd)]
    {
        let mut bus = machine(i).bus;
        bus.input = Inputs {
            players: [0x12, 0x21],
            kicks: [2, 4],
            buttons: 0x21,
        };
        assert_eq!(bus.read16(0, 0x807e00 + id_addr), id);
        assert_eq!(bus.read16(0, 0x800000), 0xdeed);
        assert_eq!(bus.read16(0, 0x800018), 0xdeff);
        assert_eq!(bus.read16(0, 0x80001a), 0xffff);
        assert_eq!(bus.read8(0, 0x80001c), switches);
        assert_eq!(bus.read16(0, 0x80001e), 0x9fff);
        assert_eq!(bus.read8(0, 0x800177), kicks);
        assert_eq!(bus.read16(0, 0x808000), 0);
    }
}

#[test]
fn separate_rom_ram_graphics_and_output_lanes() {
    let mut bus = machine(0).bus;
    bus.write16(0, 0, 0xbeef);
    assert_eq!(bus.read16(0, 0), 0xff);
    bus.write16(0, 0x92fffe, 0xabcd);
    bus.write8(0, 0x92ffff, 0x12);
    bus.write16(0, 0xfffffffe, 0x4567);
    assert_eq!(bus.read16(0, 0x92fffe), 0xab12);
    assert_eq!(bus.read16(0, 0x930000), 0);
    assert_eq!(&bus.ram[0xfffe..], &[0x67, 0x45]);
    bus.write16(123, 0x800380, 0x1234);
    bus.write16(456, 0x800188, 0x5633);
    assert_eq!(bus.sound.command(), Some((123, 0x34)));
    assert_eq!(bus.sound.fade(), 0x33);
    assert_eq!(&bus.video.registers[0x80..0x82], &[0, 0x12]);
}

#[test]
fn portrait_monitor_and_cabinet_connections_follow_the_parent() {
    for (index, id_port, id, dip_c, player) in [
        (2, 0x100, 0, 0xff, 0xcf),
        (3, 0x100, 0, 0xff, 0x8f),
        (4, 0x160, 5, 0x9f, 0xcf),
    ] {
        let mut board = machine(index);
        assert_eq!(board.is_vertical(), index == 4);
        assert_eq!(board.screen().len(), 384 * 224);
        let bus = &mut board.bus;
        bus.input.players = [0x70, 0];
        assert_eq!(bus.read8(0, 0x800001), player);
        assert_eq!(bus.read16(0, 0x800000 + id_port), id);
        assert_eq!(bus.read8(0, 0x80001c), 0xff);
        assert_eq!(bus.read8(0, 0x80001e), dip_c);
    }
}

#[test]
fn four_way_diagonals_use_independent_last_single_axes() {
    let mut board = machine(2);
    for (players, expected) in [
        ([1, 8], [1, 8]),
        ([0x19, 0x29], [0x18, 0x21]),
        ([9, 9], [8, 1]),
        ([0, 0], [0, 0]),
        ([9, 9], [9, 9]),
    ] {
        board
            .advance(Inputs {
                players,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(&board.system_ram()[2..4], &expected.map(|v: u8| !v));
    }
}

#[test]
fn direct_cabinet_opposites_round_trip_but_diagonal_history_is_invalid() {
    use retroflux_state::{Reader, Writer};
    let mut board = machine(2);
    board
        .advance(Inputs {
            players: [3, 12],
            ..Default::default()
        })
        .unwrap();
    let mut state = vec![0; 320 * 1024];
    let mut writer = Writer::new(&mut state);
    board.save(&mut writer).unwrap();
    let axis = writer.position() - 2;
    let mut restored = machine(2);
    restored
        .restore(Reader::new(&state), state.len(), true)
        .unwrap();
    for invalid in [5, 15, 16] {
        state[axis] = invalid;
        assert!(
            restored
                .restore(Reader::new(&state), state.len(), true)
                .is_err()
        );
    }
    let diagonal = Inputs {
        players: [9, 9],
        ..Default::default()
    };
    board.advance(diagonal).unwrap();
    restored.advance(diagonal).unwrap();
    assert_eq!(board.system_ram(), restored.system_ram());
}

#[test]
fn restored_four_way_gate_resumes_a_held_diagonal() {
    use retroflux_state::{Reader, Writer};
    let mut board = machine(2);
    board
        .advance(Inputs {
            players: [2, 4],
            ..Default::default()
        })
        .unwrap();
    let mut state = vec![0; 320 * 1024];
    board.save(&mut Writer::new(&mut state)).unwrap();
    board.reset().unwrap();
    board
        .restore(Reader::new(&state), state.len(), true)
        .unwrap();
    board
        .advance(Inputs {
            players: [6, 6],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(&board.system_ram()[2..4], &[!4, !2]);
}
