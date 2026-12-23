//! Generated tests for the SH-2 port. Reference protocol: docs/cps3.md.

use super::{Cpu, FLAGS, test_bus};

const WORK: u32 = 0x0200_0000;

#[test]
fn instruction_sweep_matches_pinned_handlers() {
    let mut bus = test_bus(&[]);
    for i in 0..2048u32 {
        bus.store_long(WORK + i * 4, (i + 1).wrapping_mul(0x9e37_79b9))
            .unwrap();
    }
    let mut trace = blake3::Hasher::new();
    let mut count = 0;
    for op in 0..=u16::MAX {
        // Indexed instructions add two addresses. Keep their sum in work RAM.
        let indexed = op < 0x1000 && (4..=6).contains(&(op & 7)) || (0xcc00..0xd000).contains(&op);
        let base = if indexed { WORK / 2 } else { WORK };
        let mut cpu = Cpu::reset(WORK + 4096, 0);
        cpu.r = std::array::from_fn(|i| base + 256 + i as u32 * 8);
        cpu.gbr = base + 512;
        cpu.vbr = WORK;
        cpu.sr = (u32::from(op) * 0xabcd) & FLAGS;
        cpu.pr = WORK + 32;
        cpu.mach = 0x8000_1234;
        cpu.macl = 0xffff_9999;
        bus.store_word(cpu.pc, op).unwrap();
        let cycles = match cpu.step(&mut bus) {
            Ok(cycles) => cycles,
            Err("unsupported SH-2 diagnostic opcode") => continue,
            Err(e) => panic!("{op:04x}: {e}"),
        };
        count += 1;
        let result = [
            u32::from(op),
            cycles,
            cpu.pc,
            cpu.slot.unwrap_or(0),
            cpu.sr,
            cpu.pr,
            cpu.vbr,
            cpu.gbr,
            cpu.mach,
            cpu.macl,
        ];
        for value in result.into_iter().chain(cpu.r) {
            trace.update(&value.to_le_bytes());
        }
    }
    for i in 0..2048 {
        trace.update(&bus.long(WORK + i * 4).unwrap().to_le_bytes());
    }

    assert_eq!(count, 53_752);
    assert_eq!(
        trace.finalize().to_hex().as_str(),
        "126395f7d03d2cb00b4c16ce970331cc17e59756d877111653ac0c0874e2803c"
    );
}

#[test]
fn trap_vector_in_the_exception_frame_reads_the_newly_stacked_pc() {
    let mut bus = test_bus(&[0xc300_0009]);
    let mut cpu = Cpu::reset(0, WORK + 8);
    cpu.vbr = WORK;
    assert_eq!(cpu.step(&mut bus), Ok(8));
    assert_eq!(cpu.next_pc(), 2);
}

#[test]
fn all_control_transfers_in_slots_stack_destination_even_if_not_taken() {
    for op in [
        0x0103, 0x0223, 0x000b, 0x002b, 0x410b, 0x422b, 0x8900, 0x8b00, 0x8d00, 0x8f00, 0xa000,
        0xb000, 0xc380,
    ] {
        let mut rom = [0u32; 7];
        rom[0] = 0xa006_0000 | op;
        rom[6] = 20;
        let mut bus = test_bus(&rom);
        let mut cpu = Cpu::reset(0, WORK + 8);
        assert_eq!(cpu.step(&mut bus), Ok(2));
        assert_eq!(cpu.next_pc(), 2);
        assert_eq!(cpu.step(&mut bus), Ok(1));
        assert_eq!(cpu.next_pc(), 20, "{op:04x}");
        assert_eq!(bus.stack_frame(WORK).unwrap(), &[16, 0xf0]);
    }
}

#[test]
fn trap_return_and_register_call_preserve_distinct_return_addresses() {
    // JSR @R1; MOV #1,R2; SLEEP; NOP; TRAPA #4; RTS; ADD #2,R2; NOP;
    // vector 4 -> RTE; ADD #4,R2
    let mut bus = test_bus(&[
        0x410b_e201,
        0x001b_0009,
        0xc304_000b,
        0x7202_0009,
        20,
        0x002b_7204,
    ]);
    let mut cpu = Cpu::reset(0, WORK + 8);
    cpu.r[1] = 8;
    for (pc, cycles) in [
        (0, 2),
        (2, 1),
        (8, 8),
        (20, 4),
        (22, 1),
        (10, 2),
        (12, 1),
        (4, 3),
        (4, 3),
    ] {
        assert_eq!(cpu.next_pc(), pc);
        assert_eq!(cpu.step(&mut bus), Ok(cycles));
    }
    assert_eq!(cpu.r[2], 7);
    assert_eq!(cpu.r[15], WORK + 8);
    assert_eq!(bus.stack_frame(WORK).unwrap(), &[10, 0xf0]);
}
