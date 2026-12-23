//! Changed for Retroflux: Rust data transfers for the diagnostic SH-2.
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

use super::{Bus, Cpu, FLAGS};

#[cfg(test)]
mod tests;

fn load(bus: &mut Bus<'_>, address: u32, bytes: u32) -> Result<u32, &'static str> {
    match bytes {
        1 => Ok(i32::from(bus.byte(address)? as i8) as u32),
        2 => Ok(i32::from(bus.word(address)? as i16) as u32),
        4 => bus.long(address),
        _ => unreachable!(),
    }
}

fn store(bus: &mut Bus<'_>, address: u32, bytes: u32, value: u32) -> Result<(), &'static str> {
    match bytes {
        1 => bus.store_byte(address, value as u8),
        2 => bus.store_word(address, value as u16),
        4 => bus.store_long(address, value),
        _ => unreachable!(),
    }
}

impl Cpu {
    #[inline(always)]
    pub(super) fn transfer(
        &mut self,
        bus: &mut Bus<'_>,
        op: u16,
        n: usize,
        m: usize,
    ) -> Result<u32, &'static str> {
        let source = self.r[m];
        let disp4 = u32::from(op & 15);
        let disp8 = u32::from(op & 255);
        let bytes = 1 << (op & 3);
        match (op >> 12, n, op & 15) {
            (0, _, 4..=6) => store(bus, self.r[n].wrapping_add(self.r[0]), bytes, source)?,
            (0, _, 0xc..=0xe) => self.r[n] = load(bus, source.wrapping_add(self.r[0]), bytes)?,
            (1, _, _) => bus.store_long(self.r[n].wrapping_add(disp4 * 4), source)?,
            (2, _, 0..=2) => store(bus, self.r[n], bytes, source)?,
            (2, _, 4..=6) => {
                // For MOV Rn,@-Rn the data is the original address.
                let address = self.r[n].wrapping_sub(bytes);
                store(bus, address, bytes, source)?;
                self.r[n] = address;
            }
            (5, _, _) => self.r[n] = bus.long(source.wrapping_add(disp4 * 4))?,
            (6, _, 3) => self.r[n] = source,
            (6, _, 0..=2 | 4..=6) => {
                self.r[n] = load(bus, source, bytes)?;
                if op & 4 != 0 && m != n {
                    self.r[m] = source.wrapping_add(bytes);
                }
            }
            (8, 0 | 1 | 4 | 5, _) | (0xc, 0..=2 | 4..=6, _) => {
                // The second nibble selects direction and width, not a register.
                let bytes = 1 << (n & 3);
                let address = if op >> 12 == 8 {
                    source.wrapping_add(disp4 * bytes)
                } else {
                    self.gbr.wrapping_add(disp8 * bytes)
                };
                if n < 4 {
                    store(bus, address, bytes, self.r[0])?;
                } else {
                    self.r[0] = load(bus, address, bytes)?;
                }
            }
            (9, _, _) => self.r[n] = load(bus, self.pc.wrapping_add(2 + disp8 * 2), 2)?,
            (0xc, 7, _) | (0xd, _, _) => {
                let base = self.pc.wrapping_add(2) & !3;
                let address = base.wrapping_add(disp8 * 4);
                if op >> 12 == 0xc {
                    self.r[0] = address;
                } else {
                    self.r[n] = bus.long(address)?;
                }
            }
            (0xe, _, _) => self.r[n] = i32::from(op as i8) as u32,
            (4, _, 0xb) if m == 1 => {
                let value = bus.byte(self.r[n])?;
                bus.store_byte(self.r[n], value | 0x80)?;
                self.condition(value == 0);
                return Ok(4);
            }
            (0xc, 0xc..=0xf, _) => {
                let address = self.gbr.wrapping_add(self.r[0]);
                let value = bus.byte(address)?;
                let imm = op as u8;
                match n {
                    0xc => self.condition(value & imm == 0),
                    0xd => bus.store_byte(address, value & imm)?,
                    0xe => bus.store_byte(address, value ^ imm)?,
                    _ => bus.store_byte(address, value | imm)?,
                }
                return Ok(3);
            }
            (0, _, 2 | 0xa) | (4, _, 2 | 3 | 6 | 7 | 0xa | 0xe) if m <= 2 => {
                return self.special_transfer(bus, op & 0xf00f, n, m);
            }
            _ => return self.alu(bus, op, n, m),
        }
        Ok(1)
    }

    fn special_transfer(
        &mut self,
        bus: &mut Bus<'_>,
        form: u16,
        n: usize,
        selector: usize,
    ) -> Result<u32, &'static str> {
        let control = matches!(form, 0x0002 | 0x4003 | 0x4007 | 0x400e);
        let register = match (control, selector) {
            (true, 0) => &mut self.sr,
            (true, 1) => &mut self.gbr,
            (true, 2) => &mut self.vbr,
            (false, 0) => &mut self.mach,
            (false, 1) => &mut self.macl,
            (false, 2) => &mut self.pr,
            _ => unreachable!(),
        };
        match form {
            0x0002 | 0x000a => self.r[n] = *register,
            0x4002 | 0x4003 => {
                let address = self.r[n].wrapping_sub(4);
                bus.store_long(address, *register)?;
                self.r[n] = address;
                return Ok(if control { 2 } else { 1 });
            }
            0x4006 | 0x4007 | 0x400a | 0x400e => {
                let indirect = matches!(form, 0x4006 | 0x4007);
                let value = if indirect {
                    let value = bus.long(self.r[n])?;
                    self.r[n] = self.r[n].wrapping_add(4);
                    value
                } else {
                    self.r[n]
                };
                *register = if control && selector == 0 {
                    value & FLAGS
                } else {
                    value
                };
                return Ok(if control && indirect { 3 } else { 1 });
            }
            _ => unreachable!(),
        }
        Ok(1)
    }
}
