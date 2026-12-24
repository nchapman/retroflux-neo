//! Reduce loop-carried RAM updates when all branch inputs are invariant.
//! Execute both the first and last iteration normally: the former proves
//! the path, the latter produces the exact flags, stack and prefetch.
use super::*;

pub(super) struct Batch {
    addr: u32,
    size: Size,
    update: Update,
}

enum Update {
    Increment(u32),
    Accumulate { rotate: u32, delta: u16 },
}

// Conservative footprint. A collision only disables batching. Validated
// RAM operands may be mirrored, but aliases must keep their low six bits.
fn footprint(addr: u32, size: Size) -> u64 {
    ((1u64 << size as u32) - 1).rotate_left(addr)
}

impl Batch {
    pub(super) fn plan(steps: &[Step], mut sp: u32) -> Option<Self> {
        use Action::*;
        let mut reads = 0;
        let mut writes = 0;
        let mut stack = 0;
        let mut update = None;
        let mut compared = false;
        let mut link = false;
        let mut steps = steps.iter().map(|s| s.action).peekable();
        while let Some(action) = steps.next() {
            match action {
                Compare(size, addr, _) => reads |= footprint(addr, size),
                Branch(cc, ..) if cc == 0 || compared => (),
                Nop => (),
                Clear(size, addr) => writes |= footprint(addr, size),
                Quick(kind, size, addr, value) if update.is_none() => {
                    update = Some(Self {
                        addr,
                        size,
                        update: Update::Increment(delta(kind, value)?),
                    });
                }
                Call(..) if !link => {
                    sp = sp.checked_sub(4)?;
                    stack |= footprint(sp, Long);
                    link = true;
                }
                Return(_) if link => {
                    sp = sp.checked_add(4)?;
                    link = false;
                }
                // A scratch register may be used for a rotate/add transform
                // of a word, provided the spill is balanced and unaliased.
                Save(r) if update.is_none() => {
                    stack |= footprint(sp.checked_sub(2)?, Word);
                    let Load(src, addr) = steps.next()? else {
                        return None;
                    };
                    if src != r {
                        return None;
                    }
                    let mut rotate = 0;
                    let mut offset = 0u16;
                    while let Some(&Rotate(reg, n, left)) = steps.peek() {
                        if reg != r {
                            return None;
                        }
                        rotate = (rotate + if left { n } else { 16 - n }) & 15;
                        steps.next();
                    }
                    while let Some(&Immediate(kind, reg, n)) = steps.peek() {
                        if reg != r {
                            return None;
                        }
                        offset = offset.wrapping_add(delta(kind, n)? as u16);
                        steps.next();
                    }
                    if !matches!(steps.next()?, Add(reg,dst) if reg==r && dst==addr)
                        || !matches!(steps.next()?, Restore(reg) if reg==r)
                    {
                        return None;
                    }
                    update = Some(Self {
                        addr,
                        size: Word,
                        update: Update::Accumulate {
                            rotate,
                            delta: offset,
                        },
                    });
                }
                _ => return None,
            }
            compared = matches!(action, Compare(..));
        }
        let batch = update?;
        if link
            || reads & (writes | stack) != 0
            || writes & stack != 0
            || footprint(batch.addr, batch.size) & (reads | writes | stack) != 0
        {
            return None;
        }
        Some(batch)
    }

    pub(super) fn apply(&self, cpu: &mut M68k, bus: &mut impl Bus, cost: u64, end: u64) {
        let n = ((end - cpu.ticks) / cost).saturating_sub(1);
        if n == 0 {
            return;
        }
        let old = cpu.read(bus, self.addr, self.size);
        let value = match self.update {
            Update::Increment(step) => old.wrapping_add(step.wrapping_mul(n as u32)),
            Update::Accumulate { rotate, delta } => {
                let mut word = old as u16;
                for _ in 0..n {
                    word = word
                        .wrapping_add(word.rotate_left(rotate))
                        .wrapping_add(delta);
                }
                u32::from(word)
            }
        };
        cpu.write(bus, self.addr, self.size, value);
        cpu.ticks += cost * n;
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.folded_cycles += cost * n);
    }
}

fn delta(kind: Arithmetic, value: u32) -> Option<u32> {
    match kind {
        Arithmetic::Add => Some(value),
        Arithmetic::Sub => Some(value.wrapping_neg()),
        _ => None,
    }
}
