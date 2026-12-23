use super::*;

/// Generated Z80 code, no game program or recorded inputs.
pub(in crate::cps) fn program() -> Vec<u8> {
    let mut code = vec![0; 0x20000];
    let mut setup = vec![0x31, 0xfe, 0xff]; // LD SP,fffe
    for (register, value) in [(2u8, 0x1020u16), (5, 0x3000), (4, 0x2000), (6, 0x1800)] {
        let [hi, lo] = value.to_be_bytes();
        for (offset, byte) in [hi, lo, register].into_iter().enumerate() {
            setup.extend([0x3e, byte, 0x32, offset as u8, 0xd0]);
        }
    }
    // Wait for the DSP before sending commands, then sleep between IRQs.
    code[..3].copy_from_slice(&[0xc3, 0, 2]);
    let wait = [0x3a, 7, 0xd0, 0xb7, 0x28, 0xfa]; // LD A,(d007); OR A; JR Z,wait
    setup.extend([0xfb, 0x76, 0x18, 0xfd]);
    code[0x200..0x206].copy_from_slice(&wait);
    code[0x206..0x206 + setup.len()].copy_from_slice(&setup);
    let handler = [
        0x21, 0, 0xc0, 0x34, 0x7e, // increment IRQ count
        0x32, 3, 0xd0, 0x3a, 0, 0x80, 0x32, 1, 0xc0, // switch bank, publish byte
        0x3a, 7, 0xd0, 0x32, 2, 0xc0, // publish ready flag
        0x7e, 0xe6, 31, 0xc6, 0x10, 0x32, 1, 0xd0, // move pan
        0x3e, 1, 0x32, 0, 0xd0, 0x3e, 0x80, 0x32, 2, 0xd0, 0xfb, 0xed, 0x4d, // EI; RETI
    ];
    code[0x38..0x38 + handler.len()].copy_from_slice(&handler);
    for bank in 0..6 {
        code[0x8000 + bank * 0x4000] = 0x31 + bank as u8;
    }
    code
}

#[test]
fn held_timer_irq_is_taken_once_per_expiry() {
    let rom = program();
    let mut board = SoundBoard::new(&rom, &[]).unwrap();
    board.finish();
    assert_eq!(board.shared()[..3], [4, 0x35, 128]);
}

#[test]
fn main_mailbox_syncs_low_reads_and_trigger_writes_only() {
    let program = program();
    assert!(SoundBoard::new(&program[..0x7fff], &[]).is_err());
    let mut board = SoundBoard::new(&program, &[]).unwrap();
    board.write(MAIN_CYCLES / 4, 0x618000, 33);
    board.write(MAIN_CYCLES / 4, 0x618021, 44);
    assert_eq!(board.read(MAIN_CYCLES / 4, 0x618020), 0xff);
    assert_eq!(board.cycles(), 0);
    assert_eq!(board.shared()[0], 0);
    assert_eq!(board.shared()[16], 44);
    board.write(MAIN_CYCLES / 4, 0x61801f, 55);
    assert_eq!(board.cycles(), 33539);
    assert_eq!(board.shared()[15], 55);
    assert_eq!(board.read(MAIN_CYCLES / 2, 0x618001), 2);
    assert_eq!(board.cycles(), 67081);
}

#[test]
fn timed_z80_program_matches_reference_across_board_reset() {
    let rom = program();
    let samples: Vec<_> = (0..131072)
        .map(|i| ((i * 37) ^ (i >> 6) ^ ((i >> 12) * 11)) as u8)
        .collect();
    let mut board = SoundBoard::new(&rom, &samples).unwrap();
    // FBNeo 88e7f4a5: QsndNewFrame, four QsndSyncZ80 calls, QsndEndFrame.
    let checkpoints = [
        (0, 4, 0x35, 134161, 0xc8b39123),
        (1, 8, 0xc3, 134161, 0xe4c79a21),
        (4, 21, 0x36, 134163, 0xf786bd5d),
        (15, 67, 0x34, 134163, 0x01925cfe),
        (16, 67, 0x34, 134160, 0x2e483ece),
        (17, 71, 0xc3, 134160, 0xe3297b60),
        (31, 130, 0x33, 134162, 0x7d98eff6),
    ];
    for frame in 0..32 {
        if frame == 16 {
            board.reset();
        }
        for quarter in 1..=4 {
            board.sync(MAIN_CYCLES * quarter / 4);
        }
        let cycles = board.cycles();
        let block = board.finish();
        if let Some(&(_, irq, bank, elapsed, expected)) = checkpoints.iter().find(|c| c.0 == frame)
        {
            let audio = block.iter().flatten().fold(0u32, |h, &s| {
                (h ^ (h >> 15))
                    .wrapping_mul(16777619)
                    .wrapping_add_signed(i32::from(s))
            });
            assert_eq!(audio, expected, "frame {frame} audio");
            assert_eq!(cycles, elapsed);
            assert_eq!(board.cycles(), elapsed - CYCLES);
            assert_eq!(board.shared()[..3], [irq, bank, 128]);
        }
    }
}

#[test]
fn d_window_fetches_fixed_rom_but_data_reads_use_the_device_bus() {
    let mut rom = program();
    rom[..3].copy_from_slice(&[0xc3, 0, 0xd1]); // JP d100
    rom[0x100..0x10d].copy_from_slice(&[
        0x3e, 0x5a, 0x32, 0, 0xc0, 0x3a, 0, 0xd1, 0x32, 1, 0xc0, 0x76, 0,
    ]);
    let mut board = SoundBoard::new(&rom, &[]).unwrap();
    board.finish();
    assert_eq!(board.shared()[..2], [0x5a, 0]);
}
