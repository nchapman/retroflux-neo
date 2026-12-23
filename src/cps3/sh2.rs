//! Changed for Retroflux: partial Rust interpreter for linear test ROMs.
//! Source: FBNeo 88e7f4a5, src/cpu/sh2/sh2.cpp. See docs/reference.md.
//! No on-chip timers, cache or DMAC. Unsupported operations stop the probe.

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

use super::board::Bus;

const FLAGS: u32 = 0x3f3;
const MASK: u32 = 0xc7ff_ffff;

pub(super) struct Cpu {
    r: [u32; 16],
    pc: u32,
    slot: Option<u32>,
    sr: u32,
    vbr: u32,
    pr: u32,
}

impl Cpu {
    pub fn reset(pc: u32, sp: u32) -> Self {
        let mut r = [0; 16];
        r[15] = sp;
        Self {
            r,
            pc: pc & MASK,
            slot: None,
            sr: 0xf0,
            vbr: 0,
            pr: 0,
        }
    }

    pub fn next_pc(&self) -> u32 {
        self.slot.unwrap_or(self.pc) & MASK
    }

    fn condition(&mut self, value: bool) {
        self.sr = (self.sr & !1) | u32::from(value);
    }

    fn jump(&mut self, target: u32) {
        self.slot = Some(self.pc);
        self.pc = target & MASK;
    }

    fn exception(&mut self, bus: &mut Bus<'_>, vector: u32) -> Result<(), &'static str> {
        let sp = self.r[15].wrapping_sub(8);
        let handler = bus.long(self.vbr.wrapping_add(vector * 4))?;
        *bus.stack_frame(sp)? = [self.pc, self.sr];
        self.r[15] = sp;
        self.pc = handler & MASK;
        Ok(())
    }

    // External lines are level-triggered. Entry itself is not charged
    // cycles by Sh2Run and cannot separate a branch from its delay slot.
    pub fn interrupt(&mut self, bus: &mut Bus<'_>) -> Result<(), &'static str> {
        let level = bus.level();
        if self.slot.is_none() && level > ((self.sr >> 4) & 15) {
            self.exception(bus, 64 + level / 2)?;
            self.sr = (self.sr & !0xf0) | (level << 4);
        }
        Ok(())
    }

    pub fn step(&mut self, bus: &mut Bus<'_>) -> Result<u32, &'static str> {
        let op = bus.fetch(self.next_pc())?;
        if op == 0x002b && self.slot.is_none() {
            let sp = self.r[15];
            let [target, flags] = *bus.stack_frame(sp)?;
            self.pc = self.pc.wrapping_add(2);
            self.jump(target);
            self.sr = flags & FLAGS;
            self.r[15] = sp.wrapping_add(8);
            return Ok(4);
        }
        if self.slot.take().is_none() {
            self.pc = self.pc.wrapping_add(2);
        } else if matches!(
            op,
            0x000b | 0x002b | 0x8900..=0x89ff | 0x8b00..=0x8bff | 0xa000..=0xbfff
        ) {
            // The saved PC for an illegal slot is the branch destination.
            self.exception(bus, 6)?;
            return Ok(1);
        }
        let n = usize::from((op >> 8) & 15);
        let m = usize::from((op >> 4) & 15);
        let displacement = u32::from(op & 255);
        let immediate = i32::from(op as i8) as u32;
        match op {
            0x0009 => (),
            0x000b => {
                self.jump(self.pr);
                return Ok(2);
            }
            0x7000..=0x7fff => self.r[n] = self.r[n].wrapping_add(immediate),
            0x8900..=0x89ff | 0x8b00..=0x8bff => {
                if (self.sr & 1 != 0) == (op & 0x200 == 0) {
                    self.pc = self.pc.wrapping_add(2).wrapping_add(immediate << 1) & MASK;
                    return Ok(3);
                }
            }
            0x9000..=0x9fff => {
                let address = self.pc.wrapping_add(2 + displacement * 2);
                self.r[n] = i32::from(bus.word(address)? as i16) as u32;
            }
            0xa000..=0xbfff => {
                let delta = i32::from(((op << 4) as i16) >> 4) * 2;
                let origin = self.pc.wrapping_add(2);
                if op & 0x1000 != 0 {
                    self.pr = origin;
                }
                self.jump(origin.wrapping_add_signed(delta));
                return Ok(2);
            }
            0xd000..=0xdfff => {
                let base = self.pc.wrapping_add(2) & !3;
                self.r[n] = bus.long(base.wrapping_add(displacement * 4))?;
            }
            0xe000..=0xefff => self.r[n] = immediate,
            _ => self.register_op(bus, op, n, m)?,
        }
        Ok(1)
    }

    fn register_op(
        &mut self,
        bus: &mut Bus<'_>,
        op: u16,
        n: usize,
        m: usize,
    ) -> Result<(), &'static str> {
        let source = self.r[m];
        match op & 0xf00f {
            0x2001 => bus.store_word(self.r[n], source as u16)?,
            0x2002 => bus.store_long(self.r[n], source)?,
            0x2008 => self.condition(self.r[n] & source == 0),
            0x3000 => self.condition(self.r[n] == source),
            0x300c => self.r[n] = self.r[n].wrapping_add(source),
            0x400e if m == 0 => self.sr = self.r[n] & FLAGS,
            0x400e if m == 2 => self.vbr = self.r[n],
            0x4000 if m == 1 => {
                self.r[n] = self.r[n].wrapping_sub(1);
                self.condition(self.r[n] == 0);
            }
            0x6001 | 0x6005 => {
                self.r[n] = i32::from(bus.word(source)? as i16) as u32;
                if op & 4 != 0 && m != n {
                    self.r[m] = source.wrapping_add(2);
                }
            }
            0x6002 | 0x6006 => {
                self.r[n] = bus.long(source)?;
                if op & 4 != 0 && m != n {
                    self.r[m] = source.wrapping_add(4);
                }
            }
            0x6003 => self.r[n] = source,
            _ => return Err("unsupported SH-2 diagnostic opcode"),
        }
        Ok(())
    }
}
