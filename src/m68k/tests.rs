use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read8(u32),
    Read16(u32),
    Read32(u32),
    Write8(u32, u8),
    Write16(u32, u16),
    Write32(u32, u32),
}
use Access::*;

#[derive(Clone, Default)]
struct Ram {
    bytes: Vec<u8>,
    level: u8,
    hold_irq: bool,
    stable: bool,
    second_port: Option<u32>,
    mapping: u8,
    acknowledged: Option<(usize, u8)>,
    irq_on_write: Option<(u32, u8)>,
    events: Vec<(u64, Access)>,
}

impl Ram {
    fn words(&mut self, addr: usize, data: &[u16]) {
        for (slot, word) in self.bytes[addr..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(data)
        {
            slot.copy_from_slice(&word.to_be_bytes());
        }
    }

    fn word(&self, addr: usize) -> u16 {
        u16::from_be_bytes([self.bytes[addr], self.bytes[addr + 1]])
    }

    fn writes(&self) -> Vec<(u64, Access)> {
        let write = |access: &Access| matches!(access, Write8(..) | Write16(..) | Write32(..));
        let events = self.events.iter().copied();
        events.filter(|(_, access)| write(access)).collect()
    }
}

impl Bus for Ram {
    fn read8(&mut self, at: u64, a: u32) -> u8 {
        self.events.push((at, Read8(a)));
        self.bytes[a as usize & 0xfff]
    }

    fn read16(&mut self, at: u64, a: u32) -> u16 {
        self.events.push((at, Read16(a)));
        self.word(a as usize & 0xfff)
    }

    fn write8(&mut self, at: u64, a: u32, v: u8) {
        self.events.push((at, Write8(a, v)));
        self.bytes[a as usize & 0xfff] = v;
    }

    fn write16(&mut self, at: u64, a: u32, v: u16) {
        if let Some((addr, level)) = self.irq_on_write
            && a == addr
        {
            self.level = level;
        }
        self.events.push((at, Write16(a, v)));
        self.words(a as usize & 0xfff, &[v]);
    }

    fn stable_word(&self, addr: u32) -> Option<u16> {
        (self.stable && addr < 0x400 && addr & 1 == 0).then(|| self.word(addr as usize))
    }

    fn stream_port(&self, addr: u32) -> bool {
        self.stable && (addr == 0x600 || Some(addr) == self.second_port)
    }

    fn trace_key(&self) -> Option<u8> {
        self.stable.then_some(self.mapping)
    }

    fn trace_word(&self, addr: u32) -> Option<u16> {
        self.stable_word(addr)
    }

    fn trace_data(&self, addr: u32, bytes: u32) -> bool {
        self.stable && addr >= 0x400 && addr <= 0x1000 - bytes && (bytes == 1 || addr & 1 == 0)
    }

    fn irq(&self) -> u8 {
        self.level
    }

    fn acknowledge(&mut self, level: u8) {
        assert_eq!(level, self.level);
        self.acknowledged = Some((self.events.len(), level));
        if !self.hold_irq {
            self.level = 0;
        }
    }
}

fn setup(program: &[u16]) -> (M68k, Ram) {
    let mut ram = Ram {
        bytes: vec![0; 4096],
        ..Ram::default()
    };
    ram.words(0, &[0, 0x800, 0, 0x100]);
    ram.words(0x100, program);
    let mut cpu = M68k::default();
    cpu.reset(&mut ram);
    (cpu, ram)
}

#[cfg(feature = "profile")]
#[test]
fn profile_dispatch_counts_timing_rejections_but_families_do_not() {
    let (mut cpu, mut bus) = setup(&[0x702a, 0x7100]); // MOVEQ #42,D0; reserved bit set
    bus.words(16, &[0, 0x400]); // Illegal instruction vector.

    let legal = crate::profile::step_work(|| cpu.step(&mut bus));
    assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (42, 0x102, 4));
    assert_eq!(
        legal,
        [("dist.m68k.family.MoveQuick", 1), ("m68k.dispatch", 1)]
    );

    let rejected = crate::profile::step_work(|| cpu.step(&mut bus));
    assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (42, 0x400, 38));
    assert_eq!(rejected, [("m68k.dispatch", 1)]);
}

#[test]
fn word_streams_match_single_steps_across_partial_transfers_and_counter_exhaustion() {
    for program in [
        &[0x3298, 0x3298, 0x3298, 0x3298, 0x51c8, 0xfff6, 0x60fe][..],
        &[0x32bc, 0x2222, 0x32bc, 0x8000, 0x51c8, 0xfff6, 0x60fe],
        &[0x4251, 0x51c8, 0xfffc, 0x60fe],
    ] {
        for budget in 1..250 {
            let (mut fast, mut bus) = setup(program);
            bus.stable = true;
            bus.words(0x300, &[0x8000, 7, 8, 9, 0xffff, 0, 1, 2]);
            fast.r[0] = 0x43210003;
            fast.r[8] = 0x300;
            fast.r[9] = 0x600;
            let (mut slow, _) = setup(program);
            slow.r = fast.r;
            let mut reference = bus.clone();
            let end = fast.ticks + budget;
            fast.run_slice(&mut bus, end);
            while slow.ticks < end && slow.pc != 0x100 + program.len() as u32 * 2 - 2 {
                slow.step(&mut reference);
            }
            if slow.ticks < end {
                slow.run_slice(&mut reference, end);
            }
            assert_eq!(
                (fast.pc, fast.ticks, fast.sr, fast.pref_addr, fast.pref_word),
                (slow.pc, slow.ticks, slow.sr, slow.pref_addr, slow.pref_word)
            );
            assert_eq!(fast.r, slow.r);
            assert_eq!(bus.bytes, reference.bytes);
            // The port sees every word, in order and on time.
            assert_eq!(bus.writes(), reference.writes());
            if budget == 249 && !cfg!(feature = "diagnostics") {
                assert!(bus.events.len() < reference.events.len());
            }
        }
    }
}

#[test]
fn streams_with_unstable_shape_or_destination_execute_every_transfer() {
    for (program, port, second_port) in [
        // The destination is a port, but moves with the source it shares.
        (
            &[0x3098, 0x3098, 0x3098, 0x51c8, 0xfff8, 0x60fe][..],
            0x600,
            0x302,
        ),
        // Ordinary RAM isn't a port.
        (&[0x3298, 0x3298, 0x51c8, 0xfffa, 0x60fe], 0x700, 0x602),
        (&[0x4251, 0x51c8, 0xfffc, 0x60fe], 0x700, 0x602),
        // Two ports, an unrelated opcode, then a body that is too long.
        (&[0x4251, 0x4252, 0x51c8, 0xfffa, 0x60fe], 0x600, 0x602),
        (&[0x4251, 0x4e71, 0x51c8, 0xfffa, 0x60fe], 0x600, 0x602),
        (
            &[
                0x4251, 0x4251, 0x4251, 0x4251, 0x4251, 0x4251, 0x4251, 0x4251, 0x4251, 0x51c8,
                0xffec, 0x60fe,
            ],
            0x600,
            0x602,
        ),
    ] {
        let run = |stable| {
            let (mut cpu, mut bus) = setup(program);
            bus.stable = stable;
            bus.second_port = Some(second_port);
            bus.words(0x300, &[0x8000, 7, 8, 9, 0xffff, 0, 1, 2]);
            cpu.r[0] = 3;
            cpu.r[8] = 0x300;
            cpu.r[9] = port;
            cpu.r[10] = 0x602;
            cpu.run_slice(&mut bus, 1000);
            (cpu.ticks, cpu.pc, cpu.sr, cpu.r, bus.bytes, bus.events)
        };
        assert_eq!(run(true), run(false), "{program:x?}");
    }
}

#[test]
fn predecoded_loops_match_stepwise_ram_flags_stack_and_prefetch() {
    for (program, batched) in [
        // Subtract and compare on RAM, leaving by a short branch after underflow.
        (
            &[0x5339, 0, 0x401, 0x0c39, 250, 0, 0x401, 0x62f0][..],
            false,
        ),
        // Balanced call with a stack spill, arithmetic and rotation.
        (
            &[
                0x4eba, 6, 0x60fa, 0, 0x3f03, 0x3639, 0, 0x400, 0xe65b, 0x0643, 0x1234, 0xd779, 0,
                0x402, 0x361f, 0x4e75,
            ],
            false,
        ),
        // Forward word branch, clear, quick add, then backward word branch.
        (
            &[
                0x0c79, 2, 0, 0x402, 0x6700, 16, 0x4279, 0, 0x404, 0x5279, 0, 0x402, 0x6000, 0xffe6,
            ],
            false,
        ),
        // Independent compares permit batching, even across short budgets.
        (
            &[
                0x5339, 0, 0x401, 0x4239, 0, 0x403, 0x0c39, 0, 0, 0x402, 0x67ea,
            ],
            true,
        ),
        // A distinct operand whose low six address bits collide doesn't.
        (
            &[
                0x5339, 0, 0x401, 0x4239, 0, 0x403, 0x0c39, 0, 0, 0x441, 0x67ea,
            ],
            false,
        ),
        // In-place word recurrence inside a balanced register spill.
        (
            &[
                0x3f03, 0x3639, 0, 0x400, 0xe65b, 0x0643, 0x1234, 0xd779, 0, 0x400, 0x361f, 0x60e8,
            ],
            true,
        ),
        // The same with a subtraction and a right rotation.
        (
            &[
                0x3f03, 0x3639, 0, 0x400, 0xe05b, 0x0443, 0x1234, 0xd779, 0, 0x400, 0x361f, 0x60e8,
            ],
            true,
        ),
        // A subroutine may overwrite its own return address. Exit at the real RTS.
        (&[0x4eba, 6, 0x60fa, 0, 0x5279, 0, 0x7fe, 0x4e75], false),
    ] {
        for budget in (1..800).step_by(3) {
            let (mut fast, mut bus) = setup(program);
            bus.stable = true;
            bus.words(0x400, &[0x8300, 0, 0x7777]);
            fast.r[3] = 0x1234_ffff;
            let (mut slow, _) = setup(program);
            slow.r = fast.r;
            let mut reference = bus.clone();
            let end = fast.ticks + budget;
            fast.run_trace(&mut bus, end, &mut BackEdge::default())
                .expect("eligible loop");
            while slow.ticks < fast.ticks {
                slow.step(&mut reference);
            }
            assert_eq!(
                (fast.pc, fast.ticks, fast.sr, fast.pref_addr, fast.pref_word),
                (slow.pc, slow.ticks, slow.sr, slow.pref_addr, slow.pref_word)
            );
            assert_eq!(fast.r, slow.r);
            assert_eq!(bus.bytes, reference.bytes);
            if !batched {
                assert_eq!(bus.writes(), reference.writes());
            } else if budget > 700 {
                assert!(
                    bus.writes().len() < reference.writes().len(),
                    "{program:x?}"
                );
            }
        }
    }
}

#[test]
fn cached_loop_rechecks_rom_mapping_and_stack_bounds() {
    let (mut cpu, mut bus) = setup(&[0x3f02, 0x301f, 0x60fa]);
    cpu.r[2] = 7;
    bus.stable = true;
    let mut hot = BackEdge::default();
    let end = cpu.ticks + 26;
    cpu.run_trace(&mut bus, end, &mut hot).unwrap();
    assert_eq!(cpu.r[0], 7);
    assert_eq!(cpu.pc, 0x100);

    // Remapping the same addresses must not replay the old MOVE pair.
    bus.mapping = 1;
    bus.words(0x100, &[0x0640, 9, 0x60fa]);
    cpu.run_trace(&mut bus, cpu.ticks + 18, &mut hot).unwrap();
    assert_eq!(cpu.r[0], 16);

    bus.mapping = 0;
    bus.words(0x100, &[0x3f02, 0x301f, 0x60fa]);
    cpu.run_trace(&mut bus, cpu.ticks + 26, &mut hot).unwrap();
    cpu.r[SP] = 0x400;
    bus.events.clear();
    assert!(cpu.run_trace(&mut bus, end + 100, &mut hot).is_none());
    assert!(bus.events.is_empty());
}

#[test]
fn predecode_rejects_device_operands_or_stale_opcodes_without_transfers() {
    for address in [0x100, 0x401, 0x1000, 0x402] {
        let (mut cpu, mut bus) = setup(&[0x5279, 0, address, 0x60f8]);
        bus.stable = true;
        if address == 0x402 {
            cpu.pref_addr = cpu.pc;
            cpu.pref_word = 0x4e71;
        }
        bus.events.clear();
        assert!(
            cpu.run_trace(&mut bus, 1000, &mut BackEdge::default())
                .is_none()
        );
        assert!(bus.events.is_empty());
    }
}

#[test]
fn polling_slices_preserve_partial_iterations_flags_and_prefetch() {
    for program in [
        &[0x4a39, 0, 0x301, 0x67f8][..],
        &[0x4a79, 0, 0x300, 0x67f8],
        &[0xb079, 0, 0x300, 0x67f8], // CMP.W (abs.l),D0
        &[0xb079, 0, 0x302, 0x65f8], // 0 - 1 borrows; BCS
        &[0xbe79, 0, 0x302, 0x69f8], // -32768 - 1 overflows; BVS
        &[0xbe79, 0, 0x300, 0x6bf8], // CMP.W into negative D7; BMI
        &[0xbe79, 0, 0x501, 0x6bf8], // odd, volatile CMP.W must read
        &[0xb179, 0, 0x300, 0x67f8], // EOR.W D0,(abs.l) still writes
        &[0x4e71, 0x0839, 6, 0, 0x301, 0x67f4],
        &[0x4a39, 0, 0x501, 0x67f8], // volatile: every read must still occur
        &[0x4a39, 0, 0x301, 0x61f8], // BSR changes the stack
    ] {
        for end in 128..=201 {
            let (mut cpu, mut bus) = setup(program);
            let (mut slow, mut traced) = setup(program);
            cpu.r[7] = 0x8000;
            slow.r[7] = 0x8000;
            bus.words(0x302, &[1]);
            traced.words(0x302, &[1]);
            bus.stable = true;
            cpu.run_slice(&mut bus, end);
            slow.run_slice(&mut traced, end);
            assert_eq!(
                (cpu.ticks, cpu.pc, cpu.sr, cpu.r),
                (slow.ticks, slow.pc, slow.sr, slow.r)
            );
            assert_eq!(
                (cpu.pref_addr, cpu.pref_word),
                (slow.pref_addr, slow.pref_word)
            );
            assert_eq!(bus.bytes, traced.bytes);
            if program.contains(&0x501) || program.contains(&0x61f8) || program.contains(&0xb179) {
                assert_eq!(bus.events, traced.events);
            } else if !cfg!(feature = "diagnostics") {
                assert!(bus.events.len() < traced.events.len());
            }
        }
    }
}

#[test]
fn displaced_polls_match_individual_steps_for_short_and_word_branches() {
    for (program, addr, data, fold) in [
        // TST.B -31(A5); BEQ.S and TST.W -32(A2); BNE.W
        ([0x4a2d, 0xffe1, 0x67fa, 0], 0x300, 0x8000, true),
        ([0x4a6a, 0xffe0, 0x6600, 0xfffa], 0x300, 0x8000, true),
        ([0x4a2d, 0xffe1, 0x6600, 0xfffa], 0x300, 0x0080, true),
        // A volatile operand or odd word still requires all transfers.
        ([0x4a2d, 0xffe1, 0x67fa, 0], 0x500, 0, false),
        ([0x4a6a, 0xffe1, 0x6700, 0xfffa], 0x300, 0, false),
    ] {
        for end in 128..=201 {
            let run = |stable| {
                let (mut cpu, mut bus) = setup(&program);
                bus.stable = stable;
                bus.words(addr, &[data]);
                cpu.r[13] = addr as u32 + 32;
                cpu.r[10] = addr as u32 + 32;
                cpu.run_slice(&mut bus, end);
                (
                    (
                        cpu.ticks,
                        cpu.pc,
                        cpu.sr,
                        cpu.r,
                        cpu.pref_addr,
                        cpu.pref_word,
                    ),
                    bus.events,
                )
            };
            let (actual, events) = run(true);
            let (expected, full) = run(false);
            assert_eq!(actual, expected);
            if fold && !cfg!(feature = "diagnostics") {
                assert!(events.len() < full.len());
            } else {
                assert_eq!(events, full);
            }
        }
    }
}

#[test]
fn indexed_modes_use_extension_pc_and_ignore_scale_bits() {
    // LEA (-3,PC,D2.W),A0; LEA (-1,A0,A1.L),A2. Do not align LEA targets.
    let (mut cpu, mut bus) = setup(&[0x41fb, 0x27fd, 0x45f0, 0x98ff]);
    cpu.r[2] = 0x1234_fffe;
    cpu.r[9] = 0x10002;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], cpu.pc), (0xfd, 0x104));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[10], cpu.pc), (0x100fe, 0x108));
    assert_eq!(
        bus.events,
        [
            (0, Read16(0x100)),
            (0, Read16(0x102)),
            (0, Read16(0x104)),
            (12, Read16(0x106)),
            (12, Read16(0x108)),
        ]
    );
}

#[test]
fn pc_relative_data_keeps_odd_addresses() {
    for (opcode, access, value) in [
        (0x103a, Read8(0x301), 0x34),
        (0x303a, Read16(0x301), 0x3400),
    ] {
        // MOVE.B/W ($1ff,PC),D0
        let (mut cpu, mut bus) = setup(&[opcode, 0x1ff]);
        bus.words(0x300, &[0x1234]);
        bus.events.clear();
        cpu.step(&mut bus);
        assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (value, 0x104, 12));
        assert_eq!(
            bus.events,
            [Read16(0x100), Read16(0x102), Read16(0x104), access].map(|event| (0, event))
        );
    }
}

#[test]
fn byte_stack_updates_stride_two_but_transfer_one_byte() {
    // MOVE.B -(A7),(A0)+; NOT.B (A7)+
    let (mut cpu, mut bus) = setup(&[0x10e7, 0x461f]);
    cpu.r[8] = 0x301;
    bus.words(0x7fe, &[0x5a11]);
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[SP], cpu.r[8]), (0x7fe, 0x302));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[SP], bus.word(0x7fe)), (0x800, 0xa511));
    assert_eq!(
        bus.events,
        [
            (0, Read16(0x100)),
            (0, Read16(0x102)),
            (0, Read8(0x7fe)),
            (0, Write8(0x301, 0x5a)),
            (14, Read16(0x104)),
            (14, Read8(0x7fe)),
            (14, Write8(0x7fe, 0xa5)),
        ]
    );
}

#[test]
fn move_reads_source_before_consuming_destination_extension() {
    let (mut cpu, mut bus) = setup(&[0x3358, 0xfffe]); // MOVE.W (A0)+,(-2,A1)
    cpu.r[8] = 0x301;
    cpu.r[9] = 0x403;
    bus.words(0x301, &[0x1234]);
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], cpu.pc, cpu.ticks), (0x303, 0x104, 16));
    assert_eq!(
        bus.events,
        [
            Read16(0x100),
            Read16(0x102),
            Read16(0x301),
            Read16(0x104),
            Write16(0x401, 0x1234)
        ]
        .map(|event| (0, event))
    );
}

#[test]
fn movem_predecrement_writes_old_base_then_commits_final_address() {
    // MOVEM.L D0/A0,-(A0): reversed mask, low word first for each register.
    let (mut cpu, mut bus) = setup(&[0x48e0, 0x8080]);
    cpu.r[8] = 0x308;
    cpu.r[0] = 0x1234_5678;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], cpu.ticks), (0x300, 24));
    assert_eq!(
        bus.events,
        [
            Read16(0x100),
            Read16(0x102),
            Read16(0x104),
            Write16(0x306, 0x308),
            Write16(0x304, 0),
            Write16(0x302, 0x5678),
            Write16(0x300, 0x1234)
        ]
        .map(|event| (0, event))
    );
}

#[test]
fn movem_pc_relative_reads_only_listed_operands() {
    let (mut cpu, mut bus) = setup(&[0x4cba, 1, 5]);
    bus.words(0x109, &[0x8123]);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[0], 0xffff8123);
    assert_eq!((cpu.pc, cpu.stack()), (0x106, 0x800));
    assert_eq!(bus.events.last(), Some(&(0, Read16(0x109))));
}

#[test]
fn stop_unmasks_pending_irq_before_charging_instruction_and_rte_returns() {
    let (mut cpu, mut bus) = setup(&[0x4e72, 0x2000, 0x7001]);
    bus.words(30 * 4, &[0, 0x300]);
    bus.words(0x300, &[0x4e73]);
    bus.level = 6;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.sr, bus.level), (0x300, 0x2600, 0));
    assert_eq!(cpu.ticks, 5);
    assert_eq!((bus.word(0x7fa), bus.word(0x7fe)), (0x2000, 0x104));
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.sr, cpu.r[SP]), (0x104, 0x2000, 0x800));
    cpu.step(&mut bus);
    assert_eq!(cpu.r[0], 1);
}

#[test]
fn stop_spends_the_rest_of_the_board_slice_before_charging_its_base_cost() {
    let (mut cpu, mut bus) = setup(&[0x4e72, 0x2000]);
    cpu.run_slice(&mut bus, 300);
    assert_eq!((cpu.pc, cpu.ticks), (0x104, 304));
    bus.events.clear();
    cpu.run_slice(&mut bus, 600);
    assert_eq!(cpu.ticks, 600);
    assert!(bus.events.is_empty());
}

#[test]
fn stopped_user_waits_for_unmasked_irq_then_returns_on_the_user_stack() {
    let (mut cpu, mut bus) = setup(&[0x4e72, 0x0410, 0x7007]);
    cpu.other_sp = 0x600;
    bus.words(15 * 4, &[0, 0x300]); // uninitialized autovector
    bus.words(0x300, &[0x4e73]);
    bus.level = 4;
    cpu.step(&mut bus);
    assert!(cpu.stopped);
    assert_eq!((cpu.pc, cpu.r[SP], cpu.other_sp), (0x104, 0x600, 0x800));
    bus.events.clear();
    cpu.step(&mut bus);
    assert!(bus.events.is_empty());
    assert_eq!((cpu.ticks, bus.level), (6, 4));
    bus.level = 6;
    cpu.step(&mut bus);
    assert!(!cpu.stopped);
    assert_eq!(cpu.ticks, 70);
    let at = 6;
    assert_eq!(
        bus.events,
        [
            (at, Read16(120)),
            (at, Read16(122)),
            (at, Read16(60)),
            (at, Read16(62)),
            (at, Write16(0x7fc, 0)),
            (at, Write16(0x7fe, 0x104)),
            (at, Write16(0x7fa, 0x0410)),
            (50, Read16(0x300)),
            (50, Read16(0x302)),
            (50, Read16(0x7fa)),
            (50, Read16(0x7fc)),
            (50, Read16(0x7fe)),
        ]
    );
    assert_eq!(
        (cpu.pc, cpu.sr, cpu.r[SP], cpu.other_sp),
        (0x104, 0x0410, 0x600, 0x800)
    );
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.ticks), (7, 74));
}

#[test]
fn reset_prefetch_and_checkpoint_preserve_next_bus_access() {
    let (mut cpu, mut bus) = setup(&[0x7001, 0x5280, 0x4e71]); // MOVEQ; ADDQ.L; NOP
    assert_eq!(
        (cpu.pc, cpu.r[SP], cpu.sr, cpu.ticks),
        (0x100, 0x800, 0x2704, 0)
    );
    assert_eq!(bus.events, [0, 2, 4, 6, 8].map(|addr| (0, Read16(addr))));
    cpu.step(&mut bus);
    bus.words(0x102, &[0x70ff]); // The second opcode was already prefetched.
    let mut state = [0; M68k::SIZE];
    retroflux_state::encode(&cpu, &mut state).unwrap();
    let mut restored: M68k = retroflux_state::decode(&state).unwrap();
    let mut other = bus.clone();
    cpu.step(&mut bus);
    restored.step(&mut other);
    assert_eq!((restored.r[0], restored.ticks), (2, 12));
    assert_eq!(bus.events, other.events);
    assert_eq!(bus.events.last(), Some(&(4, Read16(0x104))));
    *state.last_mut().unwrap() = 8;
    assert!(retroflux_state::decode::<M68k>(&state).is_err());
}

#[test]
fn move_long_predecrement_wraps_bus_without_waits() {
    let (mut cpu, mut bus) = setup(&[0x2100]); // MOVE.L D0,-(A0)
    cpu.r[0] = 0x12345678;
    cpu.r[8] = 2;
    cpu.ticks = 128;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!(cpu.r[8], 0xffff_fffe);
    let at = 128;
    assert_eq!(
        bus.events,
        [
            (128, Read16(0x100)),
            (128, Read16(0x102)),
            (at, Write16(0, 0x5678)),
            (at, Write16(0xff_fffe, 0x1234))
        ]
    );
    assert_eq!(cpu.ticks, at + 12);
}

#[test]
fn privilege_violation_switches_stack_and_restarts_faulting_instruction() {
    let (mut cpu, mut bus) = setup(&[0x46fc, 0x0001, 0x4e70]); // Enter user mode; RESET
    bus.words(8 * 4, &[0, 0x600]);
    cpu.other_sp = 0x566;
    cpu.step(&mut bus);
    assert_eq!(cpu.r[SP], 0x566);
    let before = cpu.ticks;
    cpu.step(&mut bus);
    assert_eq!(cpu.ticks - before, 34);
    assert_eq!(
        (cpu.pc, cpu.sr, cpu.r[SP], cpu.other_sp),
        (0x600, 0x2001, 0x7fa, 0x566)
    );
    assert_eq!((bus.word(0x7fa), bus.word(0x7fe)), (1, 0x104));
}

// Use mathematical ranges, not the toolkit's bitwise overflow predicates.
fn expected_extend(mask: u32, direction: i64, dst: u32, src: u32, sr: u16) -> (u32, u16) {
    let sign = i64::from(mask / 2 + 1);
    let signed = |v: u32| (i64::from(v) ^ sign) - sign;
    let x = i64::from(sr & X != 0);
    let wide = i64::from(dst) + direction * (i64::from(src) + x);
    let sum = signed(dst) + direction * (signed(src) + x);
    let result = wide as u32 & mask;
    let mut expected = sr & !CCR;
    if !(0..=i64::from(mask)).contains(&wide) {
        expected |= X | C;
    }
    if !(-sign..sign).contains(&sum) {
        expected |= V;
    }
    if signed(result) < 0 {
        expected |= N;
    }
    if result == 0 {
        expected |= sr & Z;
    }
    (result, expected)
}

#[test]
fn byte_extend_matches_unsigned_and_signed_ranges() {
    use alu::Arithmetic::{AddX, SubX};
    let mut cpu = M68k::default();
    for (dst, src, x) in retroflux_cpu::byte_cases([false, true]) {
        let (dst, src) = (dst.into(), src.into());
        for (op, direction) in [(AddX, 1), (SubX, -1)] {
            cpu.sr = S | Z | if x { X } else { 0 };
            let expected = expected_extend(255, direction, dst, src, cpu.sr);
            let result = cpu.arithmetic(op, Byte, dst, src);
            assert_eq!((result, cpu.sr), expected, "{dst} {direction} {src} X={x}");
        }
    }
}

#[test]
fn extend_matches_word_and_long_register_instructions() {
    use retroflux_cpu::operand_cases;

    // ADDX/SUBX D0,D7.
    fn check<T>(values: [T; 6], mask: u32, add: u16, sub: u16, cycles: u64)
    where
        T: Copy + Into<u32>,
    {
        for (opcode, direction) in [(add, 1), (sub, -1)] {
            for (dst, src, flags) in operand_cases(values, [0, X, Z, X | Z]) {
                let before = 0x2700 | flags | C | V | N;
                let (dst, src) = (dst.into(), src.into());
                let (result, sr) = expected_extend(mask, direction, dst, src, before);
                let (mut cpu, mut bus) = setup(&[opcode]);
                let upper = 0xa5a5_0000 & !mask;
                cpu.r[7] = upper | dst;
                cpu.r[0] = src;
                cpu.sr = before;
                bus.events.clear();
                cpu.step(&mut bus);
                assert_eq!(
                    (cpu.r[7], cpu.r[0], cpu.sr, cpu.pc, cpu.ticks),
                    (upper | result, src, sr, 0x102, cycles),
                    "{opcode:04x}: D7={dst:08x} D0={src:08x} sr={before:04x} bus={:?}",
                    bus.events
                );
                assert_eq!(
                    bus.events,
                    [(0, Read16(0x100)), (0, Read16(0x102))],
                    "{opcode:04x}: D7={dst:08x} D0={src:08x} sr={before:04x}"
                );
            }
        }
    }
    check(
        [0u16, 1, 0x7fff, 0x8000, 0xfffe, 0xffff],
        0xffff,
        0xdf40,
        0x9f40,
        4,
    );
    check(
        [0u32, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_fffe, u32::MAX],
        u32::MAX,
        0xdf80,
        0x9f80,
        8,
    );
}

#[test]
fn carry_borrow_and_compare_at_each_width() {
    use alu::Arithmetic::*;
    let mut cpu = M68k::default();
    for (size, sign, max) in [
        (Byte, 0x80, 255),
        (Word, 0x8000, 65535),
        (Long, 0x8000_0000, u32::MAX),
    ] {
        for (op, dst, src, before, value, flags) in [
            (Add, sign, sign, X, 0, X | Z | V | C),
            (AddX, 0, max, X, 0, X | C),
            (Sub, sign, 1, X, sign - 1, V),
            (SubX, max, max, X | Z, max, X | N | C),
            (Compare, 0, 1, 0, max, N | C),
            (Compare, sign, sign, X, 0, X | Z),
        ] {
            cpu.sr = S | before;
            let result = cpu.arithmetic(op, size, dst, src);
            assert_eq!((result, cpu.sr), (value, S | flags));
        }
    }
}

#[test]
fn valid_packed_decimal_matches_base_100() {
    fn packed(value: i32) -> u32 {
        ((value / 10) * 16 + value % 10) as u32
    }
    let mut cpu = M68k::default();
    for dst in 0..100 {
        for src in 0..100 {
            for x in [0, 1] {
                for (add, total) in [(true, dst + src + x), (false, dst - src - x)] {
                    cpu.sr = Z | if x == 1 { X } else { 0 };
                    let value = cpu.decimal(add, packed(dst), packed(src));
                    let expected = packed(total.rem_euclid(100));
                    assert_eq!(value, expected);
                    assert_eq!(cpu.sr & Z != 0, expected == 0);
                    let carry = !(0..100).contains(&total);
                    assert_eq!(cpu.sr & (X | C), if carry { X | C } else { 0 });
                }
            }
        }
    }
}

#[test]
fn packed_decimal_corrections_and_gx_undefined_flags() {
    let mut cpu = M68k::default();
    for (add, dst, src, before, value, flags) in [
        (true, 0x79, 0, X, 0x80, N | V),
        (true, 0x99, 0x99, X, 0x99, N | X | C | V),
        (false, 0, 0, X, 0x99, X | N | C),
        (false, 0x80, 1, 0, 0x79, 0),
        (false, 0x10, 9, X, 0, 0),
        // Invalid digits: correction alone can borrow without a binary byte borrow.
        (false, 0x10, 0x0f, 0, 0xfb, X | N | C),
        (false, 0, 0x21, 0, 0x79, X | C | V),
    ] {
        cpu.sr = S | before;
        let result = cpu.decimal(add, dst, src);
        assert_eq!((result, cpu.sr), (value, S | flags), "{dst:x} {src:x}");
    }
}

#[test]
fn decimal_extend_and_sticky_zero_across_registers() {
    let (mut cpu, mut bus) = setup(&[0xc101, 0xc503, 0xc905]); // ABCD D1,D0; D3,D2; D5,D4
    cpu.r[0] = 0xff00_0099;
    cpu.r[1] = 1;
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.sr & CCR), (0xff00_0000, X | C | Z));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[2], cpu.sr & CCR), (1, 0));
    cpu.step(&mut bus);
    assert_eq!(cpu.sr & Z, 0);
}

#[test]
fn division_overflow_and_zero_divisor_keep_destination() {
    let (mut cpu, mut bus) = setup(&[0x80c1, 0x80c2]); // DIVU.W D1,D0; D2,D0
    cpu.r[0] = 0x10000;
    cpu.r[1] = 1;
    bus.words(20, &[0, 0x400]);
    cpu.step(&mut bus);
    assert_eq!((cpu.sr & CCR, cpu.ticks), (V | Z, 140));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (0x10000, 0x400, 318));
    assert_eq!(bus.word(0x7fe), 0x104);
}

#[test]
fn odd_pc_and_odd_stack_are_forwarded_to_the_board() {
    let (mut cpu, mut bus) = setup(&[0x4e75]);
    cpu.r[SP] = 0x701;
    bus.words(0x701, &[0, 0x303]);
    bus.words(0x303, &[0x7005]);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.stack(), cpu.pc()), (5, 0x705, 0x305));
}

#[test]
fn base_cycles_and_illegal_encodings_match_fbneo() {
    // FNV-1a per line from the pinned 68000 opcode costs, normalized to
    // 255 for unsupported/illegal encodings and 4 for line-F exceptions.
    let expected = [
        0x9899e716c9ea2799,
        0x7c5f9f514a8b3e7d,
        0x87ff2dc00d718cdd,
        0x2e362fbb17aaddf5,
        0xff64e9b21fd292b6,
        0x69a62da6703c51c5,
        0x65a6b11f7cb89b25,
        0x723e23cdbcb5cb25,
        0x93394ad6ee18c675,
        0x48db6bfad51eee25,
        0x215646dc29a3a325,
        0xf20ed91eeddc5a75,
        0xfdba8e567d043505,
        0x48db6bfad51eee25,
        0xa1130720d6928a35,
        0x9fb28cb3aa176d5e,
    ];
    for (line, digest) in expected.into_iter().enumerate() {
        let mut hash = 0xcbf29ce484222325_u64;
        for low in 0..4096 {
            let op = (line as u16) << 12 | low;
            hash ^= u64::from(timing::cycles(op).unwrap_or(255));
            hash = hash.wrapping_mul(0x100000001b3);
        }
        assert_eq!(hash, digest, "line {line:x}");
    }
}

#[test]
fn extension_fetches_stop_at_branch_privilege_and_illegal_boundaries() {
    for (op, pc, cycles) in [
        (0x6600, 0x104, 12), // BNE.W not taken (Z set)
        (0x6000, 0x108, 10), // BRA.W from extension address
        (0x60ff, 0x101, 10), // -1, not a long extension on 68000
        (0x007c, 0x500, 34), // ORI to SR in user mode
        (0x00bc, 0x400, 34), // invalid long immediate destination
        (0x35c0, 0x400, 34), // MOVE.W D0,(d16,PC) rejected by the high-bit group
        (0x37c0, 0x400, 34), // MOVE.W D0,(d8,PC,Xn)
        (0x423a, 0x400, 34), // CLR.B cannot write (d16,PC)
        (0x427b, 0x400, 34), // CLR.W cannot write (d8,PC,Xn)
        (0x42fa, 0x400, 34), // reserved size, not CLR.B
        (0x50fa, 0x400, 34), // not ST (d16,PC); TRAPT requires 68020
        (0xe0fb, 0x400, 34), // ASR.W (d8,PC,Xn)
        (0xd13a, 0x400, 34), // ADD.B D0,(d16,PC)
        (0x08fb, 0x400, 34), // BSET #n,(d8,PC,Xn)
        (0x4e74, 0x400, 34), // RTD requires 68010
        (0x7100, 0x400, 34), // reserved MOVEQ bit
    ] {
        let (mut cpu, mut bus) = setup(&[op, 6, 0]);
        cpu.sr = Z;
        cpu.other_sp = 0x800;
        bus.words(16, &[0, 0x400]);
        bus.words(32, &[0, 0x500]);
        bus.events.clear();
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.ticks), (pc, cycles), "{op:04x}");
        assert_eq!(
            bus.events.contains(&(0, Read16(0x104))),
            op == 0x6000,
            "{op:04x}"
        );
    }
}

#[test]
fn move_consumes_both_long_extensions_before_writing() {
    // Overwrite the next opcode; its old value must already be prefetched.
    let (mut cpu, mut bus) = setup(&[0x23fc, 0x8123, 0x4567, 0, 0x10a, 0x70ff]);
    bus.events.clear();
    cpu.step(&mut bus);
    let at = 0;
    assert_eq!(
        bus.events,
        [
            Read16(0x100),
            Read16(0x102),
            Read16(0x104),
            Read16(0x106),
            Read16(0x108),
            Read16(0x10a),
            Write16(0x10a, 0x8123),
            Write16(0x10c, 0x4567)
        ]
        .map(|event| (at, event))
    );
    assert_eq!((cpu.pc, cpu.ticks, cpu.sr & CCR), (0x10a, 28, N));
    cpu.step(&mut bus);
    assert_eq!(cpu.r[0], u32::MAX);
}

#[test]
fn movep_uses_displacement_and_spaced_bytes_not_bit_operands() {
    let (mut cpu, mut bus) = setup(&[0x05cb, 0xfffd, 0x074b, 0xfffd]); // D2 -> d16(A3) -> D3
    cpu.r[2] = 0x12345678;
    cpu.r[11] = 0x304;
    bus.events.clear();
    cpu.step(&mut bus);
    let at = 0;
    assert_eq!(
        bus.events,
        [
            Read16(0x100),
            Read16(0x102),
            Read16(0x104),
            Write8(0x301, 0x12),
            Write8(0x303, 0x34),
            Write8(0x305, 0x56),
            Write8(0x307, 0x78)
        ]
        .map(|event| (at, event))
    );
    cpu.step(&mut bus);
    assert_eq!((cpu.r[3], cpu.pc, cpu.ticks), (0x12345678, 0x108, 48));
}

#[test]
fn paired_modes_sequence_both_updates_on_the_same_register() {
    // ADDX.W -(A0),-(A0); CMPM.W (A0)+,(A0)+
    let (mut cpu, mut bus) = setup(&[0xd148, 0xb148]);
    cpu.r[8] = 0x304;
    bus.words(0x300, &[2, 3]);
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], bus.word(0x300)), (0x300, 5));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], cpu.sr & CCR), (0x304, N | C));
    assert_eq!(
        bus.events,
        [
            (0, Read16(0x100)),
            (0, Read16(0x102)),
            (0, Read16(0x302)),
            (0, Read16(0x300)),
            (0, Write16(0x300, 5)),
            (18, Read16(0x104)),
            (18, Read16(0x300)),
            (18, Read16(0x302))
        ]
    );
}

#[test]
fn divs_minimum_by_minus_one_uses_the_pinned_zero_result() {
    // FBNeo 88e7f4a5 m68k_in.c:4489 explicitly bypasses ordinary overflow.
    let (mut cpu, mut bus) = setup(&[0x81fc, 0xffff]); // DIVS.W #-1,D0
    cpu.r[0] = 0x8000_0000;
    cpu.sr = S | X | N | V | C;
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.sr), (0, S | X | Z));
}

#[test]
fn bit_index_wraps_at_register_or_memory_width_and_tests_old_value() {
    // BSET D1,D0; BCHG D1,(A0)+; BTST #31,D0
    let (mut cpu, mut bus) = setup(&[0x03c0, 0x0358, 0x0800, 31]);
    cpu.r[1] = 63;
    cpu.r[8] = 0x300;
    bus.bytes[0x300] = 0x81;
    let preserved = S | X | N | V | C;
    cpu.sr = preserved;
    let start = cpu.ticks;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.sr), (0x8000_0000, preserved | Z));
    assert_eq!(cpu.ticks - start, 8);
    let at = cpu.ticks;
    assert_eq!(
        bus.events.as_slice(),
        &[(start, Read16(0x100)), (start, Read16(0x102))]
    );
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[8], cpu.sr), (0x301, preserved));
    assert_eq!(
        bus.events,
        [Read16(0x104), Read8(0x300), Write8(0x300, 1)].map(|event| (at, event))
    );
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.sr), (0x8000_0000, preserved));
}

#[test]
fn dynamic_shifts_distinguish_zero_count_from_full_turns() {
    // D1 supplies the count, D0 the operand. Check X independently of C.
    for (op, count, input, before, value, flags) in [
        (0xe320, 0, 0x81, X | C | V, 0x81, N | X), // ASL.B
        (0xe320, 2, 0x40, 0, 0, Z | V | X | C),
        (0xe320, 8, 0x01, 0, 0, Z | V | X | C),
        (0xe320, 9, 0xff, 0, 0, Z | V),
        (0xe260, 63, 0x1234_8000, 0, 0x1234_ffff, N | X | C), // ASR.W
        (0xe2a8, 32, 0x8000_0000, 0, 0, Z | X | C),           // LSR.L
        (0xe3a8, 33, 1, X, 0, Z),                             // LSL.L
        (0xe230, 1, 0x02, X, 0x81, N),                        // ROXR.B
        (0xe230, 64, 0, X, 0, Z | X | C),
        (0xe330, 9, 0x80, X, 0x80, N | X | C),      // ROXL.B
        (0xe2b0, 33, 1, X, 1, X | C),               // ROXR.L
        (0xe3b0, 34, 0x8000_0000, 0, 0, Z | X | C), // ROXL.L
        (0xe238, 8, 0x80, 0, 0x80, N | C),          // ROR.B
        (0xe378, 17, 0x8000, 0, 1, C),              // ROL.W
        (0xe3b8, 0, 1, X | C, 1, X),                // ROL.L
    ] {
        let (mut cpu, mut bus) = setup(&[op]);
        cpu.r[0] = input;
        cpu.r[1] = count;
        cpu.sr = S | before;
        let start = cpu.ticks;
        cpu.step(&mut bus);
        // Timing uses the original six-bit count, not the reduced turn count.
        let base = if op & 0x80 == 0 { 6 } else { 8 };
        assert_eq!(cpu.ticks - start, u64::from(base + 2 * (count & 63)));
        assert_eq!(
            (cpu.r[0], cpu.sr),
            (value, S | flags),
            "{op:04x} count={count}"
        );
    }
}

#[test]
fn shift_count_and_width_depend_on_register_or_memory_form() {
    // LSR.L #8,D1; ASR.W (A0)
    let (mut cpu, mut bus) = setup(&[0xe089, 0xe0d0]);
    cpu.r[1] = 0x81123456;
    cpu.r[8] = 0x300;
    bus.words(0x300, &[0x8001]);
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.r[1], cpu.ticks), (0x811234, 24));
    assert_eq!(
        bus.events.as_slice(),
        &[(0, Read16(0x100)), (0, Read16(0x102))]
    );
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!(
        bus.events,
        [Read16(0x104), Read16(0x300), Write16(0x300, 0xc000)].map(|event| (24, event))
    );
    assert_eq!((cpu.sr & CCR, cpu.ticks), (X | C | N, 36));
}

#[test]
fn every_encoding_executes_or_vectors_and_advances_time() {
    let (_, mut bus) = setup(&[]);
    for op in 0..=u16::MAX {
        bus.words(0x100, &[op, 0, 0, 0, 0]);
        bus.events.clear();
        let mut cpu = M68k {
            pc: 0x100,
            sr: S,
            ..M68k::default()
        };
        cpu.r[SP] = 0x800;
        cpu.step(&mut bus);
        // Only illegal instructions fetch vector 4 after stacking a frame.
        assert_eq!(
            bus.events.ends_with(&[(0, Read16(16)), (0, Read16(18))]),
            timing::cycles(op).is_none(),
            "{op:04x}: pc={:08x} sr={:04x} bus={:?}",
            cpu.pc,
            cpu.sr,
            bus.events
        );
        assert!(
            cpu.ticks >= 4 && cpu.ticks <= 208,
            "{op:04x}: ticks={} pc={:08x} sr={:04x} bus={:?}",
            cpu.ticks,
            cpu.pc,
            cpu.sr,
            bus.events
        );
    }
}

#[test]
fn interrupt_enabled_by_word_move_preempts_next_instruction() {
    let (mut cpu, mut bus) = setup(&[0x3080, 0x7001]);
    cpu.r[8] = 0x400;
    cpu.set_sr(S);
    bus.irq_on_write = Some((0x400, 4));
    bus.words(28 * 4, &[0, 0x500]);
    bus.words(0x500, &[0x4e71]);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x7fe), 0x102);
    assert_eq!((cpu.r[0], cpu.pc(), bus.level), (0, 0x502, 0));
    assert_eq!(cpu.ticks, 56);
}

#[test]
fn level_seven_edge_overrides_mask_once_even_across_a_checkpoint() {
    let (mut cpu, mut bus) = setup(&[0x7001]);
    bus.level = 7;
    bus.hold_irq = true;
    bus.words(31 * 4, &[0, 0x500]);
    bus.words(0x500, &[0x4e71]);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.ticks, bus.word(0x7fe)), (0x502, 48, 0x100));
    let mut state = [0; M68k::SIZE];
    retroflux_state::encode(&cpu, &mut state).unwrap();
    let mut restored: M68k = retroflux_state::decode(&state).unwrap();
    bus.acknowledged = None;
    restored.step(&mut bus);
    assert_eq!((bus.acknowledged, restored.stack()), (None, 0x7fa));
}

#[test]
fn conditional_instructions_agree_on_all_flag_combinations() {
    for flags in 0..=15 {
        let (n, z, v, c) = (
            flags & N != 0,
            flags & Z != 0,
            flags & V != 0,
            flags & C != 0,
        );
        let conditions = [
            true,
            false,
            !c && !z,
            c || z,
            !c,
            c,
            !z,
            z,
            !v,
            v,
            !n,
            n,
            n == v,
            n != v,
            !z && n == v,
            z || n != v,
        ];
        for (cc, yes) in conditions.into_iter().enumerate() {
            let field = (cc as u16) << 8;
            let (mut cpu, mut bus) = setup(&[0x50c8 | field, 6, 0x7001]);
            cpu.sr = S | X | flags;
            cpu.r[0] = 2;
            bus.events.clear();
            cpu.step(&mut bus);
            let expected = if yes { (0x104, 2, 12) } else { (0x108, 1, 10) };
            assert_eq!(
                (cpu.pc, cpu.r[0], cpu.ticks),
                expected,
                "DB{cc:x} flags={flags:x}"
            );
            assert_eq!(bus.events.contains(&(0, Read16(0x104))), !yes);
            assert_eq!(cpu.sr, S | X | flags);

            let (mut cpu, mut bus) = setup(&[0x50c0 | field]); // Scc D0
            cpu.sr = S | X | flags;
            cpu.r[0] = 0x1234_5678;
            cpu.step(&mut bus);
            let cycles = if yes { 6 } else { 4 };
            let result = if yes { 0x1234_56ff } else { 0x1234_5600 };
            assert_eq!(
                (cpu.r[0], cpu.sr, cpu.ticks),
                (result, S | X | flags, cycles),
                "S{cc:x} flags={flags:x}"
            );

            if cc != 1 {
                // BSR replaces BF.
                let (mut cpu, mut bus) = setup(&[0x6004 | field, 0x7001, 0, 0x7002]);
                cpu.sr = S | X | flags;
                cpu.step(&mut bus);
                assert_eq!(cpu.sr, S | X | flags);
                cpu.step(&mut bus);
                let expected = if yes { (2, 14) } else { (1, 12) };
                assert_eq!((cpu.r[0], cpu.ticks), expected, "B{cc:x} flags={flags:x}");
            }
        }
    }
}

#[test]
fn word_bsr_stacks_after_extension_and_rts_refetches_the_return_target() {
    let (mut cpu, mut bus) = setup(&[0x6100, 6, 0x7001, 0, 0x4e75]);
    bus.events.clear();
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.r[SP], cpu.ticks), (0x104, 0x800, 34));
    cpu.step(&mut bus);
    assert_eq!(cpu.r[0], 1);
    assert_eq!(
        bus.events,
        [
            (0, Read16(0x100)),
            (0, Read16(0x102)),
            (0, Read16(0x104)),
            (0, Write16(0x7fc, 0)),
            (0, Write16(0x7fe, 0x104)),
            (18, Read16(0x108)),
            (18, Read16(0x10a)),
            (18, Read16(0x7fc)),
            (18, Read16(0x7fe)),
            (34, Read16(0x104)),
            (34, Read16(0x106)),
        ]
    );
}

#[test]
fn dbra_uses_extension_address_and_expires_on_minus_one() {
    let (mut cpu, mut bus) = setup(&[0x51c8, 0xfffe]);
    cpu.r[0] = 0x1234_0001;
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (0x1234_0000, 0x100, 10));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.pc, cpu.ticks), (0x1234_ffff, 0x104, 24));
}

#[test]
fn check_and_overflow_traps_resume_after_the_complete_instruction() {
    for (program, vector, return_pc, cost) in [
        ([0x41bc, 3, 0x7201], 6, 0x104, 54), // CHK #3,D0: base 14 + 40
        ([0x4e76, 0x7201, 0], 7, 0x102, 38), // TRAPV
    ] {
        let (mut cpu, mut bus) = setup(&program);
        bus.words(vector * 4, &[0, 0x500]);
        bus.words(0x500, &[0x4e73]);
        cpu.r[0] = 4;
        cpu.sr = S | V;
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.ticks), (0x500, cost));
        assert_eq!(bus.word(0x7fe), return_pc);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, u32::from(return_pc));
        cpu.step(&mut bus);
        assert_eq!(cpu.r[1], 1);
    }
}

#[test]
fn trap_and_illegal_stack_different_return_addresses() {
    for (opcode, vector, pc, cost) in [
        (0x4e4f, 47, 0x102, 38),
        (0x4afc, 4, 0x100, 34),
        (0xa111, 10, 0x100, 4),
        (0xf222, 11, 0x100, 4),
    ] {
        let (mut cpu, mut bus) = setup(&[opcode]);
        bus.words(vector * 4, &[0, 0x500]);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.ticks, bus.word(0x7fe)), (0x500, cost, pc));
    }
}

// tools/cpu-trace/run.py::program, with the one-cycle calls from fb.c.
#[test]
fn generated_main_cpu_trace() {
    let (mut cpu, mut bus) = setup(&[
        0x46fc, 0x2000, 0x7003, 0x5280, 0x31c0, 0x0400, 0x21fc, 0x1122, 0x3344, 0x0402,
    ]);
    bus.words(0, &[0, 0xf00]);
    bus.words(0x68, &[0, 0x200]);
    bus.words(0x114, &[0x4e71; 48]);
    bus.words(0x200, &[0x4e71; 8]);
    bus.events.clear();
    cpu.reset(&mut bus);
    assert_eq!(cpu.ticks, 0);
    assert_eq!(bus.events, [0, 2, 4, 6, 8].map(|addr| (0, Read16(addr))));
    for (cost, accesses) in [
        (16, vec![Read16(0x100), Read16(0x102), Read16(0x104)]),
        (4, vec![Read16(0x106)]),
        (8, vec![Read16(0x108)]),
        (12, vec![Read16(0x10a), Read16(0x10c), Write16(0x400, 4)]),
        (
            24,
            vec![
                Read16(0x10e),
                Read16(0x110),
                Read16(0x112),
                Read16(0x114),
                Write16(0x402, 0x1122),
                Write16(0x404, 0x3344),
            ],
        ),
    ] {
        let at = cpu.ticks;
        bus.events.clear();
        cpu.step(&mut bus);
        assert_eq!(cpu.ticks - at, cost);
        assert_eq!(
            bus.events,
            accesses
                .into_iter()
                .map(|access| (at, access))
                .collect::<Vec<_>>()
        );
    }
    for n in 0..39 {
        let at = cpu.ticks;
        bus.events.clear();
        cpu.step(&mut bus);
        assert_eq!(cpu.ticks - at, 4);
        assert_eq!(bus.events, [(at, Read16(0x116 + 2 * n))]);
    }
    let at = cpu.ticks;
    bus.level = 2;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.ticks - at, bus.level), (48, 0));
    assert_eq!(bus.acknowledged, Some((0, 2))); // before the vector reads
    assert_eq!(
        bus.events,
        [
            (at, Read16(0x68)),
            (at, Read16(0x6a)),
            (at, Write16(0xefc, 0)),
            (at, Write16(0xefe, 0x162)),
            (at, Write16(0xefa, 0x2000)),
            (at + 44, Read16(0x200)),
            (at + 44, Read16(0x202))
        ]
    );
    for n in 0..3 {
        let at = cpu.ticks;
        bus.events.clear();
        cpu.step(&mut bus);
        assert_eq!(cpu.ticks - at, 4);
        assert_eq!(bus.events, [(at, Read16(0x204 + 2 * n))]);
    }
}

#[test]
fn sr_write_takes_irq_before_base_charge_without_retiring_handler() {
    let (mut cpu, mut bus) = setup(&[0x46fc, 0x2000]);
    bus.words(26 * 4, &[0, 0x300]);
    bus.words(0x300, &[0x7001]);
    bus.level = 2;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!(bus.acknowledged, Some((3, 2)));
    assert_eq!((cpu.pc(), cpu.ticks, cpu.sr), (0x300, 60, 0x2200));
    assert_eq!((bus.word(0x7fa), bus.word(0x7fe)), (0x2000, 0x104));
    assert_eq!(bus.events.last(), Some(&(0, Write16(0x7fa, 0x2000))));
    cpu.step(&mut bus);
    assert_eq!((cpu.r[0], cpu.ticks), (1, 64));
}

#[test]
fn tas_writes_back_on_the_default_arcade_bus() {
    let (mut cpu, mut bus) = setup(&[0x4ad0]);
    cpu.r[8] = 0x301;
    bus.events.clear();
    cpu.step(&mut bus);
    assert_eq!((cpu.ticks, cpu.sr & CCR), (18, Z));
    assert_eq!(
        &bus.events[2..],
        &[(0, Read8(0x301)), (0, Write8(0x301, 0x80))]
    );
}

#[test]
fn soft_reset_preserves_ccr_and_time_and_prefetches_word_at_eight() {
    let (mut cpu, mut bus) = setup(&[0x70ff]);
    cpu.step(&mut bus);
    bus.words(6, &[8, 0x7007]);
    bus.events.clear();
    cpu.reset(&mut bus);
    assert_eq!(
        (cpu.pc(), cpu.stack(), cpu.sr, cpu.ticks),
        (8, 0x800, 0x2708, 4)
    );
    assert_eq!(bus.events, [0, 2, 4, 6, 8].map(|addr| (4, Read16(addr))));
    bus.words(8, &[0x7000]);
    cpu.step(&mut bus);
    assert_eq!(cpu.r[0], 7);
}

#[test]
fn self_branch_consumes_positive_budget_only() {
    let (mut cpu, mut bus) = setup(&[0x60fe]);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.ticks), (0x100, 11));
    cpu.set_sr(S);
    bus.level = 2;
    bus.words(26 * 4, &[0, 0x100]);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.ticks), (0x100, 65));
}

#[test]
fn pinned_move16_dispatch_continues_to_the_first_charged_instruction() {
    // The shared opcode table admits this 040 encoding even on the 000.
    let (mut cpu, mut bus) = setup(&[0xf620, 0x9000, 0x7003]);
    cpu.r[8] = 0x300;
    cpu.r[9] = 0x400;
    bus.words(0x300, &[1, 2, 3, 4, 5, 6, 7, 8]);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.ticks, cpu.r[0]), (0x106, 4, 3));
    assert_eq!((cpu.r[8], cpu.r[9]), (0x310, 0x410));
    assert_eq!(bus.bytes[0x300..0x310], bus.bytes[0x400..0x410]);
}

// Like a Sek data handler installed over a ROM page without MAP_FETCH.
struct Overlay(Ram);

impl Bus for Overlay {
    fn fetch8(&mut self, at: u64, addr: u32) -> u8 {
        self.0.read8(at, addr)
    }
    fn fetch16(&mut self, at: u64, addr: u32) -> u16 {
        self.0.read16(at, addr)
    }
    fn read8(&mut self, _: u64, _: u32) -> u8 {
        0xab
    }
    fn read16(&mut self, _: u64, _: u32) -> u16 {
        0xabcd
    }
    fn read32(&mut self, at: u64, addr: u32) -> u32 {
        self.0.events.push((at, Read32(addr)));
        match addr {
            0x300 => 0x1234_5678,
            0x68 => 0x500,
            _ => panic!("unexpected data read at {addr:x}"),
        }
    }
    fn write8(&mut self, at: u64, addr: u32, value: u8) {
        self.0.write8(at, addr, value);
    }
    fn write16(&mut self, at: u64, addr: u32, value: u16) {
        self.0.write16(at, addr, value);
    }
    fn write32(&mut self, at: u64, addr: u32, value: u32) {
        self.0.events.push((at, Write32(addr, value)));
    }
    fn irq(&self) -> u8 {
        self.0.level
    }
    fn acknowledge(&mut self, level: u8) {
        self.0.acknowledge(level);
    }
}

#[test]
fn reset_and_program_operands_bypass_the_data_overlay() {
    let (mut cpu, ram) = setup(&[
        0x103a, 0x01fe, // MOVE.B ($1fe,PC),D0
        0x323b, 0x4000, // MOVE.W (0,PC,D4.W),D1
        0x4cfa, 0x0004, 0x01f4, // MOVEM.L ($1f4,PC),D2
        0x3610, // MOVE.W (A0),D3
    ]);
    let mut bus = Overlay(ram);
    bus.0.words(0x300, &[0x8192, 0xa3b4]);
    cpu.reset(&mut bus);
    assert_eq!((cpu.pc, cpu.stack()), (0x100, 0x800));
    cpu.r[4] = 0x1fa;
    cpu.r[8] = 0x300;
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert_eq!(&cpu.r[..4], &[0x81, 0x8192, 0x8192_a3b4, 0xabcd]);
}

#[test]
fn irq_uses_data_long_handlers_for_vector_and_stacked_pc() {
    let (mut cpu, ram) = setup(&[]);
    let mut bus = Overlay(ram);
    bus.0.events.clear();
    bus.0.level = 2;
    bus.0.words(0x500, &[0x2010]); // MOVE.L (A0),D0
    cpu.r[8] = 0x300;
    cpu.set_sr(0x8000 | S | X | Z);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.r[0], cpu.ticks), (0x502, 0x1234_5678, 56));
    assert_eq!(
        bus.0.events,
        [
            (0, Read32(0x68)),
            (0, Write32(0x7fc, 0x100)),
            (0, Write16(0x7fa, 0xa014)),
            (44, Read16(0x500)),
            (44, Read16(0x502)),
            (44, Read32(0x300)),
        ]
    );
    assert_eq!(cpu.sr, 0x2210);
}

#[test]
fn rte_reenters_a_held_mvs_irq_until_software_acknowledges() {
    let (mut cpu, mut bus) = setup(&[0x7001]);
    bus.words(0x68, &[0, 0x500]);
    bus.words(0x500, &[0x4e73]); // RTE without writing the video acknowledge
    cpu.set_sr(S | X | C);
    bus.level = 2;
    bus.hold_irq = true;
    bus.events.clear();
    cpu.step(&mut bus);
    // Entry, then RTE polls the restored mask before charging its 20 cycles.
    assert_eq!(
        (cpu.pc, cpu.stack(), cpu.ticks),
        (0x500, 0x7fa, 44 + 44 + 20)
    );
    assert_eq!(bus.acknowledged, Some((10, 2)));
    assert_eq!((bus.word(0x7fa), bus.word(0x7fe)), (S | X | C, 0x100));
    bus.level = 0;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.stack(), cpu.ticks), (0x100, 0x800, 128));
    assert_eq!(cpu.sr, S | X | C);
}

#[test]
fn restore_rejects_reserved_status_bits_and_impossible_interrupt_levels() {
    for (sr, level) in [(0x2700, 7), (0x4000, 0), (0x2720, 0), (0x2700, 8)] {
        let (mut cpu, _) = setup(&[]);
        cpu.sr = sr;
        cpu.irq_level = level;
        let mut bytes = vec![0; M68k::SIZE];
        cpu.encode(&mut Writer::new(&mut bytes)).unwrap();
        let decoded = M68k::decode(&mut Reader::new(&bytes));
        assert_eq!(decoded.is_ok(), (sr, level) == (0x2700, 7));
    }
}

#[test]
fn specialized_forms_match_the_ordinary_decoder() {
    // Mixed values, both flag polarities, odd and wrapping addresses.
    let registers: [[u32; 16]; 3] = [
        std::array::from_fn(|i| 0x0123_4567_u32.wrapping_mul(2 * i as u32 + 1)),
        std::array::from_fn(|i| {
            if i < 8 {
                i as u32
            } else {
                0x400 + 0x31 * i as u32
            }
        }),
        std::array::from_fn(|i| if i % 2 == 0 { u32::MAX } else { 0x8000_8000 }),
    ];
    let (_, mut clean) = setup(&[]);
    clean.bytes.push(0); // the second half of an odd word at the very end
    for (i, byte) in clean.bytes.iter_mut().enumerate() {
        *byte = ((i * 37) >> 3) as u8;
    }
    let run = |op: u16, r: [u32; 16], sr: u16, common: bool| {
        let mut bus = clean.clone();
        bus.words(0x102, &[0x8421, 0x0604, 0x7ffe]);
        let mut cpu = M68k {
            pc: 0x102,
            r,
            sr,
            ticks: 1000,
            ..M68k::default()
        };
        let (base, end) = (timing::cycles(op).unwrap(), 1200);
        let hot = &mut BackEdge::default();
        let result = if common {
            cpu.execute_common(&mut bus, op, base, end, hot)
        } else {
            cpu.execute(&mut bus, op, base, end, hot)
        };
        let mut state = [0; M68k::SIZE];
        Writer::new(&mut state).write(&cpu).unwrap();
        (format!("{result:?}"), state, bus.events, bus.bytes)
    };
    for op in (0..=u16::MAX).filter(|&op| timing::cycles(op).is_some()) {
        let r = registers[usize::from(op ^ (op >> 5)) % 3];
        for sr in [S, S | CCR] {
            assert!(run(op, r, sr, true) == run(op, r, sr, false), "{op:04x}");
        }
    }
}
