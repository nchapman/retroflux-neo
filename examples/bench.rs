//! Synthetic SDK and MVS throughput, not a hardware correctness test.
use std::time::Instant;

use native_retroflux_ng::Fixture as Core;
use native_retroflux_ng::mvs::{Boot, ProgramBus};
use retroflux_sdk::{Content, CoreError};
use retroflux_test_host::bench::{self, Inputs};

#[path = "../tests/support/media.rs"]
mod media;
use media::{chip, fixture};

fn main() -> Result<(), CoreError> {
    if std::env::args_os().len() != 1 {
        return Err("no-content fixture; use the MVS profiler for cartridges".into());
    }
    let inputs = Inputs::Synthetic {
        warmup: 30,
        frames: 600,
    };
    bench::run::<Core>("bar", Content::None, inputs)?.print()?;
    cpu_probe()?.print()
}

// Original programs. Socket identities: FBNeo 88e7f4a5 d_neogeo.cpp (joyjoy
// and Asia/Europe v6); command, reply and watchdog: neo_run.cpp. See
// docs/reference.md for terms and the GX-derived CPU implementations.
fn board() -> Result<Boot, String> {
    // As in catalog::tests::firmware: SSP $10ff00, PC $c00080, low byte first.
    let mut bios = vec![0x10, 0, 0, 0xff, 0xc0, 0, 0x80, 0];
    bios.resize(0x80, 0);
    let words: &[u16] = &[
        0x7000, // MOVEQ #0,D0
        0x5280, // loop: ADDQ.L #1,D0
        0x13c0, 0x0032, 0,      // MOVE.B D0,command
        0x721f, // MOVEQ #31,D1
        0x51c9, 0xfffe, // DBRA D1,* (allow two full Z80 polling loops)
        0x2400, // MOVE.L D0,D2
        0xe18a, // LSL.L #8,D2
        0x1439, 0x0032, 0, // MOVE.B reply,D2
        0x23c2, 0x0010, 0, // MOVE.L D2,work RAM (publish a complete exchange)
        0x13c0, 0x0030, 1,      // MOVE.B D0,watchdog
        0x60da, // BRA loop
    ];
    bios.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    let firmware = fixture(&[
        &chip(0x20000, 0x91b64be3, bios),
        &chip(0x20000, 0x94416d67, vec![]),
        &chip(0x20000, 0xc2ea0cfd, vec![]),
    ]);
    // Poll instead of halting between commands. Same port/XOR sequence as
    // mvs::sound's NMI test: IN A,($00); XOR $55; OUT ($0c),A; JR start.
    let sound = vec![0xdb, 0, 0xee, 0x55, 0xd3, 12, 0x18, 0xf8];
    let game = fixture(&[
        &chip(0x80000, 0x39c3478f, vec![]),
        &chip(0x20000, 0x6956d778, vec![]),
        &chip(0x80000, 0x509250ec, vec![]),
        &chip(0x80000, 0x09ed5258, vec![]),
        &chip(0x40000, 0x5a4be5e8, sound),
        &chip(0x80000, 0x66c1e5c4, vec![]),
        &chip(0x80000, 0x8ed20a86, vec![]),
    ]);
    ProgramBus::load(&game, &firmware).map(Boot::verification)
}

fn cpu_probe() -> Result<bench::Report, CoreError> {
    const WARMUP: usize = 5;
    const FRAMES: usize = 120;
    let mut board = board()?;
    let mut times = Vec::with_capacity(FRAMES);
    let mut hash = blake3::Hasher::new();
    let mut previous = 0;
    for frame in 0..WARMUP + FRAMES {
        let start = Instant::now();
        let end = board.advance(Default::default())?;
        let elapsed = start.elapsed();
        if frame >= WARMUP {
            times.push(elapsed.as_nanos());
        }
        // Work RAM stores each 68000 word low byte first.
        let ram = &board.system_ram()[..4];
        let count = u32::from_be_bytes([0, ram[1], ram[0], ram[3]]);
        assert!(!end.watchdog_reset, "watchdog at frame {frame}");
        assert!(count > previous, "68000 stalled at frame {frame}");
        assert_eq!(ram[2], count as u8 ^ 0x55, "Z80 reply at frame {frame}");
        hash.update(ram);
        previous = count;
    }
    bench::summarize("ng/m68k-z80", &mut times, hash.finalize())
}

#[test]
fn both_processors_exchange_commands_from_reset() {
    let report = cpu_probe().unwrap();
    assert_eq!(
        report.digest,
        "021a99d8d5b0de3a57ddf27a6d8597e8ae1f085a3be263faf7661123d55bbddf"
    );
}
