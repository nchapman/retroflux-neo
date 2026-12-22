//! Changed for Retroflux Neo (MVS) from retroflux-genesis 4713de3f1a4f70e5087cd4d49ed01344845599e6.
//! Juergen Buchmueller (Portable Z80), Eke-Eke (Genesis Plus GX); see z80.rs for terms.
//! Timing and execution reference: FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab, src/cpu/z80 and z80_intf.cpp.
//! Rust regression tests for Genesis Plus GX core/z80/z80.c at
//! 51348f65738b0c75f4b8b4488fbc67645e3769af (Juergen Buchmueller, Eke-Eke).
//! See ../../z80.rs for the non-commercial freeware notice and GX terms.

use crate::z80::*;
use Event::*;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Read(u64, u16, u8),
    Write(u64, u16, u8),
    Input(u64, u16, u8),
    Output(u64, u16, u8),
}

struct TestBus<'a> {
    origin: u16,
    code: &'a [u8],
    events: Vec<Event>,
    irq: bool,
    input: u8,
}

impl<'a> TestBus<'a> {
    fn new(origin: u16, code: &'a [u8]) -> Self {
        Self {
            origin,
            code,
            events: vec![],
            irq: false,
            input: 0x81,
        }
    }

    fn memory(&self, addr: u16) -> u8 {
        for event in self.events.iter().rev() {
            if let Write(_, a, value) = *event
                && a == addr
            {
                return value;
            }
        }
        let [hi, lo] = addr.to_be_bytes();
        self.code
            .get(usize::from(addr.wrapping_sub(self.origin)))
            .copied()
            .unwrap_or(hi.rotate_left(3) ^ lo ^ 0xa5)
    }
}

impl Bus for TestBus<'_> {
    fn read(&mut self, at: u64, addr: u16) -> u8 {
        let value = self.memory(addr);
        self.events.push(Read(at, addr, value));
        value
    }

    fn write(&mut self, at: u64, addr: u16, value: u8) {
        self.events.push(Write(at, addr, value));
    }

    fn input(&mut self, at: u64, port: u16) -> u8 {
        let value = self.input;
        self.events.push(Input(at, port, value));
        value
    }

    fn output(&mut self, at: u64, port: u16, value: u8) {
        self.events.push(Output(at, port, value));
    }

    fn irq(&self) -> bool {
        self.irq
    }
}

fn registers() -> Z80 {
    Z80 {
        ticks: 12347,
        pc: 0x4567,
        sp: 0xdffe,
        a: 0x9a,
        f: 0x81,
        bc: 0x02be,
        de: 0x7fff,
        hl: 0x80f1,
        ix: 0x2803,
        iy: 0x17fe,
        wz: 0x2bcd,
        shadow: [0x1357, 0x2468, 0xabcd, 0xfe01],
        i: 0xe3,
        r: 0xfe,
        im: 2,
        iff2: true,
        ..Z80::default()
    }
}

#[test]
fn every_byte_in_all_seven_opcode_spaces() {
    let mut hashes = [0xcbf29ce484222325_u64; 7];
    // Vary conditions, DJNZ outcomes and PC, SP, refresh and tick boundaries.
    for (initial, d) in [
        (registers(), 0xff),
        (
            Z80 {
                f: 0x41,
                a: 0x80,
                bc: 0x0100,
                sp: 1,
                ix: 1,
                r: 0x7f,
                ..registers()
            },
            0x80,
        ),
        (
            Z80 {
                f: 0xff,
                a: 0xff,
                pc: 0xfffe,
                iy: 0xffc0,
                hl: 0xffff,
                ticks: u64::MAX - 100,
                ..registers()
            },
            0x7f,
        ),
        (
            Z80 {
                f: 0,
                sp: 0xffff,
                ..Z80::default()
            },
            0,
        ),
    ] {
        for op in 0..=u8::MAX {
            let prefixes = [
                &[][..],
                &[0xcb],
                &[0xed],
                &[0xdd],
                &[0xfd],
                &[0xdd, 0xcb, d],
                &[0xfd, 0xcb, d],
            ];
            for (hash, prefix) in hashes.iter_mut().zip(prefixes) {
                let mut code = [0; 7];
                code[..prefix.len()].copy_from_slice(prefix);
                code[prefix.len()..prefix.len() + 4].copy_from_slice(&[op, d, 0xff, 0x35]);
                let mut bus = TestBus::new(initial.pc, &code[..prefix.len() + 4]);
                let mut cpu = initial.clone();
                cpu.step(&mut bus);
                let elapsed = cpu.ticks.wrapping_sub(initial.ticks);
                assert!((4..=31).contains(&elapsed), "{code:x?}: {elapsed}");
                let mut bytes = [0; Z80::SIZE];
                state::encode(&cpu, &mut bytes).unwrap();
                assert_eq!(state::decode::<Z80>(&bytes).unwrap(), cpu);
                hash_step(hash, initial.ticks, &cpu, &bytes, &bus.events);
            }
        }
    }
    // Independently measured with FBNeo Z80Execute(1) over the same four
    // contexts and synthetic memory. Order: base, CB, ED, DD, FD, DDCB, FDCB.
    assert_eq!(
        hashes,
        [
            0xac0cb0243a3a8b93,
            0x963d99149fd5eba6,
            0xd83647add4ed879a,
            0xbcc53e745c06b366,
            0xdf22f5d79f2c5dd3,
            0xaa6f1b74d2a9bc11,
            0x8f10197ca81afed9
        ]
    );
}

// FNV-1a over each ordered callback and the resulting architectural state.
// Use relative T-states and omit the absolute tick field from the snapshot.
fn hash_step(hash: &mut u64, start: u64, cpu: &Z80, state: &[u8], events: &[Event]) {
    let mut feed = |bytes: &[u8]| {
        for &byte in bytes {
            *hash = (*hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    };
    for event in events {
        let (kind, at, addr, value) = match *event {
            Read(t, a, v) => (b'r', t, a, v),
            Write(t, a, v) => (b'w', t, a, v),
            Input(t, a, v) => (b'I', t, a, v),
            Output(t, a, v) => (b'O', t, a, v),
        };
        feed(&[kind]);
        feed(&at.wrapping_sub(start).to_le_bytes());
        feed(&addr.to_le_bytes());
        feed(&[value]);
    }
    feed(b"s");
    feed(&cpu.ticks.wrapping_sub(start).to_le_bytes());
    feed(&state[u64::SIZE..]);
}

#[test]
fn mixed_prefixes_select_the_last_index_and_displacement_keeps_plain_hl() {
    let mut cpu = Z80 {
        ticks: 0,
        pc: 0,
        ..registers()
    };
    let mut bus = TestBus::new(0, &[0xdd, 0xfd, 0xfd, 0x66, 0x7f, 0xfd, 0xdd, 0x75, 0x80]);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.r, cpu.wz, cpu.hl, cpu.iy),
        (0x82, 0x187d, 0x18f1, 0x17fe)
    );
    cpu.step(&mut bus);
    assert_eq!((cpu.r, cpu.wz, cpu.ix), (0x85, 0x2783, 0x2803));
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0xdd),
            Read(0, 1, 0xfd),
            Read(4, 2, 0xfd),
            Read(8, 3, 0x66),
            Read(27, 4, 0x7f),
            Read(27, 0x187d, 0x18),
            Read(27, 5, 0xfd),
            Read(27, 6, 0xdd),
            Read(31, 7, 0x75),
            Read(50, 8, 0x80),
            Write(50, 0x2783, 0xf1),
        ]
    );
}

#[test]
fn index_halves_add_no_extra_cycles() {
    // LD IXH,n; LD IXL,IXH; ADD A,IXL
    let mut bus = TestBus::new(0, &[0xdd, 0x26, 0x37, 0xdd, 0x6c, 0xdd, 0x85]);
    let mut cpu = Z80 {
        hl: 0x1234,
        ix: 0x5678,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!(cpu.ix, 0x3778);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.ix, cpu.hl, cpu.a, cpu.ticks),
        (0x3737, 0x1234, 0x37, 27)
    );
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0xdd),
            Read(0, 1, 0x26),
            Read(11, 2, 0x37),
            Read(11, 3, 0xdd),
            Read(11, 4, 0x6c),
            Read(19, 5, 0xdd),
            Read(19, 6, 0x85),
        ]
    );
}

#[test]
fn indexed_inc_reuses_the_wrapped_address_after_the_internal_cycle() {
    let mut bus = TestBus::new(0, &[0xfd, 0x34, 0x80]);
    let mut cpu = Z80 {
        iy: 0x7f,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.iy), (3, 0xffff, 0x7f));
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0xfd),
            Read(0, 1, 0x34),
            Read(23, 2, 0x80),
            Read(23, 0xffff, 0xa5),
            Write(23, 0xffff, 0xa6),
        ]
    );
}

#[test]
fn indexed_bit_aliases_only_read_and_never_copy_to_registers() {
    for op in 0x40..=0x47 {
        let code = [0xdd, 0xcb, 0xfd, op];
        let mut cpu = Z80 {
            pc: 0,
            ticks: 0,
            ..registers()
        };
        let mut bus = TestBus::new(0, &code);
        cpu.step(&mut bus);
        assert_eq!(
            cpu,
            Z80 {
                pc: 4,
                ticks: 20,
                r: 0x80,
                wz: 0x2800,
                f: XY | Z | H | PV | C,
                ..registers()
            },
            "DD CB FD {op:02x}"
        );
        assert_eq!(
            bus.events,
            [
                Read(0, 0, 0xdd),
                Read(0, 1, 0xcb),
                Read(0, 2, 0xfd),
                Read(0, 3, op),
                Read(20, 0x2800, 0xe4),
            ]
        );
    }
}

#[test]
fn indexed_cb_fetches_displacement_then_opcode_without_refresh() {
    let mut cpu = Z80 {
        ticks: 0,
        pc: 0,
        ..registers()
    };
    let mut bus = TestBus::new(0, &[0xdd, 0xfd, 0xdd, 0xcb, 0xfd, 0x04]);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.r, cpu.wz, cpu.hl, cpu.ix),
        (0x82, 0x2800, 0xc9f1, 0x2803)
    );
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0xdd),
            Read(0, 1, 0xfd),
            Read(4, 2, 0xdd),
            Read(8, 3, 0xcb),
            Read(8, 4, 0xfd),
            Read(8, 5, 0x04),
            Read(31, 0x2800, 0xe4),
            Write(31, 0x2800, 0xc9),
        ]
    );
}

#[test]
fn ed_port_selector_six_discards_input_and_outputs_zero_without_touching_memory() {
    let mut bus = TestBus::new(0, &[0xed, 0x70, 0xed, 0x71]);
    let mut cpu = Z80 {
        a: 0x55,
        hl: 0x1000,
        f: C,
        ..Z80::default()
    };
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.hl, cpu.f), (0x55, 0x1000, S | PV | C));
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0xed),
            Read(0, 1, 0x70),
            Input(12, 0, 0x81),
            Read(12, 2, 0xed),
            Read(12, 3, 0x71),
            Output(24, 0, 0),
        ]
    );
}

#[test]
fn ed_ignores_the_index_and_charges_a_further_refresh() {
    let mut cpu = Z80 {
        ticks: 0,
        pc: 0,
        ..registers()
    };
    let mut bus = TestBus::new(
        0,
        &[0xfd, 0xdd, 0xed, 0x5f, 0xdd, 0xfd, 0xed, 0x63, 0xff, 0xff],
    );
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.r, cpu.ticks), (0x82, 0x82, 17));
    cpu.step(&mut bus);
    assert_eq!(
        &bus.events[10..],
        &[Write(45, 0xffff, 0xf1), Write(45, 0, 0x80)]
    );
}

#[test]
fn prefixed_ed_mode_aliases_and_holes_preserve_everything_else() {
    // ED 46..7e includes two encodings of IM 0 in each group of four.
    for initial in 0..=2 {
        for op in 0..=u8::MAX {
            let im = match op {
                0x46 | 0x4e | 0x66 | 0x6e => 0,
                0x56 | 0x76 => 1,
                0x5e | 0x7e => 2,
                0x00..=0x3f
                | 0x77
                | 0x7f..=0x9f
                | 0xa4..=0xa7
                | 0xac..=0xaf
                | 0xb4..=0xb7
                | 0xbc..=0xff => initial,
                _ => continue,
            };
            let code = [0xdd, 0xfd, 0xed, op];
            let mut cpu = Z80 {
                im: initial,
                ..registers()
            };
            let mut bus = TestBus::new(cpu.pc, &code);
            cpu.step(&mut bus);
            assert_eq!(
                cpu,
                Z80 {
                    pc: 0x456b,
                    ticks: 12347 + 16,
                    r: 0x82,
                    im,
                    ..registers()
                },
                "DD FD ED {op:02X} from IM {initial}: {:?}",
                bus.events
            );
            assert_eq!(
                bus.events,
                [
                    Read(12347, 0x4567, 0xdd),
                    Read(12347, 0x4568, 0xfd),
                    Read(12351, 0x4569, 0xed),
                    Read(12355, 0x456a, op),
                ],
                "DD FD ED {op:02X} from IM {initial}: {cpu:?}"
            );
        }
    }
}

#[test]
fn indexed_store_overwrites_the_next_opcode_across_pc_wrap() {
    let mut cpu = Z80 {
        pc: 0xfffc,
        ix: 1,
        ticks: 0,
        ..registers()
    };
    let mut bus = TestBus::new(cpu.pc, &[0xdd, 0x36, 0xff, 0x76, 0]);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert!(cpu.halted);
    assert_eq!((cpu.pc, cpu.r), (0, 0x82));
    assert_eq!(
        &bus.events[4..],
        &[Write(19, 0, 0x76), Read(19, 0, 0x76), Read(23, 0, 0x76)]
    );
}

#[test]
fn conditional_jumps_calls_and_returns_share_flag_polarity_not_bus_cycles() {
    // One set of flags takes the entire path; its complement falls through.
    for (jp, call, ret, flags) in [
        (0xc2, 0xc4, 0xc0, !Z),
        (0xca, 0xcc, 0xc8, Z),
        (0xd2, 0xd4, 0xd0, !C),
        (0xda, 0xdc, 0xd8, C),
        (0xe2, 0xe4, 0xe0, !PV),
        (0xea, 0xec, 0xe8, PV),
        (0xf2, 0xf4, 0xf0, !S),
        (0xfa, 0xfc, 0xf8, S),
    ] {
        let code = [jp, 7, 0, call, 11, 0, ret, call, 11, 0, 0, ret];
        let mut bus = TestBus::new(0, &code);
        let mut cpu = Z80 {
            f: !flags,
            sp: 1,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.wz), (3, 7));
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.wz, cpu.sp, cpu.ticks), (7, 11, 1, 25));
        assert_eq!(
            bus.events,
            [
                Read(0, 0, jp),
                Read(10, 1, 7),
                Read(10, 2, 0),
                Read(10, 3, call),
                Read(20, 4, 11),
                Read(20, 5, 0),
                Read(20, 6, ret),
            ]
        );

        let mut bus = TestBus::new(0, &code);
        let mut cpu = Z80 {
            f: flags,
            sp: 1,
            ..Z80::default()
        };
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.wz), (7, 7));
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.wz, cpu.sp), (11, 11, 0xffff));
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.wz, cpu.sp, cpu.ticks), (10, 10, 1, 38));
        assert_eq!(
            bus.events,
            [
                Read(0, 0, jp),
                Read(10, 1, 7),
                Read(10, 2, 0),
                Read(10, 7, call),
                Read(27, 8, 11),
                Read(27, 9, 0),
                Write(27, 0, 0),
                Write(27, 0xffff, 10),
                Read(27, 11, ret),
                Read(38, 0xffff, 10),
                Read(38, 0, 0),
            ]
        );
    }
}

#[test]
fn djnz_and_jr_fetch_across_wrap_but_only_taken_branches_change_wz() {
    let mut cpu = Z80 {
        pc: 0xffff,
        bc: 0x0201,
        f: C,
        ..Z80::default()
    };
    let mut bus = TestBus::new(cpu.pc, &[0x10, 0xfe, 0x30, 0x7f, 0x38, 0x80]);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.bc), (0xffff, 0xffff, 0x0101));
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.bc), (3, 0xffff, 1));
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.f, cpu.ticks), (0xff85, 0xff85, C, 40));
    assert_eq!(
        bus.events,
        [
            Read(0, 0xffff, 0x10),
            Read(13, 0, 0xfe),
            Read(13, 0xffff, 0x10),
            Read(21, 0, 0xfe),
            Read(21, 1, 0x30),
            Read(28, 2, 0x7f),
            Read(28, 3, 0x38),
            Read(40, 4, 0x80),
        ]
    );
}

#[test]
fn irq_after_ei_and_prefixed_ldir_returns_to_ed_not_the_index_chain() {
    let mut cpu = Z80 {
        pc: 0x32,
        bc: 2,
        hl: 0x32,
        de: 0x100,
        ..Z80::default()
    };
    let mut bus = TestBus::new(cpu.pc, &[0xfb, 0xdd, 0xfd, 0xed, 0xb0, 0x76, 0xed, 0x4d]);
    bus.irq = true;
    cpu.step(&mut bus); // EI
    cpu.step(&mut bus); // DD FD LDIR, first iteration
    assert_eq!((cpu.pc, cpu.wz, cpu.r, cpu.ticks), (0x35, 0x36, 5, 33));
    cpu.step(&mut bus); // IRQ including RETI
    assert_eq!((cpu.pc, cpu.wz, cpu.sp), (0x35, 0x35, 0));
    cpu.step(&mut bus); // LDIR, final iteration
    assert_eq!((cpu.pc, cpu.bc, cpu.r, cpu.ticks), (0x37, 0, 10, 76));
    assert_eq!(
        bus.events,
        [
            Read(0, 0x32, 0xfb),
            Read(4, 0x33, 0xdd),
            Read(4, 0x34, 0xfd),
            Read(8, 0x35, 0xed),
            Read(12, 0x36, 0xb0),
            Read(28, 0x32, 0xfb),
            Write(28, 0x100, 0xfb),
            Write(33, 0xffff, 0),
            Write(33, 0xfffe, 0x35),
            Read(46, 0x38, 0xed),
            Read(46, 0x39, 0x4d),
            Read(60, 0xfffe, 0x35),
            Read(60, 0xffff, 0),
            Read(60, 0x35, 0xed),
            Read(60, 0x36, 0xb0),
            Read(76, 0x33, 0xdd),
            Write(76, 0x101, 0xdd),
        ]
    );
}

#[test]
fn nmi_preempts_ei_delay_and_retn_restores_iff_after_sampling_irq() {
    let mut cpu = Z80 {
        pc: 0x64,
        sp: 0x8000,
        ..Z80::default()
    };
    let mut bus = TestBus::new(cpu.pc, &[0xfb, 0x76, 0xed, 0x45]);
    bus.irq = true;
    cpu.step(&mut bus); // EI
    cpu.nmi();
    cpu.nmi(); // one pending edge, not a counter
    cpu.step(&mut bus); // NMI including RETN
    assert_eq!((cpu.pc, cpu.sp, cpu.r, cpu.ticks), (0x65, 0x8000, 3, 29));
    assert!(!cpu.iff1 && cpu.iff2 && cpu.after_retn);
    cpu.step(&mut bus); // HALT
    assert!(cpu.iff1 && cpu.halted);
    cpu.step(&mut bus); // IRQ, handler byte at 0x38 is 0x9d (SBC A,L)
    assert_eq!((cpu.pc, cpu.wz, cpu.r, cpu.ticks), (0x39, 0x38, 6, 50));
    assert!(!cpu.iff1 && !cpu.iff2 && !cpu.halted);
    assert_eq!(
        bus.events,
        [
            Read(0, 0x64, 0xfb),
            Write(4, 0x7fff, 0),
            Write(4, 0x7ffe, 0x65),
            Read(15, 0x66, 0xed),
            Read(15, 0x67, 0x45),
            Read(29, 0x7ffe, 0x65),
            Read(29, 0x7fff, 0),
            Read(29, 0x65, 0x76),
            Write(33, 0x7fff, 0),
            Write(33, 0x7ffe, 0x66),
            Read(46, 0x38, 0x9d)
        ]
    );
}

#[test]
fn im2_reads_the_wrapping_vector_after_overlapping_stack_writes() {
    let mut cpu = Z80 {
        pc: 0x1234,
        sp: 1,
        i: 0xff,
        im: 2,
        iff1: true,
        ..Z80::default()
    };
    let mut bus = TestBus::new(cpu.pc, &[0x76]);
    bus.irq = true;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.wz, cpu.sp), (0x1234, 0x1234, 0xffff));
    assert!(cpu.halted);
    assert_eq!(
        bus.events,
        [
            Write(0, 0, 0x12),
            Write(0, 0xffff, 0x34),
            Read(0, 0xffff, 0x34),
            Read(0, 0, 0x12),
            Read(19, 0x1234, 0x76),
        ]
    );
}

#[test]
fn ei_delays_irq_through_the_entire_prefixed_halt() {
    for im in 0..=2 {
        let mut cpu = Z80 {
            ticks: 0,
            im,
            i: 0xff,
            ..registers()
        };
        let mut bus = TestBus::new(cpu.pc, &[0xfb, 0xdd, 0xfd, 0x76]);
        bus.irq = true;
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert!(cpu.halted);
        assert_eq!((cpu.pc, cpu.r, cpu.ticks), (0x456a, 0x82, 16));
        cpu.step(&mut bus);
        assert!(!cpu.halted && !cpu.iff1 && !cpu.iff2);
        assert_eq!(
            &bus.events[4..6],
            &[Write(16, 0xdffd, 0x45), Write(16, 0xdffc, 0x6b)]
        );
        if im == 2 {
            assert_eq!(
                &bus.events[6..8],
                &[Read(16, 0xffff, 0xa5), Read(16, 0, 0xa5)]
            );
            assert_eq!((cpu.pc, cpu.ticks), (0xa5a6, 39));
        } else {
            assert_eq!((cpu.pc, cpu.ticks), (0x39, 33));
        }
    }
}

#[test]
fn block_repeats_refetch_only_ed_then_finish_or_stop_on_a_match() {
    // Memory repeats latch the opcode address. Port repeats retain BC +/- 1,
    // using the original B on input and the decremented B on output.
    for (op, repeat_wz) in [
        (0xb0, 0x4569),
        (0xb1, 0x4569),
        (0xb2, 0x0300),
        (0xb3, 0x0200),
        (0xb8, 0x4569),
        (0xb9, 0x4569),
        (0xba, 0x02fe),
        (0xbb, 0x01fe),
    ] {
        let mut cpu = Z80 {
            bc: if op & 2 == 0 { 2 } else { 0x02ff },
            hl: if op & 8 == 0 { 0xffff } else { 0 },
            ticks: 0,
            ..registers()
        };
        let code = [0xfd, 0xed, op];
        let mut bus = TestBus::new(cpu.pc, &code);
        let cost = 16;
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.r, cpu.ticks), (0x4568, 0x81, (cost + 9)));
        assert_eq!(cpu.wz, repeat_wz, "ED {op:02X}");

        let next = bus.events.len();
        let start = cpu.ticks;
        cpu.step(&mut bus);
        assert_eq!(
            &bus.events[next..next + 2],
            &[Read(start, 0x4568, 0xed), Read(start, 0x4569, op)]
        );
        assert_eq!((cpu.pc, cpu.r, cpu.ticks), (0x456a, 0x83, start + cost));
        assert_eq!(cpu.hl, if op & 8 == 0 { 1 } else { 0xfffe });
    }
    for op in [0xb1, 0xb9] {
        let mut cpu = Z80 {
            hl: 0x4000,
            pc: 0x4000,
            a: 0xed,
            ..registers()
        };
        let code = [0xed, op, 0x76];
        let mut bus = TestBus::new(cpu.pc, &code);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.bc, cpu.f & Z), (0x4002, 0x02bd, Z));
        cpu.step(&mut bus);
        assert!(cpu.halted);
    }
}

#[test]
fn generated_fbneo_trace_including_every_callback() {
    // tools/cpu-trace/{run.py,fb_z80.cpp}, Z80Execute(1) on zero-filled RAM.
    let mut code = [0; 0x69];
    code[..14].copy_from_slice(&[
        0x31, 0, 0xf0, 0x3e, 0x12, 0xd3, 0x34, 0xdb, 0x56, 0x32, 0, 0x40, 0xfb, 0x76,
    ]);
    let mut bus = TestBus::new(0, &code);
    bus.input = 0xab;
    let mut cpu = Z80::default();
    cpu.reset();
    assert_eq!((cpu.pc, cpu.ticks), (0, 0));
    for (step, end) in (1..).zip([10, 17, 28, 39, 52, 56, 60, 77, 81, 96, 100, 104]) {
        bus.irq = (6..9).contains(&step);
        if step == 10 {
            cpu.nmi();
        }
        cpu.step(&mut bus);
        assert_eq!(cpu.ticks, end, "step {step}");
    }
    assert_eq!(
        bus.events,
        [
            Read(0, 0, 0x31),
            Read(10, 1, 0),
            Read(10, 2, 0xf0),
            Read(10, 3, 0x3e),
            Read(17, 4, 0x12),
            Read(17, 5, 0xd3),
            Read(28, 6, 0x34),
            Output(28, 0x1234, 0x12),
            Read(28, 7, 0xdb),
            Read(39, 8, 0x56),
            Input(39, 0x1256, 0xab),
            Read(39, 9, 0x32),
            Read(52, 10, 0),
            Read(52, 11, 0x40),
            Write(52, 0x4000, 0xab),
            Read(52, 12, 0xfb),
            Read(56, 13, 0x76),
            Write(60, 0xefff, 0),
            Write(60, 0xeffe, 14),
            Read(73, 0x38, 0),
            Read(77, 0x39, 0),
            Write(81, 0xeffd, 0),
            Write(81, 0xeffc, 0x3a),
            Read(92, 0x66, 0),
            Read(96, 0x67, 0),
            Read(100, 0x68, 0),
        ]
    );
}
