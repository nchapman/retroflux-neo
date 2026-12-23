use super::*;

mod memory;
mod on_chip;

struct Program {
    words: Vec<u32>,
    pc: usize,
    literals: usize,
}

impl Program {
    fn new() -> Self {
        let mut words = vec![0; 16384];
        words[0] = 0x400;
        words[1] = 0x02080000;
        words[69] = 0x500;
        words[70] = 0x540;
        Self {
            words,
            pc: 0x400,
            literals: 0x700,
        }
    }

    fn emit(&mut self, ops: &[u16]) {
        for &op in ops {
            let shift = if self.pc & 2 == 0 { 16 } else { 0 };
            self.words[self.pc / 4] |= u32::from(op) << shift;
            self.pc += 2;
        }
    }

    fn load(&mut self, register: u16, value: u32) {
        let offset = (self.literals - ((self.pc + 4) & !3)) / 4;
        assert!(offset < 256);
        self.emit(&[0xd000 | (register << 8) | offset as u16]);
        self.words[self.literals / 4] = value;
        self.literals += 4;
    }

    fn store(&mut self, address: u32, value: u32) {
        self.load(1, address);
        self.load(0, value);
        self.emit(&[0x2101]); // MOV.W R0,@R1
    }
}

fn program(late_dma: bool) -> Vec<u32> {
    let mut p = Program::new();
    for (reg, value) in [
        WORK,
        WORK + 4,
        WORK + 8,
        WORK + 12,
        0x040c000c,
        0x040c00ae,
        2,
    ]
    .into_iter()
    .enumerate()
    {
        p.load(8 + reg as u16, value);
    }
    p.store(0x040c006e, 64); // normal zoom
    p.store(0x040c00a0, 0x20);
    p.store(0x040c00ac, 256);
    p.store(0x05042000, 1); // score glyph 1
    for i in 0..8 {
        p.store(0x05048040 + i * 8, 0x21 + i);
    }
    for (reg, value) in [
        (3, 64),
        (5, 1),
        (6, 4095),
        (7, 31),
        (9, 64),
        (10, 4200),
        (11, 64),
        (14, 31000),
        (15, 19000),
        (256, 1),
    ] {
        p.store(0x040e0000 + reg * 2, value);
    }
    // Observe the saved word and cabinet through ordinary CPU reads.
    p.load(1, 0x05001100);
    p.emit(&[0x6011]);
    p.load(1, 0x05001202);
    p.emit(&[0x6011]);
    p.load(1, WORK + 16);
    p.emit(&[0x2102]);
    p.load(1, 0x05000002);
    p.emit(&[0x6011]);
    p.load(1, WORK + 20);
    p.emit(&[0x2102]);
    if late_dma {
        // DT / BF holds off the first transfer until the last interleave.
        p.load(3, 104800);
        p.emit(&[0x4310, 0x8bfd]);
    }
    p.emit(&[0xe000, 0x400e, 0x2de1]); // unmask IRQs and start palette DMA
    // Accumulate DMA busy, publish the loop count and increment in the slot.
    p.emit(&[0x60c1, 0x370c, 0x2a72, 0x2b62, 0xaffa, 0x7601]);
    assert!(p.pc < 0x500);

    p.pc = 0x500;
    p.load(2, 0x05110000);
    p.emit(&[0x2201, 0x7401, 0x2842, 0x002b, 0x0009]); // ack and count IRQ10, RTE
    p.pc = 0x540;
    p.load(2, 0x05100000);
    p.emit(&[0x2201, 0x7501, 0x2952]); // ack and count IRQ12
    p.load(2, 0x05001080);
    p.emit(&[0x2251]);
    p.load(2, 0x040c00a2);
    p.emit(&[0x2251, 0x2de1, 0x002b, 0x0009]); // change palette source and retrigger
    p.words
}

fn check_trace(late_dma: bool, expected: &str) {
    let program = program(late_dma);
    let data: Vec<_> = (0..65536).map(|i| (i * 73 + (i >> 5) * 29) as u8).collect();
    let mut board = Board::new(&program, &data, [0; 512]).unwrap();
    let mut trace = blake3::Hasher::new();
    let mut record = Vec::with_capacity(700068);
    for i in 0..32 {
        if i == 16 {
            board.reset();
        }
        let out = board.advance(Cabinet::default()).unwrap();
        assert_eq!(out.transfers, 1);
        assert!(out.stereo.iter().flatten().any(|&s| s != 0));
        assert_ne!(out.screen[0], 0);
        let (pc, cycles, transfers) = (out.pc, out.cycles, out.transfers);
        let stereo = out.stereo;
        record.clear();
        for word in [pc, cycles, transfers] {
            record.extend(word.to_le_bytes());
        }
        // The borrowed display and RAM both belong to the board.
        let pixels: Vec<_> = out.screen.iter().flat_map(|c| c.to_le_bytes()).collect();
        for word in board.system_ram() {
            record.extend(word.to_le_bytes());
        }
        record.extend(pixels);
        for sample in stereo.into_iter().flatten() {
            record.extend(sample.to_le_bytes());
        }
        record.extend(board.configuration());
        assert_eq!(record.len(), 700068);
        trace.update(&record);
        if i % 16 == 0 {
            let (duration, ram) = if late_dma {
                (421795, [1, 0, 1428, 356])
            } else {
                (419533, [2, 0, 1432, 59917])
            };
            assert_eq!((pc, cycles), (0x540, duration));
            assert_eq!(&board.system_ram()[..4], &ram);
            assert_eq!(board.system_ram()[4], if i == 0 { 0 } else { 15 });
            assert_eq!(board.system_ram()[5], u32::MAX);
        }
        if late_dma && i % 16 == 1 {
            assert_eq!((pc, cycles), (0x540, 419533));
            assert_eq!(&board.system_ram()[..4], &[5, 1, 2848, 59959]);
        }
        if !late_dma && i % 16 == 15 {
            // The next instruction is the delay slot, not the IRQ12 vector.
            assert_eq!((pc, cycles), (0x4b6, 419534));
            assert_eq!(&board.system_ram()[..4], &[37, 15, 22800, 958842]);
        }
    }
    assert_eq!(trace.finalize().to_hex().as_str(), expected);
}

#[test]
fn generated_sh2_frame_trace_matches_pinned_cpu_and_driver() {
    check_trace(
        false,
        "c4cfd6738105ab9d3c463efb5bd89c9d54c46afee47c55ea205b09722ba5c579",
    );
}

#[test]
fn late_palette_completion_crosses_the_frame_and_carries_into_the_next() {
    check_trace(
        true,
        "8d1bd9fc9af007e02ccc37c2a75cad061473970ac67ef983a7f54c78eec26110",
    );
}

#[test]
fn subroutine_delay_slots_and_conditional_branches_retire_in_order() {
    let mut p = Program::new();
    p.load(1, WORK);
    p.emit(&[
        0xe003, // MOV #3,R0
        0xb004, // BSR 0x410
        0xe2ff, // MOV #-1,R2
        0x2122, // MOV.L R2,@R1
        0xaffe, 0x0009, // spin
        0x0009, 0x7202, // ADD #2,R2
        0x4010, // DT R0
        0x8bfc, // BF 0x410
        0x000b, 0x72ff, // RTS; ADD #-1,R2
    ]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    board.advance(Cabinet::default()).unwrap();
    assert_eq!(board.system_ram()[0], 4);
}

#[test]
fn branch_in_a_delay_slot_stacks_the_target_and_takes_vector_six() {
    let mut p = Program::new();
    p.words[6] = 0x500;
    p.emit(&[0xa006, 0xaffe]);
    p.pc = 0x500;
    p.emit(&[0xaffe, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    board.advance(Cabinet::default()).unwrap();
    assert_eq!(&board.system_ram()[0x1fffe..], &[0x410, 0xf0]);
}

#[test]
fn exception_stack_underflow_does_not_overwrite_the_first_ram_word() {
    let mut p = Program::new();
    p.load(15, WORK + 4);
    p.emit(&[0xa006, 0xaffe]); // illegal slot requires an eight-byte stack frame
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    assert!(board.advance(Cabinet::default()).is_err());
    assert_eq!(board.system_ram()[0], 0);
}

#[test]
fn truncated_return_frame_does_not_schedule_a_delayed_jump() {
    let mut p = Program::new();
    p.load(15, LAST - 3);
    p.emit(&[0x002b, 0x0009, 0xaffe, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    assert!(board.advance(Cabinet::default()).is_err());
    assert_eq!(board.cpu.next_pc(), 0x402);
    assert!(board.advance(Cabinet::default()).is_err());
}

#[test]
fn failed_instruction_cannot_be_skipped_by_retrying_the_frame() {
    let mut p = Program::new();
    p.emit(&[0xe001, 0x6001, 0xaffe, 0x0009]); // unaligned MOV.W then valid loop
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    let first = board.advance(Cabinet::default()).err().unwrap();
    let retry = board.advance(Cabinet::default()).err().unwrap();
    assert!(retry.contains("reset"));
    board.reset();
    assert_eq!(board.advance(Cabinet::default()).err(), Some(first));
    assert_ne!(first, retry);
}

#[test]
fn pc_relative_word_uses_the_halfword_base_unlike_a_longword() {
    let mut p = Program::new();
    p.load(1, WORK);
    // MOV.W at 0x402 uses 0x406 + 2*2, not 0x404 + 2*2 (FBNeo MOVWI).
    p.emit(&[0x9002, 0x2102, 0xaffe, 0x0009, 0x8001]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    board.advance(Cabinet::default()).unwrap();
    assert_eq!(board.system_ram()[0], 0xffff8001);
}

#[test]
fn invalid_vectors_bad_memory_and_unknown_instructions_fail_closed() {
    for program in [
        &[][..],
        &[0, 0],
        &[5, LAST + 1],
        &[8, LAST + 1],
        &[4, WORK + 4],
    ] {
        assert!(Board::new(program, &[], [0; 512]).is_err());
    }
    for op in [0xffff, 0x2002, 0x6001] {
        let mut p = Program::new();
        p.emit(&[0xe001, op]);
        let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
        assert!(board.advance(Cabinet::default()).is_err());
    }
}
