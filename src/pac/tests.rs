//! Synthetic device and CPU probes, no game data.
use super::*;
use crate::media::{Archive, Member};
use retroflux_state::{Reader, State, Writer};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

fn machine() -> Boot {
    let mut gfx = vec![0; 8192];
    gfx[16 + 8] = 0x84;
    gfx[4096 + 8] = 0x80;
    let mut colors = [0; 32];
    colors[1] = 7;
    colors[2] = 0x38;
    colors[3] = 0xc0;
    let mut lookup = [0; 256];
    lookup[1..=3].copy_from_slice(&[1, 2, 3]);
    lookup[6] = 3;
    let wave = (0..=255).map(|n| n & 15).collect();
    Boot::new(
        "probe",
        Wiring::STANDARD,
        vec![0x76; 16384],
        Video::new(&gfx, &colors, &lookup),
        Sound::new(wave),
    )
}

#[test]
fn generated_socket_layout_accepts_optional_timing_and_rejects_extras() {
    for (size, program_len, map) in [
        (2048, 0x4000, Map::Standard),
        (4096, 0x4000, Map::Standard),
        (4096, 0x6000, Map::Extended),
        (8192, 0x6000, Map::Daughter),
        (2048, 0x5800, Map::Daughter),
    ] {
        let mut lengths = vec![size; (program_len + 0x2000) / size];
        lengths.extend([32, 256, 256, 256]);
        let zip = |count| {
            let mut z = ZipWriter::new(Cursor::new(vec![]));
            for (i, &len) in lengths.iter().take(count).enumerate().rev() {
                z.start_file(format!("socket{i}"), SimpleFileOptions::default())
                    .unwrap();
                z.write_all(&vec![i as u8; len]).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let full = zip(lengths.len());
        assert!(Boot::load(&full).is_err());
        let mut parts = Archive::open(&full).unwrap().members().to_vec();
        parts.reverse();
        let (chips, proms) = parts.split_at(parts.len() - 4);
        let (program, graphics) = chips.split_at(program_len / size);
        let proms: [Member; 4] = proms.try_into().unwrap();
        for n in 0..=2 {
            let bytes = zip(lengths.len() - n);
            let mut archive = Archive::open(&bytes).unwrap();
            let mut set = rom::Set {
                id: "probe",
                wiring: Wiring {
                    map,
                    ..Wiring::STANDARD
                },
                program,
                graphics,
                proms,
                pld: None,
            };
            assert_eq!(set.matches(archive.members()), n != 2);
            let result = set.assemble(&mut archive);
            if n == 2 {
                assert!(result.is_err());
                continue;
            }
            let mut board = result.unwrap();
            assert_eq!(board.set(), "probe");
            assert_eq!(board.board.read(0, 0x3fff), (0x4000 / size - 1) as u8);
            if program_len > 0x4000 {
                let bus = &mut board.board;
                assert_eq!(bus.read(0, 0x8000), (0x4000 / size) as u8);
                let end = 0x4000 + program_len as u16;
                assert_eq!(bus.read(0, end - 1), (program_len / size - 1) as u8);
                assert_eq!(bus.read(0, end), 0);
                assert_eq!(bus.read(0, 0xbfff), 0);
            }
            set.proms[3].crc ^= 1;
            assert_eq!(set.matches(archive.members()), n != 0);
        }
    }
}

#[test]
fn mirrors_are_for_rom_and_ram_not_io() {
    let mut m = machine();
    let b = &mut m.board;
    assert_eq!(b.read(0, 0xbfff), 0x76);
    for (addr, index) in [(0x4000, TILE), (0x4400, COLOR), (0x4c00, 0x400)] {
        b.write(0, addr | 0xa003, 0x55);
        assert_eq!(b.read(0, addr + 3), 0x55);
        assert_eq!(b.ram[index + 3], 0x55);
    }
    assert_eq!(b.read(0, 0x4bff), 0xbf);
    assert_eq!(b.read(0, 0xc800), 0);
    assert_eq!(b.read(0, 0x50bf), 0xc9);
    assert_eq!(b.read(0, 0x50c0), 0);
    assert_eq!(b.read(0, 0xd000), 0);
    b.held = true;
    b.output(0, 0x102, 0x12);
    assert!(b.irq());
    b.output(0, 0xf00, 0x12);
    assert!(!b.irq());
    assert_eq!(b.vector, 0x12);
}

#[test]
fn four_way_switches_to_new_direction_and_preserves_non_stick_contacts() {
    let mut m = machine();
    let b = &mut m.board;
    let mut read = |players| {
        b.cabinet.sample(b.wiring.panel, Inputs { players });
        [!b.read(0, 0x503f), !b.read(0, 0x507f)]
    };
    assert_eq!(read([0x71, 0x32]), [0xe1, 0x68]);
    assert_eq!(read([0x79, 0x36]), [0xe4, 0x62]);
    assert_eq!(read([0x79, 0x36]), [0xe4, 0x62]);
    assert_eq!(read([3, 12]), [0, 0]);
    assert_eq!(read([0, 0]), [0, 0]);
    assert_eq!(read([5, 10]), [1, 8]);
}

#[test]
fn generated_im2_program_uses_latched_vector_for_a_held_irq() {
    let mut m = machine();
    let program = [
        0x31, 0xe0, 0x4f, // SP
        0x3e, 2, 0xed, 0x47, 0xed, 0x5e, // I=2, IM2
        0x3e, 0x36, 0xd3, 0, // OUT 0, vector low
        0x3e, 1, 0x32, 0, 0x50, // enable IRQ
        0xfb, 0x76, 0x18, 0xfc, // EI; HALT; loop
    ];
    m.board.program[..program.len()].copy_from_slice(&program);
    m.board.program[0x236..0x238].copy_from_slice(&[0, 3]);
    m.board.program[0x300..0x307].copy_from_slice(&[0x21, 0, 0x4c, 0x34, 0xed, 0x4d, 0x76]);
    for n in 1..=3 {
        m.advance(Inputs::default()).unwrap();
        assert_eq!(m.system_ram()[0x400], n);
        assert!(!m.board.held);
        assert_eq!(m.start, 50_687 * u64::from(n));
        assert!((m.start..m.start + 4).contains(&m.cpu.ticks));
    }
    m.board.watchdog = 59;
    m.advance(Inputs::default()).unwrap();
    assert_eq!(m.system_ram()[0x400], 4);
    assert_eq!(m.board.watchdog, 0);
    m.reset();
    assert_eq!(m.system_ram()[0x400], 0);
    m.advance(Inputs::default()).unwrap();
    assert_eq!(m.system_ram()[0x400], 1);
    assert_eq!(m.start, FRAME);
}

#[test]
fn tile_edges_sprite_order_clipping_and_cocktail_flip() {
    let mut m = machine();
    let ram = &mut m.board.ram;
    for offset in [30 * 32 + 2, 64, 2] {
        ram[TILE + offset] = 1;
    }
    ram[POS..POS + 4].copy_from_slice(&[31, 248, 31, 248]);
    ram[0x7f1] = 1;
    m.video.render(ram);
    assert_eq!(m.video.screen.len(), 288 * 224);
    for x in [0, 16, 272] {
        assert_eq!(&m.video.screen[x..x + 2], &[0x00ff00, 0xff0000]);
    }
    assert_eq!(m.video.screen[24], 0xff);
    ram[FLIP] = 1;
    ram[POS..POS + 2].copy_from_slice(&[254, 0]);
    m.video.render(ram);
    assert_eq!(m.screen()[15], 0xff);
    assert_eq!(m.screen()[16], 0x00ff00);
}

#[test]
fn wsg_sync_nibble_volume_phase_enable_and_reset_latches() {
    let mut m = machine();
    let s = &mut m.board.sound;
    s.begin(10);
    for i in 0..3 {
        s.write(10, 0x13 + i * 5, 4);
    }
    for i in 0..3 {
        s.write(10 + 128, 0x15 + i * 5, 0xf3);
    }
    s.write(10 + 256, 0x15, 0);
    s.finish();
    assert_eq!(
        &s.output[..5],
        &[[0; 2], [0; 2], [-6144; 2], [-5376; 2], [-3072; 2]]
    );
    s.begin(0);
    s.enabled = false;
    s.finish();
    assert_eq!(s.output, vec![[0; 2]; 800]);
    s.reset();
    s.enabled = true;
    s.begin(0);
    s.write(0, 0x1a, 3);
    s.finish();
    assert!(s.output.iter().all(|p| *p == [0; 2]));
}

fn snapshot(m: &Boot) -> Vec<u8> {
    let mut bytes = vec![0; 8192];
    m.save(&mut Writer::new(&mut bytes)).unwrap();
    bytes
}

#[test]
fn cabinet_defaults_are_xored_with_filtered_contacts() {
    let mut m = machine();
    let b = &mut m.board;
    for (name, idle, dip) in [
        ("crushbl", [0xef, 0x6f], 0x31),
        ("painter", [0xef, 0x6f], 0x39),
        ("pacuman", [0xff, 0xff], 0xc8),
    ] {
        b.wiring = sets::SETS.iter().find(|s| s.id == name).unwrap().wiring;
        b.cabinet.sample(b.wiring.panel, Inputs::default());
        assert_eq!([b.read(0, 0x5000), b.read(0, 0x5040)], idle);
        b.cabinet.sample(
            b.wiring.panel,
            Inputs {
                players: [0xb0, 0x80],
            },
        );
        assert_eq!(b.read(0, 0x503f), idle[0] ^ 32);
        assert_eq!(b.read(0, 0x507f), idle[1] ^ 32);
        assert_eq!(b.read(0, 0x50bf), dip);
    }
}

#[test]
fn replay_preserves_samples_and_timing_and_rejects_corruption_atomically() {
    let mut m = machine();
    let cold = snapshot(&m);
    let input = Inputs { players: [5, 0x30] };
    m.board.write(0, 0x5053, 1);
    m.board.write(0, 0x5055, 9);
    m.board.write(0, 0x4040, 1);
    m.advance(input).unwrap();
    let first = snapshot(&m);
    m.advance(input).unwrap();
    let second = snapshot(&m);
    let samples = m.audio().to_vec();
    assert!(samples.iter().any(|&p| p != [0; 2]));
    m.restore(Reader::new(&first), first.len(), true).unwrap();
    assert_eq!(m.screen()[16], 0xff00);
    m.advance(input).unwrap();
    assert_eq!(m.audio(), samples);
    assert_eq!(snapshot(&m), second);
    let header = 8 + Z80::SIZE;
    for offset in [
        1,
        header + 3,
        header + 5,
        header + 9 + FLIP,
        header + 9 + FLIP + 2,
        first.len() - 1,
    ] {
        let mut damaged = first.clone();
        damaged[offset] = 0xff;
        assert!(
            m.restore(Reader::new(&damaged), damaged.len(), true)
                .is_err()
        );
        assert_eq!(snapshot(&m), second);
    }
    assert!(m.restore(Reader::new(&first), 1, true).is_err());
    assert!(m.restore(Reader::new(&cold), cold.len(), true).is_err());
    m.restore(Reader::new(&cold), cold.len(), false).unwrap();
    assert_eq!(snapshot(&m), cold);
}
