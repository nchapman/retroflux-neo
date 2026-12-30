//! Changed for Retroflux NG (MVS) from retroflux-genesis 4713de3f1a4f70e5087cd4d49ed01344845599e6.
//! Juergen Buchmueller (Portable Z80), Eke-Eke (Genesis Plus GX); see z80.rs for terms.
//! Timing and execution reference: FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab, src/cpu/z80 and z80_intf.cpp.
use super::*;

struct TestBus {
    memory: Vec<u8>,
    irq: bool,
    last_read: u64,
    inputs: Vec<(u64, u16)>,
    outputs: Vec<(u64, u16, u8)>,
    writes: Vec<(u64, u16, u8)>,
}

impl TestBus {
    fn new(code: &[u8]) -> Self {
        let mut memory = vec![0; 65536];
        memory[..code.len()].copy_from_slice(code);
        Self {
            memory,
            irq: false,
            last_read: 0,
            inputs: vec![],
            outputs: vec![],
            writes: vec![],
        }
    }
}

impl Bus for TestBus {
    fn read(&mut self, at: u64, addr: u16) -> u8 {
        self.last_read = at;
        self.memory[usize::from(addr)]
    }
    fn write(&mut self, at: u64, addr: u16, value: u8) {
        self.writes.push((at, addr, value));
        self.memory[usize::from(addr)] = value;
    }
    fn input(&mut self, at: u64, port: u16) -> u8 {
        self.inputs.push((at, port));
        0x81
    }
    fn output(&mut self, at: u64, port: u16, value: u8) {
        self.outputs.push((at, port, value));
    }
    fn irq(&self) -> bool {
        self.irq
    }
}

#[cfg(feature = "profile")]
#[test]
fn profile_dispatch_counts_one_instruction_across_prefix_and_handler() {
    for (prefix, handler, bc) in [
        (0xdd, "dist.z80.base.Nop", 0x8100), // Ignored index prefix.
        (0xed, "dist.z80.ed._", 0x8100),     // Undefined ED opcode.
        (0xcb, "dist.z80.cb.Shift", 0x0300), // RLC B.
    ] {
        let mut bus = TestBus::new(&[prefix, 0x00]);
        let mut cpu = Z80 {
            bc: 0x8100,
            ..Z80::default()
        };
        let work = crate::profile::step_work(|| {
            cpu.step(&mut bus);
        });
        assert_eq!((cpu.pc, cpu.ticks, cpu.bc), (2, 8, bc), "{prefix:02x} 00");
        let mut expected = [("dist.z80.base._", 1), (handler, 1), ("z80.dispatch", 1)];
        expected.sort_unstable();
        assert_eq!(work, expected, "{prefix:02x} 00");
    }
}

#[test]
fn bit_samples_memory_mapped_busy_at_the_last_t_state() {
    let mut bus = TestBus::new(&[0xcb, 0x7e]);
    let mut cpu = Z80 {
        hl: 0x4000,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!(bus.last_read, 12);
    assert_eq!(cpu.ticks, bus.last_read);
}

#[test]
fn ei_defers_irq_through_halt_and_stacks_the_following_address() {
    let mut bus = TestBus::new(&[0xfb, 0x76]);
    bus.irq = true;
    let mut cpu = Z80 {
        sp: 0xdff0,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert!(cpu.halted);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.sp, cpu.ticks), (0x39, 0xdfee, 25));
    assert!(!cpu.halted && !cpu.iff1 && !cpu.iff2);
    assert_eq!(bus.writes, [(8, 0xdfef, 0), (8, 0xdfee, 2)]);
}

#[test]
fn nmi_survives_snapshot_and_retn_restores_irq_enable() {
    let mut bus = TestBus::new(&[0x76]);
    bus.memory[0x66..0x68].copy_from_slice(&[0xed, 0x45]);
    let mut cpu = Z80 {
        iff1: true,
        iff2: true,
        im: 1,
        shadow: [1, 2, 3, 4],
        r: 0xfe,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.r, 0x80);
    bus.irq = true;
    cpu.nmi();
    let mut bytes = [0; Z80::SIZE];
    state::encode(&cpu, &mut bytes).unwrap();
    let mut restored: Z80 = state::decode(&bytes).unwrap();
    assert_eq!(cpu, restored);
    restored.step(&mut bus);
    assert_eq!((restored.pc, restored.ticks), (1, 33));
    assert!(!restored.iff1 && restored.iff2);
    restored.step(&mut bus);
    assert_eq!(restored.pc, 2);
    restored.step(&mut bus);
    assert_eq!((restored.pc, restored.ticks), (0x39, 54));
    bytes[Z80::SIZE - 7] = 3;
    assert!(state::decode::<Z80>(&bytes).is_err());
}

#[test]
fn im2_vector_wraps_at_top_of_address_space() {
    let mut bus = TestBus::new(&[0x12]);
    bus.memory[0xffff] = 0x34;
    bus.irq = true;
    let mut cpu = Z80 {
        sp: 0x8000,
        im: 2,
        i: 0xff,
        iff1: true,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.ticks), (0x1235, 0x1234, 23));
}

#[test]
fn indexed_cb_copies_to_plain_register_and_bit_uses_address_flags() {
    // RLC (IY-1),H; BIT 0,(IX-2) (undocumented register field ignored).
    let mut bus = TestBus::new(&[0xdd, 0xfd, 0xcb, 0xff, 0x04, 0xdd, 0xcb, 0xfe, 0x40]);
    bus.memory[0xffff] = 0x80;
    let mut cpu = Z80 {
        ix: 0x2802,
        iy: 0,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.hl, cpu.iy, cpu.r, cpu.f), (0x100, 0, 3, C));
    assert_eq!(bus.writes, [(27, 0xffff, 1)]);
    cpu.step(&mut bus);
    assert_eq!(cpu.f, XY | H | PV | Z | C);
    assert_eq!((cpu.r, cpu.ticks), (5, 47));
    assert_eq!(bus.writes.len(), 1);
}

#[test]
fn inir_samples_before_write_and_otir_uses_decremented_b() {
    let mut bus = TestBus::new(&[0xed, 0xb2, 0xed, 0xb3]);
    let mut cpu = Z80 {
        ticks: 123,
        bc: 0x02be,
        hl: 0x4000,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.ticks), (0, 123 + 21));
    cpu.step(&mut bus);
    assert_eq!(bus.inputs, [(123 + 16, 0x2be), (123 + 37, 0x1be)]);
    assert_eq!(
        bus.writes,
        [(123 + 16, 0x4000, 0x81), (123 + 37, 0x4001, 0x81)]
    );
    assert_eq!(cpu.f, Z | N | H | C | PV);
    cpu.hl = 0x4000;
    cpu.bc = 0x02bf;
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(
        bus.outputs,
        [(123 + 53, 0x1bf, 0x81), (123 + 74, 0xbf, 0x81)]
    );
    assert_eq!(cpu.pc, 4);
}

#[test]
fn repeating_copy_is_interruptible_after_each_byte() {
    let mut bus = TestBus::new(&[0xed, 0xb0]);
    bus.memory[0x1000] = 0x0a;
    let mut cpu = Z80 {
        hl: 0x1000,
        de: 0x2000,
        bc: 2,
        iff1: true,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.f, cpu.wz, cpu.bc, cpu.ticks), (PV | XY, 1, 1, 21));
    bus.irq = true;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.de, bus.memory[0x2000]), (0x39, 0x2001, 10));
}

#[test]
fn decimal_adjust_overflow_and_compare_operand_flags() {
    let mut bus = TestBus::new(&[0x3e, 0x79, 0xc6, 0x21, 0x27, 0xfe, 0x28]);
    let mut cpu = Z80::default();
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.f), (0x9a, S | 8 | PV));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.f), (0, Z | H | PV | C));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.f), (0, S | XY | H | N | C));
}

#[test]
fn pair_arithmetic_uses_bit_11_for_half_and_the_whole_word_for_zero() {
    // ED 4A/42: ADC/SBC HL,BC. DD 09: ADD IX,BC ignores carry and preserves SZPV.
    for (code, lhs, bc, f, result, flags) in [
        ([0xed, 0x4a], 0x7fff, 0, C, 0x8000, S | H | PV),
        ([0xed, 0x4a], 0, 0xffff, C, 0, Z | H | C),
        ([0xed, 0x4a], 0x00ff, 1, !C, 0x0100, 0),
        ([0xed, 0x42], 0x8000, 0, C, 0x7fff, XY | H | PV | N),
        ([0xed, 0x42], 0, 0xffff, C, 0, Z | H | N | C),
        ([0xed, 0x42], 0, 0, C, 0xffff, S | XY | H | N | C),
        ([0xdd, 0x09], 0x27ff, 1, 0xff, 0x2800, S | Z | PV | XY),
        ([0xdd, 0x09], 0xffff, 1, 0, 0, H | C),
    ] {
        let mut bus = TestBus::new(&code);
        let mut cpu = Z80 {
            hl: lhs,
            ix: lhs,
            bc,
            f,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        let pairs = if code[0] == 0xdd {
            (lhs, result)
        } else {
            (result, lhs)
        };
        assert_eq!((cpu.hl, cpu.ix), pairs);
        assert_eq!((cpu.f, cpu.wz, cpu.ticks), (flags, lhs.wrapping_add(1), 15));
    }
}

#[test]
fn block_compare_adjusts_xy_for_half_borrow_and_uses_count_for_pv() {
    let mut bus = TestBus::new(&[0xed, 0xa1, 0xed, 0xa9]); // CPI; CPD
    bus.memory[0x100..0x102].copy_from_slice(&[8, 8]);
    let mut cpu = Z80 {
        hl: 0x100,
        a: 0x10,
        f: C,
        bc: 2,
        ..Z80::default()
    };
    // Difference 8, adjusted to 7: bit 1 becomes Y and X clears.
    cpu.step(&mut bus);
    assert_eq!(cpu.f, 0x20 | H | PV | N | C);
    cpu.step(&mut bus);
    assert_eq!(cpu.f, 0x20 | H | N | C);
    assert_eq!((cpu.a, cpu.hl, cpu.bc, cpu.ticks), (0x10, 0x100, 0, 32));
}

#[test]
fn accumulator_rotates_preserve_status_while_cb_recomputes_parity() {
    for (op, a, carry, result, flags) in [
        (0, 0xa9, 0, 0x53, C | PV),
        (1, 0xa9, 0, 0xd4, S | C | PV),
        (2, 0xa9, 0, 0x52, C),
        (3, 0xa9, 0, 0x54, C),
        (2, 0x14, C, 0x29, XY),
        (3, 0x14, C, 0x8a, S | 8),
        (4, 0xa9, 0, 0x52, C),
        (5, 0xa9, 0, 0xd4, S | C | PV),
        (6, 0xa9, 0, 0x53, C | PV),
        (7, 0xa9, 0, 0x54, C),
    ] {
        let initial = Z80 {
            a,
            f: Z | H | N | XY | carry,
            ..Z80::default()
        };
        let mut cpu = initial.clone();
        cpu.step(&mut TestBus::new(&[0xcb, op * 8 + 7]));
        assert_eq!((cpu.a, cpu.f), (result, flags), "CB action {op}");
        if op < 4 {
            let mut cpu = initial;
            cpu.step(&mut TestBus::new(&[op * 8 + 7]));
            assert_eq!(
                (cpu.a, cpu.f),
                (result, Z | (flags & (XY | C))),
                "action {op}"
            );
        }
    }
}

#[test]
fn last_byte_of_a_full_prefix_run_can_still_dispatch_across_wrap() {
    let mut bus = TestBus::new(&[]);
    bus.memory.fill(0xdd);
    bus.memory[0xfffe] = 0xfd;
    bus.memory[0xffff] = 0x21; // LD IY,nn; operands wrap to the first two DDs.
    let mut cpu = Z80::default();
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.ix, cpu.iy), (2, 0xffff, 0xdddd));
    assert_eq!((cpu.r, cpu.ticks), (0, 65535 * 4 + 10));
}

#[test]
fn prefix_only_memory_yields_to_machine() {
    let mut bus = TestBus::new(&[]);
    bus.memory.fill(0xdd);
    let mut cpu = Z80 {
        pc: 0x4567,
        r: 0xfe,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.r, cpu.ticks), (0x4567, 0xfe, 65536 * 4));
}

#[test]
fn reset_clears_registers_and_latches_without_rewinding_time() {
    let mut cpu = Z80 {
        ticks: 42,
        pc: 1,
        sp: 2,
        f: 0xff,
        ix: 3,
        iy: 4,
        shadow: [5; 4],
        after_retn: true,
        halted: true,
        ..Z80::default()
    };
    cpu.nmi();
    cpu.reset();
    assert_eq!(
        cpu,
        Z80 {
            ticks: 42,
            ..Z80::default()
        }
    );
    assert_eq!((cpu.pc(), cpu.af(), cpu.ix, cpu.iy), (0, 0, 0xffff, 0xffff));
}

#[test]
fn indexed_bit_six_aliases_follow_the_pinned_fbneo_bit_four_dispatch() {
    for op in 0x70..=0x77 {
        let mut bus = TestBus::new(&[0xfd, 0xcb, 1, op]);
        bus.memory[0x100] = 0x40;
        let mut cpu = Z80 {
            iy: 0xff,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        assert_eq!(cpu.f, if op == 0x76 { H } else { H | PV | Z }, "{op:02x}");
        assert!(bus.writes.is_empty());
    }
}

#[test]
fn snapshots_reject_unreachable_interrupt_latches() {
    // Each byte is a valid boolean, but no completed instruction leaves these combinations.
    for [iff1, iff2, after_ei, after_retn] in [
        [true, false, false, false],
        [false, true, true, false],
        [false, false, true, false],
        [true, true, true, true],
    ] {
        let cpu = Z80 {
            iff1,
            iff2,
            after_ei,
            after_retn,
            ..Z80::default()
        };
        let mut bytes = [0; Z80::SIZE];
        state::encode(&cpu, &mut bytes).unwrap();
        assert!(state::decode::<Z80>(&bytes).is_err(), "accepted {cpu:?}");
    }
}

#[test]
fn restored_nmi_return_aliases_sample_level_irq_on_different_boundaries() {
    for op in [0x45, 0x4d, 0x55, 0x5d, 0x65, 0x6d, 0x75, 0x7d] {
        let mut bus = TestBus::new(&[0xfb, 0xd3, 0x0c]); // EI; OUT (reply),A
        bus.memory[0x66..0x68].copy_from_slice(&[0xed, op]);
        bus.memory[0x38..0x3a].copy_from_slice(&[0xed, 0x5f]); // LD A,R
        bus.irq = true;
        let mut cpu = Z80 {
            a: 0x28,
            f: C,
            r: 0xfc,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        cpu.nmi();
        let mut bytes = [0; Z80::SIZE];
        state::encode(&cpu, &mut bytes).unwrap();
        let mut restored: Z80 = state::decode(&bytes).unwrap();
        restored.step(&mut bus); // NMI before IRQ, includes return
        assert_eq!((restored.pc, restored.ticks, restored.r), (1, 29, 0xff));
        state::encode(&restored, &mut bytes).unwrap();
        cpu = state::decode(&bytes).unwrap();
        let retn = op & 8 == 0;
        if retn {
            cpu.step(&mut bus); // RETN restores IFF1 only after sampling IRQ
            assert_eq!(bus.outputs, [(40, 0x280c, 0x28)]);
        }
        cpu.step(&mut bus); // IRQ increments R once, then twice for LD A,R
        assert_eq!(cpu.pc, 0x3a, "ED {op:02x}");
        assert_eq!(cpu.ticks, if retn { 62 } else { 51 });
        assert_eq!(cpu.a, if retn { 0x83 } else { 0x82 });
        assert_eq!(cpu.f, S | C); // IFF2 cleared, even when A has even parity
        assert_eq!(bus.memory[0xfffe], if retn { 3 } else { 1 });
        assert_eq!(bus.outputs.len(), usize::from(retn));
    }
}

#[test]
fn bit_hl_uses_port_wz_and_carry_ops_merge_xy_with_a() {
    // IN A,(ff) carries into WZ high; OUT (ff),A wraps only WZ low.
    for (op, wz, xy) in [(0xdb, 0x2800, XY), (0xd3, 0x2700, 0x20)] {
        let mut bus = TestBus::new(&[op, 0xff, 0xcb, 0x46, 0x3e, 8, 0x37, 0x3f]);
        let mut cpu = Z80 {
            a: 0x27,
            hl: 0xf800,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        cpu.step(&mut bus); // BIT 0,(HL) on zero; neither HL nor the data supplies X/Y
        assert_eq!((cpu.wz, cpu.f), (wz, xy | H | Z | PV));
        cpu.step(&mut bus); // LD A,8
        cpu.step(&mut bus); // SCF
        assert_eq!(cpu.f, XY | Z | PV | C);
        cpu.step(&mut bus); // CCF
        assert_eq!(cpu.f, XY | Z | PV | H);
    }
}
