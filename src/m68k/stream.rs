//! Coalesce word streams to an address-stable data port. Every write
//! still reaches the port in order at the instruction's actual timestamp.
use super::*;

impl M68k {
    #[inline(never)]
    pub(super) fn transfer_run(&mut self, bus: &mut impl Bus, op: u16, base: u8, end: u64) {
        let src = 8 + usize::from(op & 7);
        let dst = 8 + usize::from(op >> 9 & 7);
        let port = self.r[dst] & ADDRESS;
        if src == dst || !bus.stream_port(port) {
            return;
        }
        while self.ticks < end && self.pref_word == op && self.pref_addr == self.pc {
            let Some(value) = bus.stable_word(self.r[src] & ADDRESS) else {
                break;
            };
            self.fetch(bus);
            self.r[src] = self.r[src].wrapping_add(2);
            bus.stream_write(self.ticks, port, value);
            self.logic(Word, value.into());
            self.ticks += u64::from(base);
            #[cfg(feature = "profile")]
            crate::profile::count(|w| {
                w.dispatch += 1;
                w.traced += 1;
            });
        }
    }

    #[inline(never)]
    pub(super) fn transfer_loop(
        &mut self,
        bus: &mut impl Bus,
        branch: u32,
        op: u16,
        base: u8,
        end: u64,
    ) -> Option<()> {
        let reg = usize::from(op & 7);
        let head = self.pc;
        if branch - head > 16
            || bus.stable_word(branch)? != op
            || bus.stable_word(branch + 2)? as i16 as i32 != head as i32 - (branch + 2) as i32
            || self.pref_addr != branch + 4
            || bus.stable_word(self.pref_addr)? != self.pref_word
        {
            return None;
        }
        let mut pc = head;
        let mut cost = u64::from(base) - 2;
        let mut values = [(0, 0); 8];
        let mut n = 0;
        let mut dest = None;
        while pc < branch {
            let word = bus.stable_word(pc)?;
            pc += 2;
            let (addr, value) = match word {
                0x4250..=0x4257 => (self.r[8 + usize::from(word & 7)], 0),
                _ if word & 0xf1ff == 0x30bc => {
                    let value = bus.stable_word(pc)?;
                    pc += 2;
                    (self.r[8 + usize::from(word >> 9 & 7)], value)
                }
                _ => return None,
            };
            let port = addr & ADDRESS;
            if *dest.get_or_insert(port) != port || !bus.stream_port(port) {
                return None;
            }
            values[n] = (cost - (u64::from(base) - 2), value);
            n += 1;
            cost += u64::from(timing::cycles(word)?);
        }
        if pc != branch {
            return None;
        }
        let count = ((end - self.ticks) / cost).min(u64::from(self.r[reg] as u16));
        if count == 0 {
            return None;
        }
        let port = dest?;
        for _ in 0..count {
            for &(offset, value) in &values[..n] {
                bus.stream_write(self.ticks + offset, port, value);
            }
            self.ticks += cost;
        }
        self.r[reg] -= count as u32;
        self.logic(Word, values[n - 1].1.into());
        #[cfg(feature = "profile")]
        crate::profile::count(|w| {
            w.dispatch += count * (n as u64 + 1);
            w.traced += count * (n as u64 + 1);
        });
        Some(())
    }
}
