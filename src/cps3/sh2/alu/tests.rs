//! Changed for Retroflux: Rust SH-2 integer and multiply-accumulate tests.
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
use super::{Bus, Cpu};

fn run(cpu: &mut Cpu, bus: &mut Bus<'_>, op: u16) -> Result<u32, &'static str> {
    cpu.alu(
        bus,
        op,
        usize::from(op >> 8 & 15),
        usize::from(op >> 4 & 15),
    )
}

#[test]
fn carry_borrow_and_signed_overflow_are_distinct() {
    let mut bus = test_bus(&[]);
    let mut cpu = Cpu::reset(0, 0);
    let edges = [0, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX];
    for (a, b, t) in retroflux_cpu::operand_cases(edges, [0u32, 1]) {
        let x = i64::from(a);
        let y = i64::from(b);
        let sx = i64::from(a as i32);
        let sy = i64::from(b as i32);
        let carry = i64::from(t);
        for (op, wide, flag) in [
            (0x312c, x + y, t != 0),
            (0x3128, x - y, t != 0),
            (0x612b, -y, t != 0),
            (0x312e, x + y + carry, x + y + carry > i64::from(u32::MAX)),
            (0x312a, x - y - carry, x < y + carry),
            (0x612a, -y - carry, y + carry != 0),
            (0x312f, sx + sy, i32::try_from(sx + sy).is_err()),
            (0x312b, sx - sy, i32::try_from(sx - sy).is_err()),
        ] {
            cpu.r[1] = a;
            cpu.r[2] = b;
            cpu.sr = 0x3f2 | t;
            assert_eq!(run(&mut cpu, &mut bus, op), Ok(1));
            assert_eq!(
                (cpu.r[1], cpu.r[2], cpu.sr),
                (wide as u32, b, 0x3f2 | u32::from(flag)),
                "{op:04x}, {a:x}, {b:x}, {t}"
            );
        }
    }
}

#[test]
fn immediates_extend_only_for_add_and_compare() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0x7080_8880, 0xc880_cb01, 0xcaff_c980]);
    for (r0, t) in [
        (0xffff_ff80, 0),
        (0xffff_ff80, 1),
        (0xffff_ff80, 0),
        (0xffff_ff81, 0),
        (0xffff_ff7e, 0),
        (0, 0),
    ] {
        assert_eq!(cpu.step(&mut bus), Ok(1));
        assert_eq!((cpu.r[0], cpu.sr), (r0, 0xf0 | t));
    }
}

#[test]
fn comparisons_cover_signed_order_zero_and_corresponding_byte_lanes() {
    let mut bus = test_bus(&[]);
    let mut cpu = Cpu::reset(0, 0);
    for (a, b, ()) in retroflux_cpu::operand_cases([0u32, 1, 0x8000_0000, u32::MAX], [()]) {
        cpu.r[1] = a;
        cpu.r[2] = b;
        for (op, expected) in [
            (0x3120, a == b),
            (0x3122, a >= b),
            (0x3123, a as i32 >= b as i32),
            (0x3126, a > b),
            (0x3127, a as i32 > b as i32),
            (0x4111, a as i32 >= 0),
            (0x4115, a as i32 > 0),
            (0x2128, a & b == 0),
        ] {
            cpu.sr = 0x3f2 | u32::from(!expected);
            assert_eq!(run(&mut cpu, &mut bus, op), Ok(1));
            assert_eq!(cpu.sr, 0x3f2 | u32::from(expected), "{op:04x}");
            assert_eq!((cpu.r[1], cpu.r[2]), (a, b));
        }
    }
    cpu.r[1] = 0x1122_3344;
    for (other, t) in [
        (0x4433_2211, 0),
        (0x1100_0000, 1),
        (0x0022_0000, 1),
        (0x3300, 1),
        (0x44, 1),
    ] {
        cpu.r[2] = other;
        assert_eq!(run(&mut cpu, &mut bus, 0x212c), Ok(1));
        assert_eq!(cpu.sr, 0x3f2 | t);
    }
}

#[test]
fn logic_swaps_extract_and_extensions_leave_flags_alone() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.sr = 0x3f3;
    cpu.r[2] = 0xabcd_80fe;
    for (op, expected) in [
        (0x2129, 0x0000_00fe),
        (0x212a, 0xabcd_8001),
        (0x212b, 0xabcd_80ff),
        (0x212d, 0x80fe_0000),
        (0x6127, 0x5432_7f01),
        (0x6128, 0xabcd_fe80),
        (0x6129, 0x80fe_abcd),
        (0x612c, 0xfe),
        (0x612d, 0x80fe),
        (0x612e, 0xffff_fffe),
        (0x612f, 0xffff_80fe),
    ] {
        cpu.r[1] = 0xff;
        assert_eq!(run(&mut cpu, &mut bus, op), Ok(1));
        assert_eq!((cpu.r[1], cpu.r[2], cpu.sr), (expected, 0xabcd_80fe, 0x3f3));
    }
    assert_eq!(run(&mut cpu, &mut bus, 0x222d), Ok(1));
    assert_eq!(cpu.r[2], 0x80fe_abcd);
}

#[test]
fn single_bit_shifts_export_bits_and_wide_shifts_preserve_t() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    for (op, value, t, expected, out) in [
        (0x4100, 0x8000_0001, 0, 2, 1),
        (0x4120, 1, 1, 2, 0),
        (0x4101, 0x8000_0001, 0, 0x4000_0000, 1),
        (0x4121, 0x8000_0002, 1, 0xc000_0001, 0),
        (0x4104, 0x8000_0000, 0, 1, 1),
        (0x4105, 1, 0, 0x8000_0000, 1),
        (0x4124, 0x8000_0000, 0, 0, 1),
        (0x4124, 2, 1, 5, 0),
        (0x4125, 1, 0, 0, 1),
        (0x4125, 4, 1, 0x8000_0002, 0),
        (0x4108, 3, 1, 12, 1),
        (0x4109, 8, 1, 2, 1),
        (0x4118, 3, 1, 768, 1),
        (0x4119, 512, 1, 2, 1),
        (0x4128, 3, 1, 0x30000, 1),
        (0x4129, 0x20000, 1, 2, 1),
    ] {
        cpu.r[1] = value;
        cpu.sr = 0x3f2 | t;
        assert_eq!(run(&mut cpu, &mut bus, op), Ok(1));
        assert_eq!((cpu.r[1], cpu.sr), (expected, 0x3f2 | out), "{op:04x}");
    }
}

#[test]
fn flag_moves_and_dt_preserve_other_status_bits() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0x0018_0129, 0x4110_4110, 0x0018_0008, 0x0129_0009]);
    cpu.sr = 0x3f2;
    for (value, t) in [
        (0, 1),
        (1, 1),
        (0, 1),
        (u32::MAX, 0),
        (u32::MAX, 1),
        (u32::MAX, 0),
        (0, 0),
    ] {
        assert_eq!(cpu.step(&mut bus), Ok(1));
        assert_eq!((cpu.r[1], cpu.sr), (value, 0x3f2 | t));
    }
}

#[test]
fn division_setup_captures_signs_then_unsigned_setup_clears_all_three_bits() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    for (a, b, flags) in [
        (1, 1, 0),
        (u32::MAX, 1, 0x101),
        (1, u32::MAX, 0x201),
        (u32::MAX, u32::MAX, 0x300),
    ] {
        cpu.r[1] = a;
        cpu.r[2] = b;
        cpu.sr = 0x3f3 ^ flags;
        assert_eq!(run(&mut cpu, &mut bus, 0x2127), Ok(1));
        assert_eq!(cpu.sr, 0xf2 | flags);
        assert_eq!(run(&mut cpu, &mut bus, 0x0019), Ok(1));
        assert_eq!((cpu.sr, cpu.r[1], cpu.r[2]), (0xf2, a, b));
    }
}

#[test]
fn div1_tracks_bit_32_of_the_trial_remainder_for_every_q_m_t() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    let values = [0u32, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX];
    for (a, b, flags) in
        retroflux_cpu::operand_cases(values, [0, 1, 0x100, 0x101, 0x200, 0x201, 0x300, 0x301])
    {
        cpu.sr = 0xf2 | flags;
        cpu.r[1] = a;
        cpu.r[2] = b;
        let shifted = 2 * i64::from(a as i32) + i64::from(flags & 1);
        let trial = match flags & 0x300 {
            0x100 | 0x200 => shifted + i64::from(b),
            _ => shifted - i64::from(b),
        };
        let t = trial & (1 << 32) == 0;
        let q = if flags & 0x200 == 0 { !t } else { t };
        let sr = 0xf2 | (flags & 0x200) | (u32::from(q) << 8) | u32::from(t);
        assert_eq!(run(&mut cpu, &mut bus, 0x3124), Ok(1));
        assert_eq!((cpu.r[1], cpu.r[2], cpu.sr), (trial as u32, b, sr));
    }
    cpu.sr = 0xf1;
    cpu.r[1] = 7;
    assert_eq!(run(&mut cpu, &mut bus, 0x3114), Ok(1));
    assert_eq!((cpu.r[1], cpu.sr), (0, 0xf1));
}

#[test]
fn products_replace_only_the_requested_accumulator_halves() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    cpu.sr = 0x3f3;
    cpu.r[1] = 0xffff_fffe;
    cpu.r[2] = 0x8000_0003;
    for (op, cycles, hi, lo) in [
        (0x212e, 1, 7, 0x2_fffa),
        (0x212f, 1, 7, 0xffff_fffa),
        (0x0127, 2, 7, 0xffff_fffa),
        (0x312d, 2, 0, 0xffff_fffa),
        (0x3125, 2, 0x8000_0001, 0xffff_fffa),
        (0x0028, 1, 0, 0),
    ] {
        cpu.mach = 7;
        cpu.macl = 8;
        assert_eq!(run(&mut cpu, &mut bus, op), Ok(cycles));
        assert_eq!((cpu.mach, cpu.macl, cpu.sr), (hi, lo, 0x3f3), "{op:04x}");
    }
    cpu.r[1] = 0x8000_0000;
    cpu.r[2] = 2;
    assert_eq!(run(&mut cpu, &mut bus, 0x312d), Ok(2));
    assert_eq!((cpu.mach, cpu.macl), (u32::MAX, 0));
}

#[test]
fn mac_postincrements_aliased_register_twice_and_wraps_across_halves() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0xfffe_0003, 3, 2]);
    cpu.sr = 0x3f1;
    assert_eq!(run(&mut cpu, &mut bus, 0x411f), Ok(3));
    assert_eq!((cpu.r[1], cpu.mach, cpu.macl), (4, u32::MAX, 0xffff_fffa));
    assert_eq!(run(&mut cpu, &mut bus, 0x011f), Ok(3));
    assert_eq!((cpu.r[1], cpu.mach, cpu.macl, cpu.sr), (12, 0, 0, 0x3f1));
}

#[test]
fn mac_word_saturates_signed_low_half_without_touching_high_half() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0x0002_0003, 0xfffe_0003]);
    cpu.mach = 0x1234_5678;
    cpu.sr = 0x3f3;
    for (addr, initial, expected) in [
        (0, 0x7fff_fffc, 0x7fff_ffff),
        (4, 0x8000_0002, 0x8000_0000),
        (4, 5, u32::MAX),
    ] {
        cpu.r[1] = addr;
        cpu.r[2] = addr + 2;
        cpu.macl = initial;
        assert_eq!(run(&mut cpu, &mut bus, 0x412f), Ok(3));
        assert_eq!((cpu.r[1], cpu.r[2]), (addr + 2, addr + 4));
        assert_eq!((cpu.mach, cpu.macl, cpu.sr), (0x1234_5678, expected, 0x3f3));
    }
}

#[test]
fn mac_long_matches_pinned_asymmetric_48_bit_saturation() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[0x8000_0000, 0x10001, u32::MAX, 1]);
    cpu.sr = 0xf2;
    for (addr, high, low, result_high, result_low) in [
        (0, 0, 0, 0x8000, 0),               // Below -2^47
        (8, 0, 0, u32::MAX, u32::MAX),      // In-range negatives retain sign extension
        (8, u32::MAX, 0, 0x7fff, u32::MAX), // Initial MACH is zero-extended from 16 bits
        (8, 0xabcd_0001, 0, 0, u32::MAX),
    ] {
        cpu.r[1] = addr;
        cpu.mach = high;
        cpu.macl = low;
        assert_eq!(run(&mut cpu, &mut bus, 0x011f), Ok(3));
        assert_eq!(
            (cpu.mach, cpu.macl, cpu.sr),
            (result_high, result_low, 0xf2)
        );
    }
}

#[test]
fn failed_second_mac_read_advances_only_the_first_address() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[1]);
    cpu.macl = 9;
    for (op, stride) in [(0x012f, 4), (0x412f, 2)] {
        cpu.r[1] = 0;
        cpu.r[2] = 4;
        assert!(run(&mut cpu, &mut bus, op).is_err());
        assert_eq!((cpu.r[1], cpu.r[2], cpu.macl), (stride, 4, 9));
    }
}

#[test]
fn fallback_rejects_aliases_and_other_dispatchers_opcodes() {
    let mut cpu = Cpu::reset(0, 0);
    let mut bus = test_bus(&[]);
    for op in [
        0x0108, 0x0059, 0x0069, 0x4040, 0x0009, 0x401b, 0x6003, 0xcc00, 0xffff,
    ] {
        assert_eq!(
            run(&mut cpu, &mut bus, op),
            Err("unsupported SH-2 diagnostic opcode")
        );
    }
}
