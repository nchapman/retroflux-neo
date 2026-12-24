//! Fixed-point proof for byte input polling with a periodic output strobe.
//! The bus supplies the stability interval; the CPU knows nothing about the
//! attached timer, its period, the input bits or the address map.
use super::*;

impl M68k {
    #[inline(never)]
    pub(super) fn fold_input(
        &mut self,
        bus: &mut impl Bus,
        branch: u32,
        op: u16,
        mut cost: u64,
        mut end: u64,
    ) -> Option<()> {
        // fold_poll already checked the taken branch and trailing prefetch.
        let strobe = absolute(bus, self.pc + 2)?;
        cost += u64::from(timing::cycles(bus.stable_word(self.pc)?)?);
        let mut pc = self.pc + 6;
        let mut bytes = std::array::from_fn::<_, 8, _>(|i| self.r[i] as u8);
        let mut last = None;
        while pc < branch {
            let instruction = bus.stable_word(pc)?;
            pc += 2;
            cost += u64::from(timing::cycles(instruction)?);
            let src = usize::from(instruction & 7);
            let dst = usize::from((instruction >> 9) & 7);
            let (reg, value) = match instruction {
                _ if instruction & 0xf1ff == 0x1039 => {
                    let (value, deadline) = bus.stable_input(absolute(bus, pc)?)?;
                    end = end.min(deadline);
                    pc += 4;
                    (dst, value)
                }
                _ if instruction & 0xf1f8 == 0x1000 => (dst, bytes[src]),
                _ if instruction & 0xf1f8 == 0xb100 => (src, bytes[src] ^ bytes[dst]),
                _ if instruction & 0xf1f8 == 0xc000 => (dst, bytes[dst] & bytes[src]),
                0x0200..=0x0207 => {
                    let mask = bus.stable_word(pc)? as u8;
                    pc += 2;
                    (src, bytes[src] & mask)
                }
                _ => return None,
            };
            bytes[reg] = value;
            last = Some(value);
        }
        // All supported operations leave X and upper bytes alone. The last
        // logical result supplies NZ and clears VC, so Bcc repeats exactly.
        let value = last?;
        let flags = if value == 0 {
            Z
        } else if value >= 128 {
            N
        } else {
            0
        };
        if pc != branch
            || bytes.iter().zip(self.r).any(|(&b, r)| b != r as u8)
            || self.sr & (N | Z | V | C) != flags
            || !self.condition((op >> 8 & 15) as u8)
        {
            return None;
        }
        let skipped = end.checked_sub(self.ticks)? / cost * cost;
        if skipped == 0 {
            return None;
        }
        bus.repeat_strobe(strobe, self.ticks + skipped - cost)?;
        self.ticks += skipped;
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.folded_cycles += skipped);
        Some(())
    }
}

fn absolute(bus: &impl Bus, pc: u32) -> Option<u32> {
    Some(((u32::from(bus.stable_word(pc)?) << 16) | u32::from(bus.stable_word(pc + 2)?)) & ADDRESS)
}
