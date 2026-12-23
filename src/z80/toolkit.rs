//! Changed for Retroflux Neo (MVS) from retroflux-genesis 4713de3f1a4f70e5087cd4d49ed01344845599e6.
//! Juergen Buchmueller (Portable Z80), Eke-Eke (Genesis Plus GX); see z80.rs for terms.
//! Timing and execution reference: FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab, src/cpu/z80 and z80_intf.cpp.
//! Checked Z80 instruction families. Modified Rust port of Genesis Plus GX
//! 51348f6 core/z80/z80.c (Juergen Buchmueller, Eke-Eke); credits, non-commercial
//! terms and notices in ../z80.rs. The core owns prefix fetches and timing.

use super::alu::sz;
use super::base::{ByteOperand, Reg};
use super::*;
use std::mem::swap;

mod arithmetic;
#[cfg(test)]
mod tests;

impl Z80 {
    #[inline(always)]
    fn operand_cost(
        index: Index,
        memory: bool,
        register: u64,
        indirect: u64,
        displaced: u64,
    ) -> u64 {
        if !memory {
            register
        } else if index == Index::Hl {
            indirect
        } else {
            displaced
        }
    }

    // FBNeo charges dispatch before any operands or port accesses. An
    // index prefix contributes four more T-states (already paid by prefix).
    // Inline the base helpers so the optimizer sees constant register and
    // operation selectors. Keep the less frequent CB and ED maps compact.
    #[inline(always)]
    #[retroflux_cpu::decoder(8, specialize, identify = base_row, profile(feature = "profile", "z80.base", ZBASE, crate::profile::zbase))]
    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "keep costs and operand branches in one checked, byte-specialized decoder"
    )]
    pub(super) fn base(&mut self, bus: &mut impl Bus, op: u8, index: Index) {
        match op {
            Nop(0x00) => {
                self.wait(4);
            }
            ExchangeAf(0x08) => {
                self.wait(4);
                let old = self.af();
                [self.a, self.f] = self.shadow[0].to_be_bytes();
                self.shadow[0] = old;
            }
            Djnz(0x10) => {
                self.wait(1);
                self.bc = self.bc.wrapping_sub(0x100);
                self.jump_relative(bus, self.bc >> 8 != 0);
            }
            Jr(0x18) => self.jump_relative(bus, true),
            JrIf("001 flag:r1 set:bool 000") => self.jump_relative(bus, self.condition(flag, set)),
            LoadPair("00 pair:b2 0001") => {
                self.wait(10);
                *self.pair_mut(pair, index) = self.word(bus)
            }
            AddPair("00 pair:b2 1001") => {
                self.wait(11);
                self.sum_pair(index, pair, false, false)
            }
            IndirectA("000 de:bool load:bool 010") => {
                self.wait(7);
                self.transfer_a(bus, if de { self.de } else { self.bc }, load);
            }
            AbsolutePair("0010 load:bool 010") => {
                self.wait(16);
                self.transfer_word(bus, 2, index, load)
            }
            AbsoluteA("0011 load:bool 010") => {
                self.wait(13);
                let addr = self.word(bus);
                self.transfer_a(bus, addr, load);
            }
            IncDecPair("00 pair:b2 dec:bool 011") => {
                self.wait(6);
                let target = self.pair_mut(pair, index);
                *target = target.wrapping_add_signed(if dec { -1 } else { 1 });
            }
            IncDec("00 dst:b3 10 dec:bool") => {
                self.wait(Self::operand_cost(index, dst == 6, 4, 11, 19));
                let target = self.resolve_byte(bus, index, dst);
                let old = target.read(self, bus);
                let result = self.inc_dec(old, dec);
                target.write(self, bus, result);
            }
            LoadByte("00 dst:b3 110") => {
                self.wait(Self::operand_cost(index, dst == 6, 7, 10, 15));
                let target = self.resolve_byte(bus, index, dst);
                let value = self.byte(bus);
                target.write(self, bus, value);
            }
            Accumulator("00 action:b3 111") => {
                self.wait(4);
                self.accumulator(action)
            }

            Move("01 dst:b3 src:b3") => {
                self.wait(Self::operand_cost(index, (dst == 6) ^ (src == 6), 4, 7, 15));
                self.move_or_halt(bus, index, dst, src)
            }
            Register("10 action:b3 src:b3") => {
                self.wait(Self::operand_cost(index, src == 6, 4, 7, 15));
                let source = self.resolve_byte(bus, index, src);
                let rhs = source.read(self, bus);
                self.alu(action, rhs);
            }
            Immediate("11 action:b3 110") => {
                self.wait(7);
                let rhs = self.byte(bus);
                self.alu(action, rhs);
            }

            RetIf("11 flag:r2 set:bool 000") => {
                self.wait(5);
                if self.condition(flag, set) {
                    self.wait(6);
                    self.ret(bus);
                }
            }
            Return(0xc9) => {
                self.wait(10);
                self.ret(bus)
            }
            Stack("11 pair:b2 0 push:bool 01") => {
                self.wait(if push { 11 } else { 10 });
                self.stack_pair(bus, index, pair, push)
            }
            Exx(0xd9) => {
                self.wait(4);
                swap(&mut self.bc, &mut self.shadow[1]);
                swap(&mut self.de, &mut self.shadow[2]);
                swap(&mut self.hl, &mut self.shadow[3]);
            }
            JumpIndex(0xe9) => {
                self.wait(4);
                self.pc = self.index(index)
            }
            LoadSp(0xf9) => {
                self.wait(6);
                self.sp = self.index(index);
            }
            JumpIf("11 flag:r2 set:bool 010") => {
                self.wait(10);
                self.jump(bus, self.condition(flag, set))
            }
            Jump(0xc3) => {
                self.wait(10);
                self.jump(bus, true)
            }
            CallIf("11 flag:r2 set:bool 100") => self.call(bus, self.condition(flag, set)),
            Call(0xcd) => self.call(bus, true),
            Port("1101 input:bool 011") => {
                self.wait(11);
                self.immediate_port(bus, input)
            }
            ExchangeSp(0xe3) => {
                self.wait(19);
                self.wz = self.read_word(bus, self.sp);
                self.write_word(bus, self.sp, self.index(index));
                *self.pair_mut(2, index) = self.wz;
            }
            ExchangeDeHl(0xeb) => {
                self.wait(4);
                swap(&mut self.de, &mut self.hl)
            }
            Interrupts("1111 enable:bool 011") => {
                self.wait(4);
                self.iff1 = enable;
                self.iff2 = enable;
                self.after_ei = enable;
            }
            Restart("11 vector:u3 111") => {
                self.wait(11);
                self.wz = (vector << 3) as u16;
                self.call_wz(bus);
            }
            _ => self.prefix(bus, op),
        }
    }

    #[inline(always)]
    fn stack_pair(&mut self, bus: &mut impl Bus, index: Index, pair: u8, push: bool) {
        if push {
            let value = if pair == 3 {
                self.af()
            } else {
                *self.pair_mut(pair, index)
            };
            self.push(bus, value);
        } else {
            let value = self.pop(bus);
            if pair == 3 {
                [self.a, self.f] = value.to_be_bytes();
            } else {
                *self.pair_mut(pair, index) = value;
            }
        }
    }

    #[retroflux_cpu::decoder(8, identify = ed_row, profile(feature = "profile", "z80.ed", ZED, crate::profile::zed))]
    pub(super) fn ed(&mut self, bus: &mut impl Bus, op: u8) {
        match op {
            Port("01 reg:b3 00 output:bool") => {
                self.wait(12);
                self.register_port(bus, reg, output)
            }
            Arithmetic("01 pair:b2 add:bool 010") => {
                self.wait(15);
                self.sum_pair(Index::Hl, pair, true, !add)
            }
            Transfer("01 pair:b2 load:bool 011") => {
                self.wait(20);
                self.transfer_word(bus, pair, Index::Hl, load)
            }
            Neg("01 ... 100") => {
                self.wait(8);
                let value = std::mem::take(&mut self.a);
                self.alu(2, value);
            }
            Retn("01 ... 101") => {
                self.wait(14);
                self.ret(bus);
                if op & 8 == 0 {
                    self.after_retn = true;
                } else {
                    self.iff1 = self.iff2;
                }
            }
            Mode("01 . mode:r2 110") => {
                self.wait(8);
                self.im = [0, 0, 1, 2][mode]
            }
            Special("010 load:bool refresh:bool 111") => {
                self.wait(9);
                let reg = if refresh { &mut self.r } else { &mut self.i };
                if load {
                    self.a = *reg;
                    self.f = (self.f & C) | sz(self.a) | if self.iff2 { PV } else { 0 };
                } else {
                    *reg = self.a;
                }
            }
            Digits("0110 left:bool 111") => {
                self.wait(18);
                self.rotate_digits(bus, left)
            }
            BlockMemory("101 repeat:bool dec:bool 00 compare:bool") => {
                self.wait(16);
                let more = self.block_memory(bus, if dec { -1 } else { 1 }, compare);
                if repeat && more {
                    self.repeat_ed();
                    self.wz = self.pc.wrapping_add(1);
                }
            }
            BlockIo("101 repeat:bool dec:bool 01 output:bool") => {
                self.wait(16);
                let more = self.block_io(bus, if dec { -1 } else { 1 }, output);
                if repeat && more {
                    self.repeat_ed(); // WZ retains the port-derived address.
                }
            }
            _ => self.wait(8), // Undefined ED.
        }
    }

    pub(super) fn cb(&mut self, bus: &mut impl Bus, op: u8, indexed: Option<u16>) {
        // DD/FD CB always targets memory. Its register field is a second,
        // plain-register destination, never a source or an index half.
        let (target, copy) = match (indexed, Reg::decode(op & 7)) {
            (Some(addr), reg) => (ByteOperand::Memory(addr), reg),
            (None, None) => (ByteOperand::Memory(self.hl), None),
            (None, Some(reg)) => (ByteOperand::Register(reg, Index::Hl), None),
        };
        let memory = matches!(target, ByteOperand::Memory(_));
        let bit = op >> 6 == 1;
        self.wait(match (indexed, memory, bit) {
            (Some(_), _, true) => 20,
            (Some(_), _, false) => 23,
            (None, true, true) => 12,
            (None, true, false) => 15,
            (None, false, _) => 8,
        });
        let value = target.read(self, bus);
        // FBNeo xycb_70..77 except 76 delegate to xycb_66 (BIT 4),
        // unlike GX and the documented indexed BIT 6 encoding.
        let op = if indexed.is_some() && (0x70..=0x77).contains(&op) && op != 0x76 {
            0x66
        } else {
            op
        };
        // BIT only observes the operand, including the undocumented aliases.
        if let Some(result) = self.cb_result(op, value, memory) {
            target.write(self, bus, result);
            if let Some(reg) = copy {
                reg.write(self, Index::Hl, result);
            }
        }
    }

    #[retroflux_cpu::decoder(8, profile(feature = "profile", "z80.cb", ZCB, crate::profile::zcb))]
    fn cb_result(&mut self, op: u8, value: u8, memory: bool) -> Option<u8> {
        match op {
            Shift("00 action:b3 ...") => Some(self.rotate(action, value)),
            Bit("01 bit:u3 ...") => {
                let xy = if memory { (self.wz >> 8) as u8 } else { value };
                let tested = value & (1 << bit);
                self.f = (self.f & C) | H | (xy & XY) | (tested & S);
                if tested == 0 {
                    self.f |= Z | PV;
                }
                None
            }
            Reset("10 bit:u3 ...") => Some(value & !(1 << bit)),
            Set("11 bit:u3 ...") => Some(value | (1 << bit)),
        }
    }
}

// Only prefixes escape the base map. ED 77 and 7F are undefined.
retroflux_cpu::assert_byte_map!(Z80::base_row, except 0xcb | 0xdd | 0xed | 0xfd);
retroflux_cpu::assert_byte_map!(
    Z80::ed_row,
    only 0x40..=0x76 | 0x78..=0x7e | 0xa0..=0xa3 | 0xa8..=0xab | 0xb0..=0xb3 | 0xb8..=0xbb,
);
