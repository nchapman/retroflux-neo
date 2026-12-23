//! Changed for Retroflux: Rust data transfer tests for the diagnostic SH-2.
//! Source: FBNeo 88e7f4a5, src/cpu/sh2/sh2.cpp. See docs/reference.md.

/*****************************************************************************
 *
 *   Portable Hitachi SH-2 (SH7600 family) emulator
 *
 *   Copyright (c) 2000 Juergen Buchmueller <pullmoll@t-online.de>,
 *   all rights reserved.
 *
 *   - This source code is released as freeware for non-commercial purposes.
 *   - You are free to use and redistribute this code in modified or
 *     unmodified form, provided you list me in the credits.
 *   - If you modify this source code, you must add a notice to each modified
 *     source file that it has been changed.  If you're a nice person, you
 *     will clearly mark each change too.  :)
 *   - If you wish to use this for commercial purposes, please contact me at
 *     pullmoll@t-online.de
 *   - The author of this copywritten work reserves the right to change the
 *     terms of its usage and license at any time, including retroactively
 *   - This entire notice must remain in the source code.
 *
 *  This work is based on <tiraniddo@hotmail.com> C/C++ implementation of
 *  the SH-2 CPU core and was adapted to the MAME CPU core requirements.
 *  Thanks also go to Chuck Mason <chukjr@sundail.net> and Olivier Galibert
 *  <galibert@pobox.com> for letting me peek into their SEMU code :-)
 *
 *****************************************************************************
 *
 *  Port to Finalburn Alpha by OopsWare
 *  http://oopsware.googlepages.com/
 *
 *****************************************************************************/

use super::super::test_bus;
use super::{Bus, Cpu, FLAGS};

const RAM: u32 = 0x0200_0000;

fn run(cpu: &mut Cpu, bus: &mut Bus<'_>, op: u16) -> Result<u32, &'static str> {
    let n = usize::from(op >> 8 & 15);
    let m = usize::from(op >> 4 & 15);
    cpu.transfer(bus, op, n, m)
}

fn execute(cpu: &mut Cpu, bus: &mut Bus<'_>, op: u16, cycles: u32) {
    assert_eq!(run(cpu, bus, op), Ok(cycles), "{op:04x}");
}

#[test]
fn byte_lanes_respect_bus_aliases_and_stop_at_map_boundaries() {
    let mut bus = test_bus(&[0x0123_4567]);
    for (i, byte) in [0x01, 0x23, 0x45, 0x67].into_iter().enumerate() {
        assert_eq!(bus.byte(0x2000_0000 + i as u32), Ok(byte));
        bus.store_byte(0x2207_fffc + i as u32, byte).unwrap();
    }
    assert_eq!(bus.long(0x0207_fffc), Ok(0x0123_4567));
    assert!(bus.store_byte(3, 8).is_err());
    // The board's fallback byte handlers are mapped but never access the
    // corresponding DMA status, cabinet word or interrupt acknowledge.
    for address in [0x040c_000c, 0x0500_0001, 0x0510_0000] {
        assert_eq!(bus.byte(address), Ok(0));
        assert_eq!(bus.store_byte(address, 1), Ok(()));
    }
    for address in [4, 0x0208_0000, 0x0440_0000, 0x0506_0000, 0x0510_0004] {
        assert!(bus.byte(address).is_err());
        assert!(bus.store_byte(address, 1).is_err());
    }
}

#[test]
fn register_and_pc_relative_moves_use_advanced_pc_and_align_only_longs() {
    let mut bus = test_bus(&[
        0xe180_6213,
        0x9303_d401,
        0xc701_0000,
        0x1234_8abc,
        0x8765_4321,
    ]);
    let mut cpu = Cpu::reset(0, 0);
    for _ in 0..5 {
        assert_eq!(cpu.step(&mut bus), Ok(1));
    }
    assert_eq!(
        cpu.r[..5],
        [16, 0xffff_ff80, 0xffff_ff80, 0xffff_8abc, 0x1234_8abc]
    );
    cpu.pc = 0xffff_fffe;
    execute(&mut cpu, &mut bus, 0xc7ff, 1);
    assert_eq!(cpu.r[0], 1020);
}

#[test]
fn delay_slot_pc_relative_load_uses_branch_destination() {
    // BRA to 10; MOV.L @(1,PC),R3 reads from ((10 + 2) & !3) + 4.
    let mut bus = test_bus(&[0xa003_d301, 0, 0, 0, 0x1234_5678]);
    let mut cpu = Cpu::reset(0, 0);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.step(&mut bus), Ok(1));
    assert_eq!(cpu.r[3], 0x1234_5678);
    assert_eq!(cpu.next_pc(), 10);
}

#[test]
fn direct_and_indexed_moves_truncate_stores_and_extend_loads() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.r[0] = u32::MAX - 3;
    cpu.r[1] = RAM + 4;
    cpu.r[2] = 0x1234_89ab;
    for (size, memory, loaded) in [
        (0, 0xab00_0000, 0xffff_ffab),
        (1, 0x89ab_0000, 0xffff_89ab),
        (2, 0x1234_89ab, 0x1234_89ab),
    ] {
        execute(&mut cpu, &mut bus, 0x2120 + size, 1);
        execute(&mut cpu, &mut bus, 0x0124 + size, 1);
        assert_eq!(bus.long(RAM + 4), Ok(memory));
        assert_eq!(bus.long(RAM), Ok(memory));
        execute(&mut cpu, &mut bus, 0x6310 + size, 1);
        bus.store_long(RAM + 4, 0).unwrap();
        execute(&mut cpu, &mut bus, 0x041c + size, 1);
        assert_eq!(cpu.r[3..5], [loaded, loaded]);
        assert_eq!(cpu.r[1], RAM + 4);
    }
}

#[test]
fn auto_update_preserves_old_source_and_suppresses_aliased_increment() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    for (size, bytes, stored) in [(0, 1, 8), (1, 2, 8), (2, 4, RAM + 8)] {
        cpu.r[1] = RAM + 8;
        execute(&mut cpu, &mut bus, 0x2114 + size, 1);
        assert_eq!(cpu.r[1], RAM + 8 - bytes);
        execute(&mut cpu, &mut bus, 0x6214 + size, 1);
        assert_eq!(cpu.r[2], stored);
        assert_eq!(cpu.r[1], RAM + 8);
        cpu.r[1] -= bytes;
        execute(&mut cpu, &mut bus, 0x6114 + size, 1);
        assert_eq!(cpu.r[1], stored);
    }
}

#[test]
fn displacement_forms_scale_unsigned_offsets_by_width() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.r[9] = RAM;
    cpu.gbr = RAM + 0x1000;
    for (store, load, address, first, expected) in [
        (0x809f, 0x849f, RAM + 15, 0xef, 0xffff_ffef),
        (0x819f, 0x859f, RAM + 30, 0xcd, 0xffff_cdef),
        (0x190f, 0x509f, RAM + 60, 0x89, 0x89ab_cdef),
        (0xc0ff, 0xc4ff, cpu.gbr + 255, 0xef, 0xffff_ffef),
        (0xc1ff, 0xc5ff, cpu.gbr + 510, 0xcd, 0xffff_cdef),
        (0xc2ff, 0xc6ff, cpu.gbr + 1020, 0x89, 0x89ab_cdef),
    ] {
        cpu.r[0] = 0x89ab_cdef;
        execute(&mut cpu, &mut bus, store, 1);
        assert_eq!(bus.byte(address), Ok(first));
        cpu.r[0] = 0;
        execute(&mut cpu, &mut bus, load, 1);
        assert_eq!(cpu.r[0], expected);
    }
}

#[test]
fn control_and_system_registers_keep_distinct_masks_and_memory_timings() {
    let mut cpu = Cpu::reset(0, RAM + 4);
    let mut bus = test_bus(&[]);
    for (load, store, push, pop, index) in [
        (0x410e, 0x0202, 0x4f03, 0x4f07, 0),
        (0x411e, 0x0212, 0x4f13, 0x4f17, 1),
        (0x412e, 0x0222, 0x4f23, 0x4f27, 2),
        (0x410a, 0x020a, 0x4f02, 0x4f06, 3),
        (0x411a, 0x021a, 0x4f12, 0x4f16, 4),
        (0x412a, 0x022a, 0x4f22, 0x4f26, 5),
    ] {
        let mask = if index == 0 { FLAGS } else { u32::MAX };
        cpu.r[1] = 0xfedc_ba98 + index as u32;
        execute(&mut cpu, &mut bus, load, 1);
        let registers = [cpu.sr, cpu.gbr, cpu.vbr, cpu.mach, cpu.macl, cpu.pr];
        assert_eq!(registers[index], cpu.r[1] & mask);
        execute(&mut cpu, &mut bus, push, if index < 3 { 2 } else { 1 });
        assert_eq!(cpu.r[15], RAM);
        assert_eq!(bus.long(RAM), Ok(cpu.r[1] & mask));
        let replacement = 0x89ab_cdef - index as u32;
        bus.store_long(RAM, replacement).unwrap();
        execute(&mut cpu, &mut bus, pop, if index < 3 { 3 } else { 1 });
        assert_eq!(cpu.r[15], RAM + 4);
        execute(&mut cpu, &mut bus, store, 1);
        assert_eq!(cpu.r[2], replacement & mask);
    }
}

#[test]
fn tas_tests_the_original_byte_and_preserves_other_bits() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.r[3] = RAM + 1;
    bus.store_long(RAM, 0x1200_3456).unwrap();
    execute(&mut cpu, &mut bus, 0x431b, 4);
    assert_eq!(cpu.sr, 0xf1);
    assert_eq!(bus.long(RAM), Ok(0x1280_3456));
    bus.store_byte(RAM + 1, 1).unwrap();
    execute(&mut cpu, &mut bus, 0x431b, 4);
    assert_eq!(cpu.sr, 0xf0);
    assert_eq!(bus.long(RAM), Ok(0x1281_3456));
}

#[test]
fn gbr_byte_logic_uses_r0_index_and_only_test_changes_t() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.gbr = RAM + 4;
    cpu.r[0] = u32::MAX;
    bus.store_long(RAM, 0xabcd_123c).unwrap();
    for (op, expected, sr) in [
        (0xccc3, 0x3c, 0xf1),
        (0xcd0f, 0x0c, 0xf1),
        (0xce88, 0x84, 0xf1),
        (0xcf10, 0x94, 0xf1),
        (0xcc80, 0x94, 0xf0),
    ] {
        execute(&mut cpu, &mut bus, op, 3);
        assert_eq!(bus.long(RAM), Ok(0xabcd_1200 | expected));
        assert_eq!(cpu.sr, sr);
        assert_eq!(cpu.r[0], u32::MAX);
    }
}

#[test]
fn read_only_rom_allows_test_but_rejects_read_modify_write() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0]);
    execute(&mut cpu, &mut bus, 0xccff, 3);
    assert_eq!(cpu.sr, 0xf1);
    for op in [0x411b, 0xcdff, 0xceff, 0xcfff] {
        assert!(run(&mut cpu, &mut bus, op).is_err());
    }
}
