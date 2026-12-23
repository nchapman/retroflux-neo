use super::*;
use crate::cps::catalog::SETS;

fn machine(index: usize) -> Boot {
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
        words,
    })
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
    assert_eq!(bus.command, Some((123, 0x34)));
    assert_eq!(bus.fade, 0x33);
    assert_eq!(&bus.video.registers[0x80..0x82], &[0, 0x12]);
}
