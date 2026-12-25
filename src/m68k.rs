//! MC68000, ported from Genesis Plus GX core/m68k (Musashi 3.32,
//! Karl Stenerud, modified by Eke-Eke), 51348f65738b0c75f4b8b4488fbc67645e3769af.
//! Rust decoder and per-instance state; see m68k/NOTICE for license terms.
//! Neo-local fork of retroflux-genesis 4713de3f1a4f70e5087cd4d49ed01344845599e6
//! (this file and m68k/*). NOTICE and its embedding are unchanged.
//! Execution policy, EA transfers, instruction timing, exceptions, state and
//! tests adapted for FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/cpu/{m68k,m68000_intf.cpp}. No native backend. Times are CPU cycles;
//! all accesses within an instruction share its dispatch timestamp.

mod alu;
mod control;
mod decode;
mod dispatch;
mod ea;
mod input_poll;
mod stream;
#[cfg(test)]
mod tests;
mod timing;
mod trace;
pub(crate) use trace::BackEdge;

use ea::{Ea, Size, Size::*};
use retroflux_state::{Reader, State, Writer};

#[used]
static MUSASHI_NOTICE: &[u8; include_bytes!("m68k/NOTICE").len()] = include_bytes!("m68k/NOTICE");

pub(crate) trait Bus {
    #[cfg(feature = "diagnostics")]
    fn trace_pc(&mut self, _pc: Option<u32>) {}
    fn read8(&mut self, at: u64, addr: u32) -> u8;
    fn read16(&mut self, at: u64, addr: u32) -> u16;
    fn write8(&mut self, at: u64, addr: u32, value: u8);
    fn write16(&mut self, at: u64, addr: u32, value: u16);
    // Sek selects a mapping once for a long transfer. Flat buses may
    // decompose it into the two ordered 68000 word cycles.
    fn read32(&mut self, at: u64, addr: u32) -> u32 {
        let high = u32::from(self.read16(at, addr));
        high << 16 | u32::from(self.read16(at, (addr + 2) & ADDRESS))
    }
    fn write32(&mut self, at: u64, addr: u32, value: u32) {
        self.write16(at, addr, (value >> 16) as u16);
        self.write16(at, (addr + 2) & ADDRESS, value as u16);
    }

    // MAP_READ overlays need not affect the underlying MAP_FETCH mapping.
    fn fetch8(&mut self, at: u64, addr: u32) -> u8 {
        self.read8(at, addr)
    }
    fn fetch16(&mut self, at: u64, addr: u32) -> u16 {
        self.read16(at, addr)
    }
    fn fetch32(&mut self, at: u64, addr: u32) -> u32 {
        let high = u32::from(self.fetch16(at, addr));
        high << 16 | u32::from(self.fetch16(at, (addr + 2) & ADDRESS))
    }

    // Memory-mapped timer writes can shorten the current SekRun.
    fn checkpoint(&self) -> u64 {
        u64::MAX
    }
    fn on_checkpoint(&mut self) {}
    fn adjusted_end(&self, end: u64) -> u64 {
        end
    }

    // A stable byte through an exclusive deadline, and a data-independent
    // strobe whose only observable effect is its final timestamp.
    // A write-only streaming port cannot change code mappings, scheduler
    // deadlines, or any memory returned by stable_word.
    fn stream_port(&self, _addr: u32) -> bool {
        false
    }
    fn stream_write(&mut self, at: u64, addr: u32, value: u16) {
        self.write16(at, addr, value);
    }
    fn stable_input(&self, _addr: u32) -> Option<(u8, u64)> {
        None
    }
    fn repeat_strobe(&mut self, _addr: u32, _last: u64) -> Option<()> {
        None
    }

    // Only for side-effect-free fetches and operands that cannot change
    // until the next scheduler boundary. Other buses opt out by default.
    fn stable_word(&self, _addr: u32) -> Option<u16> {
        None
    }
    // Opt in only for code that cannot change through any trace_data
    // transfer. Such transfers must be ordinary RAM with no device effects.
    // Different fixed ROM mappings within a run must have distinct keys.
    fn trace_key(&self) -> Option<u8> {
        None
    }
    fn trace_word(&self, _addr: u32) -> Option<u16> {
        None
    }
    fn trace_data(&self, _addr: u32, _bytes: u32) -> bool {
        false
    }
    fn irq(&self) -> u8;
    fn acknowledge(&mut self, level: u8);
}

const ADDRESS: u32 = 0xff_ffff;
const SP: usize = 15;
const S: u16 = 0x2000;
const X: u16 = 16;
const N: u16 = 8;
const Z: u16 = 4;
const V: u16 = 2;
const C: u16 = 1;
const CCR: u16 = X | N | Z | V | C;

pub(crate) struct M68k {
    pub(crate) ticks: u64,
    // D0..D7, A0..A7. A7 always holds the active stack pointer.
    r: [u32; 16],
    other_sp: u32,
    pc: u32,
    sr: u16,
    pref_addr: u32,
    pref_word: u16,
    stopped: bool,
    irq_level: u8,
}

impl Default for M68k {
    fn default() -> Self {
        Self {
            ticks: 0,
            r: [0; 16],
            other_sp: 0,
            pc: 0,
            // Musashi initializes its inverted zero flag to zero.
            sr: Z,
            pref_addr: u32::MAX,
            pref_word: 0,
            stopped: false,
            irq_level: 0,
        }
    }
}

impl State for M68k {
    const SIZE: usize = u64::SIZE + 19 * u32::SIZE + 2 * u16::SIZE + bool::SIZE + u8::SIZE;
    fn encode(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&self.ticks)?;
        w.write(&self.r)?;
        w.write(&self.other_sp)?;
        w.write(&self.pc)?;
        w.write(&self.sr)?;
        w.write(&self.pref_addr)?;
        w.write(&self.pref_word)?;
        w.write(&self.stopped)?;
        w.write(&self.irq_level)
    }

    fn decode(r: &mut Reader<'_>) -> retroflux_state::Result<Self> {
        let cpu = Self {
            ticks: r.read()?,
            r: r.read()?,
            other_sp: r.read()?,
            pc: r.read()?,
            sr: r.read()?,
            pref_addr: r.read()?,
            pref_word: r.read()?,
            stopped: r.read()?,
            irq_level: r.read()?,
        };
        if cpu.sr & !0xa71f != 0 || cpu.irq_level > 7 {
            return Err(retroflux_state::Error::new(
                r.position(),
                retroflux_state::Kind::Invariant("invalid MC68000 state"),
            ));
        }
        Ok(cpu)
    }
}

#[derive(Debug)]
enum Fault {
    Illegal,
    DivideByZero,
    Check,
    TrapV,
    Privilege,
    LineA,
    LineF,
    Trap(u8),
}
type Exec = Result<(), Fault>;

impl M68k {
    pub(crate) fn reset(&mut self, bus: &mut impl Bus) {
        #[cfg(feature = "diagnostics")]
        bus.trace_pc(None);
        self.stopped = false;
        self.irq_level = 0;
        self.set_sr((self.sr & CCR) | 0x2700);
        self.pref_addr = u32::MAX;
        self.pc = 0;
        self.r[SP] = self.immediate(bus, Long);
        self.pc = self.immediate(bus, Long);
    }

    pub(crate) fn pc(&self) -> u32 {
        self.pc
    }

    pub(crate) fn stack(&self) -> u32 {
        self.r[SP]
    }

    /// One m68k_execute(1) boundary. A pending interrupt consumes 44 cycles,
    /// but the do-while dispatcher still retires the first handler opcode.
    #[cfg(test)]
    pub(crate) fn step(&mut self, bus: &mut impl Bus) {
        self.run_slice(bus, self.ticks + 1);
    }

    /// Sample the IRQ line once per execute call (and on explicit SR loads).
    /// An interrupt at entry still retires the first handler instruction.
    #[cfg(test)]
    pub(crate) fn run_slice(&mut self, bus: &mut impl Bus, end: u64) {
        self.run_cached(bus, end, &mut BackEdge::default());
    }

    pub(crate) fn run_cached(&mut self, bus: &mut impl Bus, mut end: u64, hot: &mut BackEdge) {
        debug_assert!(end > self.ticks);
        self.check_irq(bus);
        if self.stopped {
            #[cfg(feature = "diagnostics")]
            bus.trace_pc(None);
            self.ticks = end;
            return;
        }
        // The shared table has one zero-cost transfer. Don't resample IRQs
        // between it and the next opcode. Return a stall to the board if a
        // whole pass through the address space fails to consume any time.
        let mut first = self.pc & ADDRESS;
        let mut checkpoint = bus.checkpoint();
        loop {
            let before = self.ticks;
            self.dispatch(bus, end, hot);
            end = bus.adjusted_end(end);
            if self.ticks >= end.min(checkpoint) {
                if self.ticks >= end {
                    return;
                }
                bus.on_checkpoint();
                checkpoint = u64::MAX;
            }
            if self.ticks != before {
                first = self.pc & ADDRESS;
            } else if self.pc & ADDRESS == first {
                return;
            }
        }
    }

    #[inline(always)]
    fn dispatch(&mut self, bus: &mut impl Bus, end: u64, hot: &mut trace::BackEdge) {
        let pc = self.pc;
        #[cfg(feature = "diagnostics")]
        bus.trace_pc(Some(pc & ADDRESS));
        let op = self.fetch(bus);
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.dispatch += 1);
        let Some(base) = timing::cycles(op) else {
            self.handle_fault(bus, pc, Fault::Illegal, 0);
            return;
        };
        if let Err(fault) = self.execute_common(bus, op, base, end, hot) {
            self.handle_fault(bus, pc, fault, base);
            return;
        }
        self.ticks = self.ticks.wrapping_add(u64::from(base));
    }

    // At a taken branch, prove the next iteration is a fixed point:
    // NOP*; TST.B/W, CMP.W into Dn or BTST immediate; Bcc.S/W.
    // No address updates or writes.
    // Check the actual mapped words (the first iteration may have executed
    // stale prefetch), including speculative fetch beyond the branch.
    fn fold_poll(
        &mut self,
        bus: &mut impl Bus,
        branch: u32,
        op: u16,
        base: u8,
        end: u64,
    ) -> Option<()> {
        if cfg!(feature = "diagnostics")
            || op >> 8 == 0x61
            || branch - self.pc > 32
            || bus.stable_word(branch)? != op
        {
            return None;
        }
        let mut next = branch.checked_add(2)?;
        if op as u8 == 0 {
            // A taken word branch consumes its extension and prefetches
            // one word farther. Verify the mapped displacement as well.
            let displacement = bus.stable_word(next)? as i16;
            if next.wrapping_add_signed(i32::from(displacement)) != self.pc {
                return None;
            }
            next = next.checked_add(2)?;
        }
        if self.pref_addr != next || bus.stable_word(next)? != self.pref_word {
            return None;
        }
        let mut pc = self.pc;
        let mut cost = u64::from(base);
        loop {
            let test = bus.stable_word(pc)?;
            if test & 0xfff8 == 0x13c0 && pc == self.pc {
                return self.fold_input(bus, branch, op, cost, end);
            }
            cost += u64::from(timing::cycles(test)?);
            if test == 0x4e71 && pc < branch {
                pc += 2;
                continue;
            }
            let compare = test & 0xf1ff == 0xb079; // CMP.W (abs.l),Dn
            let length = branch - pc;
            let absolute = if test == 0x0839 {
                length == 8
            } else {
                length == 6 && (compare || matches!(test, 0x4a39 | 0x4a79))
            };
            let addr = match test {
                _ if absolute => {
                    u32::from(bus.stable_word(branch - 4)?) << 16
                        | u32::from(bus.stable_word(branch - 2)?)
                }
                0x4a28..=0x4a2f | 0x4a68..=0x4a6f if length == 4 => {
                    let base = self.r[8 + usize::from(test & 7)];
                    base.wrapping_add_signed(i32::from(bus.stable_word(pc + 2)? as i16))
                }
                _ => return None,
            } & ADDRESS;
            let word = bus.stable_word(addr & !1)?;
            let byte = word.to_be_bytes()[addr as usize & 1];
            let sr = self.sr;
            if test == 0x0839 {
                self.flag(Z, byte & (1 << (bus.stable_word(pc + 2)? & 7)) == 0);
            } else if test & 0x40 == 0 {
                self.logic(Byte, byte.into());
            } else if addr & 1 != 0 {
                return None;
            } else if compare {
                let dst = self.r[usize::from((test >> 9) & 7)];
                self.arithmetic(alu::Arithmetic::Compare, Word, dst, word.into());
            } else {
                self.logic(Word, word.into());
            }
            if self.sr != sr {
                self.sr = sr;
                return None;
            }
            // Only whole iterations; dispatch the partial tail normally.
            let skipped = (end - self.ticks) / cost * cost;
            #[cfg(feature = "profile")]
            crate::profile::count(|w| w.folded_cycles += skipped);
            self.ticks += skipped;
            return Some(());
        }
    }

    fn set_sr(&mut self, value: u16) {
        if (self.sr ^ value) & S != 0 {
            std::mem::swap(&mut self.r[SP], &mut self.other_sp);
        }
        self.sr = value & 0xa71f;
    }

    // SR writes (including STOP and RTE) poll before the base cycle charge.
    fn load_sr(&mut self, bus: &mut impl Bus, sr: u16) {
        self.set_sr(sr);
        self.check_irq(bus);
    }

    fn supervisor(&self) -> Exec {
        if self.sr & S != 0 {
            Ok(())
        } else {
            Err(Fault::Privilege)
        }
    }

    fn flag(&mut self, mask: u16, on: bool) {
        if on {
            self.sr |= mask;
        } else {
            self.sr &= !mask;
        }
    }

    #[inline(always)]
    fn condition(&self, cc: u8) -> bool {
        // One bit per condition for each combination of N/Z/V/C.
        const TAKEN: [u16; 16] = {
            let mut masks = [0; 16];
            let mut flags = 0;
            while flags < 16 {
                let mut cc = 0;
                while cc < 16 {
                    if M68k::condition_true(flags, cc) {
                        masks[flags as usize] |= 1 << cc;
                    }
                    cc += 1;
                }
                flags += 1;
            }
            masks
        };
        TAKEN[usize::from(self.sr & 15)] & (1 << cc) != 0
    }

    const fn condition_true(flags: u16, cc: u8) -> bool {
        let negative = flags & N != 0;
        let overflow = flags & V != 0;
        let yes = match (cc >> 1) & 7 {
            0 => true,
            1 => flags & (C | Z) == 0,
            2 => flags & C == 0,
            3 => flags & Z == 0,
            4 => !overflow,
            5 => !negative,
            6 => negative == overflow,
            _ => negative == overflow && flags & Z == 0,
        };
        yes ^ (cc & 1 != 0)
    }

    // Save the pre-exception SR, disable tracing and select the supervisor
    // stack. Unlike an explicit SR write, entry must not poll for an IRQ.
    fn enter_exception(&mut self) -> u16 {
        let sr = self.sr;
        self.set_sr((sr & !0x8000) | S);
        sr
    }

    fn check_irq(&mut self, bus: &mut impl Bus) {
        let level = bus.irq() & 7;
        let rising_seven = level == 7 && self.irq_level != 7;
        self.irq_level = level;
        if !rising_seven && u16::from(level) <= (self.sr >> 8) & 7 {
            return;
        }
        self.stopped = false;
        #[cfg(feature = "diagnostics")]
        bus.trace_pc(None);
        bus.acknowledge(level);
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.interrupts += 1);
        self.irq_level = bus.irq() & 7;
        let sr = self.enter_exception();
        self.sr = (self.sr & !0x0700) | (u16::from(level) << 8);
        // Sek's default acknowledge autovectors; a null vector falls back
        // to the uninitialized interrupt vector. IRQs read before stacking.
        let mut target = self.read(bus, (24 + u32::from(level)) * 4, Long);
        if target == 0 {
            target = self.read(bus, 15 * 4, Long);
        }
        self.frame(bus, self.pc, sr);
        self.pc = target;
        self.ticks += 44;
    }

    fn handle_fault(&mut self, bus: &mut impl Bus, restart: u32, fault: Fault, base: u8) {
        // Restart faults replace the instruction cost; traps resume at the
        // current PC and retain the base cost, including any EA cycles.
        let (vector, pc, cycles) = match fault {
            Fault::Illegal => (4, restart, 34),
            Fault::Privilege => (8, restart, 34),
            Fault::LineA => (10, restart, 4),
            Fault::LineF => (11, restart, 4),
            Fault::DivideByZero => (5, self.pc, 38 + base),
            Fault::Check => (6, self.pc, 40 + base),
            Fault::TrapV => (7, self.pc, 34 + base),
            Fault::Trap(n) => (32 + n, self.pc, 34 + base),
        };
        let sr = self.enter_exception();
        self.frame(bus, pc, sr);
        self.pc = self.read(bus, 4 * u32::from(vector), Long);
        self.ticks += u64::from(cycles);
    }

    fn frame(&mut self, bus: &mut impl Bus, pc: u32, sr: u16) {
        self.push(bus, Long, pc);
        self.push(bus, Word, sr.into());
    }
}
