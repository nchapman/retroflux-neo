//! Changed for Retroflux: Rust instruction interpreter for linear test ROMs.
//! Source: FBNeo 88e7f4a5, src/cpu/sh2/sh2.cpp. See docs/reference.md.
//! Includes on-chip timers, IRQ arbitration and DMAC, not cache. Unsupported operations stop the probe.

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

mod alu;
mod on_chip;
#[cfg(test)]
mod tests;
mod transfer;

use super::board::Bus;
#[cfg(test)]
use super::board::test_bus;
pub(super) use on_chip::OnChip;
use retroflux_cpu::decoder;

const FLAGS: u32 = 0x3f3;
const MASK: u32 = 0xc7ff_ffff;

pub(super) struct Cpu {
    r: [u32; 16],
    pc: u32,
    slot: Option<u32>,
    sr: u32,
    vbr: u32,
    pr: u32,
    gbr: u32,
    mach: u32,
    macl: u32,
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
            gbr: 0,
            mach: 0,
            macl: 0,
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
        // The vector table can overlap the stack in work RAM.
        *bus.stack_frame(sp)? = [self.pc, self.sr];
        self.r[15] = sp;
        self.pc = bus.long(self.vbr.wrapping_add(vector * 4))? & MASK;
        Ok(())
    }

    // External lines are level-triggered. Entry itself is not charged
    // cycles by Sh2Run and cannot separate a branch from its delay slot.
    pub fn interrupt(&mut self, bus: &mut Bus<'_>) -> Result<(), &'static str> {
        let (level, vector) = bus.on_chip.interrupt(bus.level());
        if self.slot.is_none() && level > ((self.sr >> 4) & 15) {
            self.exception(bus, vector)?;
            self.sr = (self.sr & !0xf0) | (level << 4);
        }
        Ok(())
    }

    // Keep step → execute → transfer → alu in one dispatch path. Out-of-line
    // fallbacks cost about 30% on both generated board loops on arm64.
    #[inline(always)]
    pub fn step(&mut self, bus: &mut Bus<'_>) -> Result<u32, &'static str> {
        let cycles = self.instruction(bus)?;
        // Sh2Run checks IRQs before the watchdog, one DMA unit, then FRT.
        // A new completion is therefore sampled after the next instruction.
        self.interrupt(bus)?;
        bus.retire(cycles)?;
        Ok(cycles)
    }

    #[inline(always)]
    fn instruction(&mut self, bus: &mut Bus<'_>) -> Result<u32, &'static str> {
        let op = bus.fetch(self.next_pc())?;
        let position = (self.pc, self.slot);
        if self.slot.take().is_none() {
            self.pc = self.pc.wrapping_add(2);
        } else if Self::branch(op).is_some() {
            // Illegal slot: stack the branch destination, not the slot address.
            self.exception(bus, 6)?;
            return Ok(1);
        }
        self.execute(bus, op).inspect_err(|_| {
            // Keep the faulting address for diagnosis. The board still requires
            // reset: register and bus side effects are not rolled back.
            (self.pc, self.slot) = position;
        })
    }

    // Only control transfers get named here: the same checked map identifies
    // forbidden delay-slot instructions, including untaken branches and TRAPA.
    #[inline(always)]
    #[decoder(16, identify = branch)]
    fn execute(&mut self, bus: &mut Bus<'_>, op: u16) -> Result<u32, &'static str> {
        let origin = self.pc.wrapping_add(2);
        match op {
            Relative("101 link:bool disp:s12") => {
                if link {
                    self.pr = origin;
                }
                self.jump(origin.wrapping_add(disp << 1));
                Ok(2)
            }
            RegisterRelative("0000 reg:r4 00 plain:bool 00011") => {
                if !plain {
                    self.pr = origin;
                }
                self.jump(origin.wrapping_add(self.r[reg]));
                Ok(2)
            }
            Indirect("0100 reg:r4 00 plain:bool 01011") => {
                if !plain {
                    self.pr = origin;
                }
                self.jump(self.r[reg]);
                // In the pinned interpreter JMP has no extra cycle, unlike JSR.
                Ok(if plain { 1 } else { 2 })
            }
            Conditional("1000 1 delayed:bool invert:bool 1 disp:s8") => {
                if (self.sr & 1 != 0) == invert {
                    return Ok(1);
                }
                let target = origin.wrapping_add(disp << 1);
                if delayed {
                    self.jump(target);
                    Ok(2)
                } else {
                    self.pc = target & MASK;
                    Ok(3)
                }
            }
            Return(0x000b) => {
                self.jump(self.pr);
                Ok(2)
            }
            ReturnException(0x002b) => {
                let sp = self.r[15];
                let [target, flags] = *bus.stack_frame(sp)?;
                self.jump(target);
                self.sr = flags & FLAGS;
                self.r[15] = sp.wrapping_add(8);
                Ok(4)
            }
            Trap("11000011 vector:u8") => {
                self.exception(bus, vector)?;
                Ok(8)
            }
            _ => match op {
                0x0009 => Ok(1),
                0x001b => {
                    // SLEEP retries at the same PC until an exception intervenes.
                    self.pc = self.pc.wrapping_sub(2);
                    Ok(3)
                }
                _ => self.transfer(
                    bus,
                    op,
                    usize::from(op >> 8 & 15),
                    usize::from(op >> 4 & 15),
                ),
            },
        }
    }
}
