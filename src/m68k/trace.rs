//! Run-local predecode for small loops in immutable program memory. Unlike
//! a poll fold, a trace may modify memory. Only batch iterations whose
//! net effect on RAM and processor state is known.
mod batch;
use super::{
    alu::Arithmetic::{self, Add, Compare, Sub},
    *,
};

#[derive(Default)]
pub(crate) struct BackEdge {
    pc: u32,
    hits: u8,
    cached: Option<(u32, u32, u8)>,
    steps: Vec<Step>,
    batch: Option<batch::Batch>,
}

impl BackEdge {
    pub(super) fn repeated(&mut self, pc: u32, target: u32) -> bool {
        if self.cached.is_some_and(|(head, _, _)| head == target) {
            return true;
        }
        if self.pc != pc {
            self.pc = pc;
            self.hits = 0;
        }
        self.hits = self.hits.saturating_add(1);
        self.hits == 4
    }
}

#[derive(Clone, Copy)]
enum Action {
    Nop,
    Compare(Size, u32, u32),
    Clear(Size, u32),
    Quick(Arithmetic, Size, u32, u32),
    Load(usize, u32),
    Add(usize, u32),
    Immediate(Arithmetic, usize, u32),
    Rotate(usize, u32, bool),
    Save(usize),
    Restore(usize),
    Call(u32, u32),
    Return(u32),
    Branch(u8, u32, bool),
}

#[derive(Clone, Copy)]
struct Step {
    action: Action,
    cycles: u8,
    prefetch: u32,
    word: u16,
}

struct Decoder<'a, B> {
    bus: &'a B,
    pc: u32,
    sp: u32,
    link: Option<u32>,
}

impl<B: Bus> Decoder<'_, B> {
    fn word(&mut self) -> Option<u16> {
        let value = self.bus.trace_word(self.pc)?;
        self.pc += 2;
        Some(value)
    }

    fn absolute(&mut self, size: Size) -> Option<u32> {
        let addr = ((u32::from(self.word()?) << 16) | u32::from(self.word()?)) & ADDRESS;
        self.bus.trace_data(addr, size as u32).then_some(addr)
    }

    fn stack(&mut self, size: Size, push: bool) -> Option<()> {
        let bytes = size as u32;
        let addr = if push {
            self.sp.checked_sub(bytes)?
        } else {
            self.sp
        };
        self.sp = if push { addr } else { addr.checked_add(bytes)? };
        self.bus.trace_data(addr & ADDRESS, bytes).then_some(())
    }

    // Follow backward edges and forward fallthroughs. A different outcome
    // leaves the trace immediately after the branch, including its prefetch.
    fn branch(&mut self, op: u16) -> Option<(u32, Option<u32>)> {
        let mut jump = None;
        let base = self.pc;
        let displacement = if op as u8 == 0 {
            self.word()? as i16
        } else {
            op as i8 as i16
        };
        let target = base.wrapping_add_signed(displacement.into());
        if target == base - 2 {
            return None;
        }
        if target < base {
            jump = Some(target);
        }
        Some((target, jump))
    }

    fn step(&mut self) -> Option<Step> {
        let op = self.word()?;
        let mut cycles = timing::cycles(op)?;
        let reg = usize::from(op & 7);
        let x = usize::from(op >> 9 & 7);
        let mut jump = None;
        let action = match op {
            0x4e71 => Action::Nop,
            0x0c39 | 0x0c79 => {
                let size = if op & 64 == 0 { Byte } else { Word };
                let value = u32::from(self.word()?) & size.mask();
                Action::Compare(size, self.absolute(size)?, value)
            }
            0x4239 | 0x4279 => {
                let size = if op & 64 == 0 { Byte } else { Word };
                Action::Clear(size, self.absolute(size)?)
            }
            _ if op & 0xf0bf == 0x5039 => {
                let size = if op & 64 == 0 { Byte } else { Word };
                let n = if x == 0 { 8 } else { x as u32 };
                Action::Quick(
                    if op & 256 == 0 { Add } else { Sub },
                    size,
                    self.absolute(size)?,
                    n,
                )
            }
            _ if op & 0xf1ff == 0x3039 => Action::Load(x, self.absolute(Word)?),
            _ if op & 0xf1ff == 0xd179 => Action::Add(x, self.absolute(Word)?),
            0x0640..=0x0647 | 0x0440..=0x0447 => Action::Immediate(
                if op & 512 != 0 { Add } else { Sub },
                reg,
                self.word()?.into(),
            ),
            _ if op & 0xf0f8 == 0xe058 => {
                let count = if x == 0 { 8 } else { x as u8 };
                cycles += count * 2;
                Action::Rotate(reg, count.into(), op & 256 != 0)
            }
            0x3f00..=0x3f07 => {
                self.stack(Word, true)?;
                Action::Save(reg)
            }
            _ if op & 0xf1ff == 0x301f => {
                self.stack(Word, false)?;
                Action::Restore(x)
            }
            0x4eba if self.link.is_none() => {
                self.stack(Long, true)?;
                jump = Some(self.pc.wrapping_add_signed(i32::from(self.word()? as i16)));
                self.link = Some(self.pc);
                Action::Call(self.pc, jump?)
            }
            0x4e75 => {
                self.stack(Long, false)?;
                jump = Some(self.link.take()?);
                Action::Return(jump?)
            }
            0x6000..=0x60ff | 0x6200..=0x6fff => {
                let (target, predicted) = self.branch(op)?;
                jump = predicted;
                Action::Branch((op >> 8 & 15) as u8, target, op as u8 == 0)
            }
            _ => return None,
        };
        let prefetch = self.pc;
        let word = self.bus.trace_word(prefetch)?;
        self.pc = jump.unwrap_or(prefetch);
        Some(Step {
            action,
            cycles,
            prefetch,
            word,
        })
    }
}

impl M68k {
    #[inline(never)]
    fn decode_trace(&self, bus: &impl Bus, hot: &mut BackEdge) -> Option<()> {
        let mut decoder = Decoder {
            bus,
            pc: self.pc,
            sp: self.r[SP],
            link: None,
        };
        let mut steps = [Step {
            action: Action::Nop,
            cycles: 0,
            prefetch: 0,
            word: 0,
        }; 24];
        let mut len = 0;
        loop {
            let step = decoder.step()?;
            *steps.get_mut(len)? = step;
            len += 1;
            if decoder.pc == self.pc {
                break;
            }
        }
        if decoder.sp != self.r[SP]
            || decoder.link.is_some()
            || !matches!(steps[len - 1].action, Action::Branch(..))
        {
            return None;
        }
        hot.batch = batch::Batch::plan(&steps[..len], self.r[SP]);
        hot.steps.clear();
        hot.steps.extend_from_slice(&steps[..len]);
        Some(())
    }

    #[inline(never)]
    pub(super) fn run_trace(
        &mut self,
        bus: &mut impl Bus,
        end: u64,
        hot: &mut BackEdge,
    ) -> Option<()> {
        if self.pref_addr == self.pc {
            return None;
        }
        let key = (self.pc, self.r[SP], bus.trace_key()?);
        if hot.cached != Some(key) {
            self.decode_trace(bus, hot)?;
            hot.cached = Some(key);
        }
        let start = self.ticks;
        let mut batch = hot.batch.as_ref();
        loop {
            for step in &hot.steps {
                #[cfg(feature = "profile")]
                crate::profile::count(|w| {
                    w.dispatch += 1;
                    w.traced += 1;
                });
                let mut pc = step.prefetch;
                let mut divergent = false;
                let mut prefetch = step.prefetch;
                match step.action {
                    Action::Nop => {}
                    Action::Compare(size, addr, value) => {
                        let dst = self.read(bus, addr, size);
                        self.arithmetic(Compare, size, dst, value);
                    }
                    Action::Quick(kind, size, addr, value) => {
                        let dst = self.read(bus, addr, size);
                        let result = self.arithmetic(kind, size, dst, value);
                        self.write(bus, addr, size, result);
                    }
                    Action::Clear(size, addr) => {
                        self.write(bus, addr, size, 0);
                        self.logic(size, 0);
                    }
                    Action::Load(r, addr) => {
                        let value = bus.read16(self.ticks, addr).into();
                        self.logic(Word, value);
                        self.put(r, Word, value);
                    }
                    Action::Add(r, addr) => {
                        let dst = bus.read16(self.ticks, addr).into();
                        let result = self.arithmetic(Add, Word, dst, self.r[r]);
                        bus.write16(self.ticks, addr, result as u16);
                    }
                    Action::Immediate(kind, r, value) => {
                        let result = self.arithmetic(kind, Word, self.r[r], value);
                        self.put(r, Word, result);
                    }
                    Action::Rotate(r, count, left) => {
                        let value =
                            (self.r[r] as u16).rotate_left(if left { count } else { 16 - count });
                        self.logic(Word, value.into());
                        self.flag(C, value & if left { 1 } else { 0x8000 } != 0);
                        self.put(r, Word, value.into());
                    }
                    Action::Save(r) => {
                        let value = self.logic(Word, self.r[r]);
                        self.push(bus, Word, value);
                    }
                    Action::Restore(r) => {
                        let value = self.pop(bus, Word);
                        self.logic(Word, value);
                        self.put(r, Word, value);
                    }
                    Action::Call(link, target) => {
                        self.push(bus, Long, link);
                        pc = target;
                    }
                    Action::Return(expected) => {
                        pc = self.pop(bus, Long);
                        divergent = pc != expected;
                    }
                    Action::Branch(cc, target, long) => {
                        let taken = self.condition(cc);
                        let base = pc - if long { 2 } else { 0 };
                        divergent = taken != (target < base);
                        if taken {
                            pc = target;
                        } else if long {
                            prefetch = base;
                            self.ticks += 2;
                        } else {
                            self.ticks = self.ticks.wrapping_sub(2);
                        }
                    }
                }
                self.ticks += u64::from(step.cycles);
                if divergent || self.ticks >= end {
                    self.pc = pc;
                    self.pref_addr = prefetch;
                    self.pref_word = if prefetch == step.prefetch {
                        step.word
                    } else {
                        bus.trace_word(prefetch).unwrap()
                    };
                    return Some(());
                }
            }
            if let Some(plan) = batch.take() {
                plan.apply(self, bus, self.ticks - start, end);
            }
        }
    }
}
