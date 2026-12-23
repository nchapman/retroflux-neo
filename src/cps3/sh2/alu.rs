//! Changed for Retroflux: Rust SH-2 integer and multiply-accumulate operations.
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

use super::{Bus, Cpu};
use retroflux_cpu::Word;

#[cfg(test)]
mod tests;

const T: u32 = 1;
const S: u32 = 2;
const Q: u32 = 0x100;
const M: u32 = 0x200;

impl Cpu {
    #[inline(always)]
    pub(super) fn alu(
        &mut self,
        bus: &mut Bus<'_>,
        op: u16,
        n: usize,
        m: usize,
    ) -> Result<u32, &'static str> {
        let imm = u32::from(op as u8);
        let signed = i32::from(op as i8) as u32;
        match op {
            0x0008 => self.condition(false),
            0x0018 => self.condition(true),
            0x0019 => self.sr &= !(Q | M | T),
            0x0028 => self.set_mac(0),
            0x7000..=0x7fff => self.r[n] = self.r[n].wrapping_add(signed),
            0x8800..=0x88ff => self.condition(self.r[0] == signed),
            0xc800..=0xc8ff => self.condition(self.r[0] & imm == 0),
            0xc900..=0xc9ff => self.r[0] &= imm,
            0xca00..=0xcaff => self.r[0] ^= imm,
            0xcb00..=0xcbff => self.r[0] |= imm,
            _ => return self.register_alu(bus, op, n, m),
        }
        Ok(1)
    }

    fn register_alu(
        &mut self,
        bus: &mut Bus<'_>,
        op: u16,
        n: usize,
        m: usize,
    ) -> Result<u32, &'static str> {
        let dst = self.r[n];
        let src = self.r[m];
        let t = self.sr & T != 0;
        match op & 0xf00f {
            0x0007 => {
                self.macl = dst.wrapping_mul(src);
                return Ok(2);
            }
            0x000f | 0x400f => {
                self.mac(bus, n, m, op & 0x4000 == 0)?;
                return Ok(3);
            }
            0x2007 => {
                self.sr = (self.sr & !(Q | M)) | ((dst >> 31) * Q) | ((src >> 31) * M);
                self.condition(dst.high_bit() != src.high_bit());
            }
            0x2008 => self.condition(dst & src == 0),
            0x2009 => self.r[n] &= src,
            0x200a => self.r[n] ^= src,
            0x200b => self.r[n] |= src,
            0x200c => self.condition((dst ^ src).to_ne_bytes().contains(&0)),
            0x200d => self.r[n] = (dst >> 16) | (src << 16),
            0x200e => self.macl = (dst & 0xffff) * (src & 0xffff),
            0x200f => self.macl = (i32::from(dst as i16) * i32::from(src as i16)) as u32,
            0x3000 => self.condition(dst == src),
            0x3002 => self.condition(dst >= src),
            0x3003 => self.condition(dst as i32 >= src as i32),
            0x3004 => self.div1(n, m),
            0x3005 => {
                self.set_mac(u64::from(dst) * u64::from(src));
                return Ok(2);
            }
            0x3006 => self.condition(dst > src),
            0x3007 => self.condition(dst as i32 > src as i32),
            0x3008 => self.r[n] = dst.wrapping_sub(src),
            0x300a => self.write_flagged(n, dst.borrowing_sub(src, t)),
            0x300b => self.write_flagged(n, dst.overflowing_signed_sub(src)),
            0x300c => self.r[n] = dst.wrapping_add(src),
            0x300d => {
                self.set_mac((i64::from(dst as i32) * i64::from(src as i32)) as u64);
                return Ok(2);
            }
            0x300e => self.write_flagged(n, dst.carrying_add(src, t)),
            0x300f => self.write_flagged(n, dst.overflowing_signed_add(src)),
            0x6007 => self.r[n] = !src,
            0x6008 => self.r[n] = (src & 0xffff_0000) | u32::from((src as u16).swap_bytes()),
            0x6009 => self.r[n] = src.rotate_left(16),
            0x600a => self.write_flagged(n, 0u32.borrowing_sub(src, t)),
            0x600b => self.r[n] = src.wrapping_neg(),
            0x600c => self.r[n] = src & 0xff,
            0x600d => self.r[n] = src & 0xffff,
            0x600e => self.r[n] = i32::from(src as i8) as u32,
            0x600f => self.r[n] = i32::from(src as i16) as u32,
            _ => self.unary_alu(op, n)?,
        }
        Ok(1)
    }

    fn write_flagged(&mut self, n: usize, (value, flag): (u32, bool)) {
        self.r[n] = value;
        self.condition(flag);
    }

    fn unary_alu(&mut self, op: u16, n: usize) -> Result<(), &'static str> {
        let value = self.r[n];
        let high = value.high_bit();
        let low = value & 1 != 0;
        let t = self.sr & T;
        match op & 0xf0ff {
            0x0029 => self.r[n] = t,
            0x4000 | 0x4020 => self.write_flagged(n, (value << 1, high)),
            0x4001 => self.write_flagged(n, (value >> 1, low)),
            0x4004 => self.write_flagged(n, (value.rotate_left(1), high)),
            0x4005 => self.write_flagged(n, (value.rotate_right(1), low)),
            0x4008 => self.r[n] <<= 2,
            0x4009 => self.r[n] >>= 2,
            0x4010 => self.write_flagged(n, (value.wrapping_sub(1), value == 1)),
            0x4011 => self.condition(!high),
            0x4015 => self.condition(value as i32 > 0),
            0x4018 => self.r[n] <<= 8,
            0x4019 => self.r[n] >>= 8,
            0x4021 => self.write_flagged(n, (((value as i32) >> 1) as u32, low)),
            0x4024 => self.write_flagged(n, ((value << 1) | t, high)),
            0x4025 => self.write_flagged(n, ((value >> 1) | (t << 31), low)),
            0x4028 => self.r[n] <<= 16,
            0x4029 => self.r[n] >>= 16,
            _ => return Err("unsupported SH-2 diagnostic opcode"),
        }
        Ok(())
    }

    fn div1(&mut self, n: usize, m: usize) {
        let old_q = self.sr & Q != 0;
        let divisor_sign = self.sr & M != 0;
        let high = self.r[n].high_bit();
        // The divisor sees the shifted dividend when both registers coincide.
        self.r[n] = (self.r[n] << 1) | (self.sr & T);
        let (value, wrap) = if old_q == divisor_sign {
            self.r[n].overflowing_sub(self.r[m])
        } else {
            self.r[n].overflowing_add(self.r[m])
        };
        self.r[n] = value;
        // Either a carry or a borrow flips the shifted-out bit before M.
        let q = high ^ wrap ^ divisor_sign;
        self.sr = (self.sr & !Q) | (u32::from(q) * Q);
        self.condition(q == divisor_sign);
    }

    fn set_mac(&mut self, value: u64) {
        self.mach = (value >> 32) as u32;
        self.macl = value as u32;
    }

    fn mac(
        &mut self,
        bus: &mut Bus<'_>,
        n: usize,
        m: usize,
        long: bool,
    ) -> Result<(), &'static str> {
        // FBNeo consumes @Rn+ first. With n == m the second read is adjacent.
        let mut read = |reg: &mut u32| -> Result<i64, &'static str> {
            let value = if long {
                i64::from(bus.long(*reg)? as i32)
            } else {
                i64::from(bus.word(*reg)? as i16)
            };
            *reg = reg.wrapping_add(if long { 4 } else { 2 });
            Ok(value)
        };
        let product = read(&mut self.r[n])? * read(&mut self.r[m])?;
        if self.sr & S == 0 {
            let acc = (u64::from(self.mach) << 32) | u64::from(self.macl);
            self.set_mac(acc.wrapping_add_signed(product));
        } else if long {
            // The pinned core zero-extends MACH's low half on input. Only
            // negative saturation clears the sign extension on output.
            let acc = (i64::from(self.mach & 0xffff) << 32) | i64::from(self.macl);
            let sum = acc + product;
            self.set_mac(if sum < -(1 << 47) {
                1 << 47
            } else {
                sum.min((1 << 47) - 1) as u64
            });
        } else {
            self.macl = (self.macl as i32).saturating_add(product as i32) as u32;
        }
        Ok(())
    }
}
