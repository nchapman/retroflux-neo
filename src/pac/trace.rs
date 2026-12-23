use super::*;

#[test]
fn irq_vector_selects_a_restart_or_an_indirect_handler() {
    for (mode, handler) in [(0, 0x10), (1, 0x38), (2, 0x1234)] {
        let mut rom = vec![0; 0x4000];
        // LD SP,4ff0; LD A,d7; OUT (0),A; IM n; EI; HALT.
        rom[..11].copy_from_slice(&[
            0x31,
            0xf0,
            0x4f,
            0x3e,
            0xd7,
            0xd3,
            0,
            0xed,
            [0x46, 0x56, 0x5e][mode],
            0xfb,
            0x76,
        ]);
        rom[0xd7..0xd9].copy_from_slice(&0x1234_u16.to_le_bytes());
        rom[handler] = 0x3c; // INC A
        rom[handler + 1] = 0x76;
        let mut b = Boot::new(
            "irq",
            Wiring::STANDARD,
            rom,
            Video::new(&[0; 8192], &[0; 32], &[0; 256]),
            Sound::new(vec![0; 256]),
        );
        b.board.irq_enabled = true;
        b.advance(Inputs::default()).unwrap();
        assert_eq!(b.cpu.pc(), (handler + 1) as u16, "IM {mode}");
        assert!(!b.board.held);
    }
}

// Synthetic board exercise used with BurnExtLoadRom in a separate FBNeo
// 88e7f4a5 object-linked harness. No cartridge or external file required.
fn store(code: &mut Vec<u8>, address: u16) {
    code.push(0x32);
    code.extend(address.to_le_bytes());
}

fn set(code: &mut Vec<u8>, address: u16, byte: u8) {
    code.extend([0x3e, byte]);
    store(code, address);
}

pub(crate) fn board() -> Boot {
    // The ISR advances sprite position, flip, tile and sound registers,
    // then copies the two input banks, DIPs and mirrored RAM to RAM/VRAM.
    let mut rom = vec![0xf3, 0xc3, 0, 1];
    rom.resize(0x38, 0);
    rom.extend([0x3a, 0, 0x4c, 0x3c]);
    for addr in [0x4c00, 0x50c0, 0x5061, 0x4ff0, 0x4050, 0x5052] {
        store(&mut rom, addr);
    }
    rom.extend([0xe6, 8, 15, 15, 15]);
    store(&mut rom, 0x5003);
    for (i, addr) in [0x5000u16, 0x507f, 0x5080, 0x50c0, 0x4800, 0xec00]
        .into_iter()
        .enumerate()
    {
        rom.push(0x3a);
        rom.extend(addr.to_le_bytes());
        store(&mut rom, 0x4c01 + i as u16);
        store(&mut rom, 0xe060 + i as u16);
    }
    rom.extend([
        0x3a, 1, 0x4c, 0x32, 0x55, 0x50, 0x3a, 2, 0x4c, 0x32, 0x60, 0x44, 0xfb, 0xed, 0x4d,
    ]);
    // IM 1; enable the WSG, copy two pages with LDIR, arm vblank and halt.
    rom.resize(0x100, 0);
    rom.extend([0x31, 0xe0, 0x4f, 0xed, 0x56]);
    set(&mut rom, 0x5001, 1);
    for (i, v) in [
        (5, 2),
        (10, 3),
        (15, 7),
        (16, 9),
        (17, 4),
        (18, 1),
        (19, 2),
        (21, 12),
        (22, 3),
        (23, 8),
        (24, 1),
        (26, 6),
        (27, 9),
        (28, 7),
        (29, 2),
        (31, 4),
    ] {
        set(&mut rom, 0x5040 + i, v);
    }
    for (src, dst) in [(0x30, 0x40), (0x34, 0xe4)] {
        rom.extend([0x21, 0, src, 0x11, 0, dst, 1, 0, 4, 0xed, 0xb0]);
    }
    for i in 0..8 {
        set(&mut rom, 0x4ff0 + 2 * i, i as u8 * 33);
        set(&mut rom, 0x4ff1 + 2 * i, i as u8 * 3 + 1);
        set(
            &mut rom,
            0x5060 + 2 * i,
            [86, 22, 66, 115, 146, 186, 250, 223][i as usize],
        );
        set(
            &mut rom,
            0x5061 + 2 * i,
            [120, 150, 90, 132, 138, 220, 248, 46][i as usize],
        );
    }
    set(&mut rom, 0x5000, 1);
    rom.extend([0xfb, 0x76, 0x18, 0xfd]);
    rom.resize(0x800, 0);
    rom.extend((0x800..0x4000).map(|i| ((i * 37) ^ (i >> 3) ^ (i >> 7)) as u8));
    let gfx: Vec<_> = (0..8192)
        .map(|i| ((i * 73) ^ (i >> 4) ^ (i >> 9)) as u8)
        .collect();
    let color: Vec<_> = (0..32).map(|i| (i * 53) as u8).collect();
    let lut: Vec<_> = (0..256)
        .map(|i| (((i * 5) ^ (i >> 3)) & 15) as u8)
        .collect();
    let wave = (0..256)
        .map(|i| ((((i & 31) * (1 + i / 32)) ^ (i >> 2)) & 15) as u8)
        .collect();
    Boot::new(
        "probe",
        Wiring::STANDARD,
        rom,
        Video::new(&gfx, &color, &lut),
        Sound::new(wave),
    )
}

// Start in the second program window, checking execution, distinct data
// sockets and the zero-fill above 9fff. Toggle the WSG gate in the ISR.
fn upper_window(id: &str) -> Boot {
    let mut b = board();
    let set = sets::SETS.iter().find(|s| s.id == id).unwrap();
    b.board.wiring = set.wiring;
    b.set = set.id;
    let rom = &mut b.board.program;
    rom[3] = 0x80;
    assert_eq!(&rom[0x98..0x9b], &[0xfb, 0xed, 0x4d]);
    rom[0x98..0xa8].copy_from_slice(&[
        0x3a, 0, 0x4c, 0xe6, 8, 0xee, 8, 15, 15, 15, 0x32, 1, 0x50, 0xfb, 0xed, 0x4d,
    ]);
    for (i, src) in [
        0u16, 0x8000, 0x1000, 0x9000, 0x1fff, 0x9fff, 0x2000, 0xa000, 0x3fff, 0xbfff,
    ]
    .into_iter()
    .enumerate()
    {
        rom.push(0x3a);
        rom.extend(src.to_le_bytes());
        store(rom, 0x4c10 + i as u16);
    }
    rom.extend([0xc3, 0, 1]);
    rom.resize(0x8000, 0);
    rom[0x5000] = 0xa5;
    rom[0x5fff] = 0x5a;
    b
}

fn compare(mut b: Boot, expected: [&str; 3]) {
    let mut ram = blake3::Hasher::new();
    let mut pcm = blake3::Hasher::new();
    let mut video = blake3::Hasher::new();
    // DrvInputInfo masks including diagonals, held directions and service.
    let contacts = [
        0u16, 1, 1, 0, 2, 0, 4, 4, 12, 12, 8, 24, 16, 48, 32, 36, 0, 64, 128, 256, 1280, 1024,
        3072, 2048, 512, 768, 0, 8192, 0, 65, 130, 0,
    ];
    for reset in [false, true] {
        if reset {
            b.reset();
            b.advance(Inputs::default()).unwrap();
        }
        for (step, v) in contacts.into_iter().chain([0; 16]).enumerate() {
            let mut input = Inputs::default();
            for (port, p) in input.players.iter_mut().enumerate() {
                for (i, j) in [2, 5, 3, 4, 0, 1].into_iter().enumerate() {
                    *p |= (((v >> (6 * port + j)) & 1) as u8) << i;
                }
            }
            input.players[0] |= ((v >> 13) as u8) << 6;
            if matches!(b.board.wiring.panel, Panel::Fire) {
                match step {
                    32 => input.players[0] = 128,
                    34 => input.players[1] = 128,
                    36 => input.players = [128, 128],
                    38 => input.players[1] = 64,
                    _ => (),
                }
            }
            b.advance(input).unwrap();
            ram.update(b.system_ram());
            pcm.update(
                &b.audio()
                    .iter()
                    .flatten()
                    .flat_map(|s| s.to_le_bytes())
                    .collect::<Vec<_>>(),
            );
            video.update(
                &b.screen()
                    .iter()
                    .flat_map(|s| s.to_le_bytes())
                    .collect::<Vec<_>>(),
            );
            // Carry simultaneous fire lines and the live WSG across a fresh
            // machine. The reference continues uninterrupted.
            if step == 36 && !matches!(b.board.wiring.map, Map::Standard) {
                use retroflux_state::{Reader, Writer};
                let mut bytes = vec![0; 8192];
                b.save(&mut Writer::new(&mut bytes)).unwrap();
                let mut restored = upper_window(b.set());
                restored
                    .restore(Reader::new(&bytes), bytes.len(), true)
                    .unwrap();
                b = restored;
            }
        }
    }
    for (channel, hash) in [ram, pcm, video].into_iter().enumerate() {
        assert_eq!(
            hash.finalize().to_hex().as_str(),
            expected[channel],
            "{} channel {channel}",
            b.set()
        );
    }
}

#[test]
fn cold_and_reset_traces_match_the_reference_driver() {
    compare(
        board(),
        [
            "826a88dca4b362390c1056636d6dec09e2c81380330b7bf71c6855d1feed96e1",
            "da2cff96a243c811122c9fa1f7bc5fa165bbaa3403d4a839af476ec8fe0c6e82",
            "9caa342a6a4448b4d8c0a6dd563461fc5809a94cf010d74cc3be1c33f39105b5",
        ],
    );
}

#[test]
fn fixed_daughterboard_executes_upper_rom_and_ignores_sound_gate() {
    compare(
        upper_window("mspacmab"),
        [
            "3f76f6575e198377c6cef1dc892466bd8388f760a09fb4fda77b4c4d057eb581",
            "68be780f5979a632e40422edfb4b31fb757d5b98fb1a70f36b4701fd86d4d0d2",
            "9caa342a6a4448b4d8c0a6dd563461fc5809a94cf010d74cc3be1c33f39105b5",
        ],
    );
}

#[test]
fn extended_board_routes_both_fire_buttons_and_gates_audio() {
    compare(
        upper_window("lizwiz"),
        [
            "44531e2da68b94508ec1ee77565b1aeed5e339b3d226f93d2e89e6bced556682",
            "c22af1d4df08dc86691ff10b6e5a3cdc22a169eac302af7cffea699d11f88149",
            "0192b6b5d7c81b665a509bb1d50a408f327bbf00f7beeb56c08eed7ee32b66b0",
        ],
    );
}
