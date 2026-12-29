//! Cartridge devices in the banked program window, 0x200000-0x2fffff.
//!
//! Behavioral source: FBNeo 88e7f4a5, d_neogeo.cpp (SMA, PVC, fatfury2,
//! kof98, mslugx and ridhero handlers) and cpu/m68000_intf.cpp. Team FB Neo ©
//! 2004–2025; Final Burn © 2001 Dave. See LICENSE-FBNeo (including MAME
//! notices) and docs/reference.md for terms.

use super::{BANK, ProgramBus, cipher};
use crate::catalog::Board;
use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};
use std::ops::Range;

const WINDOW: Range<u32> = 0x200000..0x300000;
const NOWHERE: Range<u32> = 0..0;
const PVC_RAM: usize = 0x2000;
/// SMA random numbers continue across resets.
const SMA_SEED: u32 = 0x2345;

pub(super) enum Protection {
    None,
    /// Riding Hero's cabinet link, with no other cabinet attached.
    Link {
        status: u8,
    },
    /// Fatal Fury 2 and Super Sidekicks: one answer, read a byte at a time.
    Answer {
        bytes: u32,
    },
    /// The King of Fighters '98 can replace the cartridge header.
    Header {
        command: u16,
        /// Whether each vector table's copy, cartridge then board, is replaced.
        replaced: [bool; 2],
        spilled: u8,
        /// The program that the pin overwrites along with the header.
        code: [u8; 4],
    },
    /// Metal Slug X reads its own program one bit at a time.
    Bits {
        command: u16,
        counter: u16,
    },
    Sma {
        wiring: &'static Sma,
        random: u32,
    },
    Pvc {
        ram: Box<[u8; PVC_RAM]>,
        base: u32,
    },
}

pub(super) struct Sma {
    port: u32,
    /// Data lines that form the bank number, highest first.
    lines: [u8; 6],
    banks: &'static [u32],
    random: &'static [u32],
}

const KOF99: Sma = Sma {
    port: 0x2ffff0,
    lines: [5, 12, 10, 8, 6, 14],
    banks: &[
        0x100000, 0x200000, 0x300000, 0x400000, 0x4cc000, 0x5cc000, 0x4f2000, 0x5f2000, 0x507800,
        0x607800, 0x50d000, 0x60d000, 0x517800, 0x617800, 0x520800, 0x620800, 0x524800, 0x624800,
        0x529000, 0x629000, 0x52e800, 0x62e800, 0x531800, 0x631800, 0x64d000, 0x651000, 0x667000,
        0x692800, 0x688800, 0x681800, 0x699800, 0x694800, 0x698000,
    ],
    random: &[0x2ffff8, 0x2ffffa],
};

const GAROU: Sma = Sma {
    port: 0x2fffc0,
    lines: [12, 14, 6, 7, 9, 5],
    banks: &[
        0x100000, 0x200000, 0x300000, 0x400000, 0x380000, 0x480000, 0x3d0000, 0x4d0000, 0x3f0000,
        0x4f0000, 0x500000, 0x600000, 0x520000, 0x620000, 0x540000, 0x640000, 0x598000, 0x698000,
        0x5a0000, 0x6a0000, 0x5a8000, 0x6a8000, 0x5b0000, 0x6b0000, 0x5b8000, 0x6b8000, 0x5c0000,
        0x6c0000, 0x5c8000, 0x6c8000, 0x5d0000, 0x6d0000, 0x558000, 0x658000, 0x560000, 0x660000,
        0x568000, 0x668000, 0x570000, 0x670000, 0x578000, 0x678000, 0x580000, 0x680000, 0x588000,
        0x688000, 0x590000, 0x690000, 0x6d0000, 0x6d8000, 0x6e0000, 0x6e8000, 0x6f0000, 0x6f8000,
        0x700000,
    ],
    random: &[0x2fffcc, 0x2ffff0],
};

const GAROUH: Sma = Sma {
    port: 0x2fffc0,
    lines: [13, 11, 2, 14, 8, 4],
    banks: &[
        0x100000, 0x200000, 0x300000, 0x400000, 0x380000, 0x480000, 0x3d0000, 0x4d0000, 0x3c8000,
        0x4c8000, 0x500000, 0x600000, 0x520000, 0x620000, 0x540000, 0x640000, 0x698000, 0x798000,
        0x6a0000, 0x7a0000, 0x6a8000, 0x7a8000, 0x6b0000, 0x7b0000, 0x6b8000, 0x7b8000, 0x6c0000,
        0x7c0000, 0x6c8000, 0x7c8000, 0x6d0000, 0x7d0000, 0x558000, 0x658000, 0x560000, 0x660000,
        0x568000, 0x668000, 0x570000, 0x670000, 0x578000, 0x678000, 0x580000, 0x680000, 0x588000,
        0x688000, 0x590000, 0x690000, 0x6d8000, 0x7d8000, 0x6e0000, 0x7e0000, 0x6e8000, 0x7e8000,
        0x7e8000, 0x100000, 0x100000, 0x100000, 0x100000, 0x100000, 0x100000, 0x100000, 0x100000,
        0x100000,
    ],
    random: GAROU.random,
};

const METAL_SLUG_3A: Sma = Sma {
    port: 0x2fffe4,
    lines: [11, 12, 6, 1, 3, 15],
    banks: &[
        0x100000, 0x130000, 0x140000, 0x170000, 0x180000, 0x1a0000, 0x1c0000, 0x1e0000, 0x1f0000,
        0x200000, 0x230000, 0x240000, 0x250000, 0x260000, 0x290000, 0x2a0000, 0x2b0000, 0x2c0000,
        0x2f0000, 0x300000, 0x310000, 0x320000, 0x350000, 0x360000, 0x370000, 0x380000, 0x3b0000,
        0x3c0000, 0x3d0000, 0x3e0000, 0x410000, 0x420000, 0x430000, 0x440000, 0x470000, 0x480000,
        0x490000, 0x4a0000, 0x4d0000, 0x4e0000, 0x500000, 0x510000, 0x540000, 0x550000, 0x560000,
        0x570000, 0x5a0000, 0x5b0000, 0x5c0000,
    ],
    random: &[],
};

const METAL_SLUG_3: Sma = Sma {
    port: 0x2fffe4,
    lines: [9, 3, 6, 15, 12, 14],
    banks: &[
        0x100000, 0x120000, 0x140000, 0x160000, 0x170000, 0x190000, 0x1b0000, 0x1d0000, 0x1e0000,
        0x1f0000, 0x220000, 0x230000, 0x240000, 0x250000, 0x280000, 0x290000, 0x2a0000, 0x2b0000,
        0x2e0000, 0x2f0000, 0x300000, 0x310000, 0x340000, 0x350000, 0x360000, 0x370000, 0x3a0000,
        0x3b0000, 0x3c0000, 0x3d0000, 0x400000, 0x410000, 0x420000, 0x430000, 0x460000, 0x470000,
        0x480000, 0x490000, 0x4c0000, 0x4d0000, 0x500000, 0x510000, 0x540000, 0x550000, 0x560000,
        0x570000, 0x5a0000, 0x5b0000, 0x5c0000,
    ],
    random: &[],
};

const KOF2000: Sma = Sma {
    port: 0x2fffec,
    lines: [5, 10, 3, 7, 14, 15],
    banks: &[
        0x100000, 0x200000, 0x300000, 0x400000, 0x4f7800, 0x5f7800, 0x4ff800, 0x5ff800, 0x507800,
        0x607800, 0x50f800, 0x60f800, 0x516800, 0x616800, 0x51d800, 0x61d800, 0x524000, 0x624000,
        0x623800, 0x723800, 0x626000, 0x726000, 0x628000, 0x728000, 0x62a000, 0x72a000, 0x62b800,
        0x72b800, 0x62d000, 0x72d000, 0x62e800, 0x72e800, 0x718000, 0x719000, 0x71a000, 0x71a800,
    ],
    random: &[0x2fffd8, 0x2fffda],
};

impl Sma {
    /// The pin's table has room for every bank number. Unlisted ones are zero.
    fn base(&self, bank: u8) -> usize {
        self.banks.get(usize::from(bank)).map_or(0, |&b| b as usize)
    }
}

impl Protection {
    pub(super) fn new(board: Board, cart: &[u8]) -> Self {
        let sma = |wiring| Self::Sma {
            wiring,
            random: SMA_SEED,
        };
        match board {
            Board::Link => Self::Link { status: 0 },
            Board::FatalFury2 => Self::Answer { bytes: 0 },
            Board::Kof98 => Self::Header {
                command: 0,
                replaced: [false; 2],
                spilled: 0,
                code: std::array::from_fn(|i| cart[SPILL + i]),
            },
            Board::MetalSlugX => Self::Bits {
                command: 0,
                counter: 0,
            },
            Board::Kof99 => sma(&KOF99),
            Board::Garou => sma(&GAROU),
            Board::Garouh => sma(&GAROUH),
            Board::MetalSlug3a => sma(&METAL_SLUG_3A),
            Board::MetalSlug3 => sma(&METAL_SLUG_3),
            Board::Kof2000 => sma(&KOF2000),
            Board::MetalSlug5 | Board::Svc | Board::Kof2003 | Board::Kof2003h => Self::Pvc {
                ram: Box::new([0; PVC_RAM]),
                base: BANK as u32,
            },
            _ => Self::None,
        }
    }

    /// Where data reads reach a device. FBNeo maps whole 1 KiB pages.
    fn reads(&self) -> Range<u32> {
        match self {
            Self::None | Self::Header { .. } => NOWHERE,
            Self::Link { .. } => 0x200000..0x200400,
            Self::Answer { .. } => WINDOW,
            Self::Bits { .. } => 0x2ffc00..0x300000,
            Self::Sma { .. } => 0x2fe400..0x300000,
            Self::Pvc { .. } => 0x2fe000..0x300000,
        }
    }

    pub(super) fn ram(&self) -> usize {
        match self {
            Self::Pvc { .. } => PVC_RAM,
            _ => 0,
        }
    }

    pub(super) fn save(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        match self {
            Self::None => {}
            Self::Link { status } => w.write(status)?,
            Self::Answer { bytes } => w.write(bytes)?,
            Self::Header {
                command,
                replaced,
                spilled,
                ..
            } => {
                w.write(command)?;
                w.write(replaced)?;
                w.write(spilled)?;
            }
            Self::Bits { command, counter } => {
                w.write(command)?;
                w.write(counter)?;
            }
            Self::Sma { random, .. } => w.write(random)?,
            Self::Pvc { ram, base } => {
                w.write(base)?;
                w.bytes(&ram[..])?;
            }
        }
        Ok(())
    }

    /// Decode the state of the same kind of cartridge.
    pub(super) fn load(&self, r: &mut Reader<'_>) -> Result<Self, CoreError> {
        let loaded = match self {
            Self::None => Self::None,
            Self::Link { .. } => Self::Link { status: r.read()? },
            Self::Answer { .. } => Self::Answer { bytes: r.read()? },
            Self::Header { code, .. } => Self::Header {
                command: r.read()?,
                replaced: r.read()?,
                spilled: r.read()?,
                code: *code,
            },
            Self::Bits { .. } => Self::Bits {
                command: r.read()?,
                counter: r.read()?,
            },
            Self::Sma { wiring, .. } => Self::Sma {
                wiring,
                random: r.read()?,
            },
            Self::Pvc { .. } => {
                let base = r.read()?;
                let mut ram = Box::new([0; PVC_RAM]);
                ram.copy_from_slice(r.bytes(PVC_RAM)?);
                Self::Pvc { ram, base }
            }
        };
        let valid = match loaded {
            Self::Link { status } => status & !8 == 0,
            Self::Header { spilled, .. } => spilled < 3,
            Self::Sma { random, .. } => random <= 0xfffff,
            Self::Pvc { base, .. } => base <= 0x10fffff,
            _ => true,
        };
        if !valid {
            return Err("invalid MVS cartridge protection".into());
        }
        Ok(loaded)
    }
}

/// KOF '98's own header ("NEO-") and its replacement, in chip byte order.
const HEADERS: [[u8; 4]; 2] = [*b"EN-O", [0xc2, 0, 0xfd, 0]];
/// The pin also stores each header here, words exchanged, by indexing 32-bit
/// elements with a byte offset. Only a reload brings back the program.
const SPILL: usize = 0x400;

/// Advance the SMA's shift register, returning the value before the step.
fn draw(random: &mut u32) -> u16 {
    let value = *random;
    let bit = [2, 3, 5, 6, 7, 11, 12, 15]
        .iter()
        .fold(0, |sum, &tap| sum ^ value >> tap & 1);
    *random = (value << 1 | bit) & 0xfffff;
    value as u16
}

impl ProgramBus {
    #[inline]
    pub(super) fn guards_read(&self, addr: u32) -> bool {
        self.guarded.contains(&addr) && !self.empty
    }

    /// Program fetches bypass the devices that FBNeo maps only for data.
    #[inline]
    pub(super) fn guards_fetch(&self, addr: u32) -> bool {
        self.guards_read(addr)
            && !matches!(
                self.protection,
                Protection::Link { .. } | Protection::Answer { .. }
            )
    }

    pub(super) fn protect(&mut self, protection: Protection) {
        self.guarded = protection.reads();
        self.protection = protection;
        self.show_header();
        self.set_bank(self.bank);
    }

    fn show_header(&mut self) {
        if let Protection::Header {
            replaced,
            spilled,
            code,
            ..
        } = self.protection
        {
            let header = HEADERS[usize::from(replaced[usize::from(self.board_vectors)])];
            self.cart[0x100..0x104].copy_from_slice(&header);
            let spill = match spilled {
                0 => code,
                state => {
                    let [a, b, c, d] = HEADERS[usize::from(state == 1)];
                    [c, d, a, b]
                }
            };
            self.cart[SPILL..SPILL + 4].copy_from_slice(&spill);
        }
    }

    pub(super) fn map_vectors(&mut self, board: bool) {
        self.board_vectors = board;
        self.show_header();
    }

    /// Changes whenever a device rewrites the fixed program.
    pub(super) fn revision(&self) -> u8 {
        match self.protection {
            Protection::Header {
                replaced, spilled, ..
            } => spilled << 1 | u8::from(replaced[usize::from(self.board_vectors)]),
            _ => 0,
        }
    }

    /// The first byte of the window within the cartridge.
    pub(super) fn window_base(&self, bank: u8) -> usize {
        match &self.protection {
            Protection::Sma { wiring, .. } => wiring.base(bank),
            Protection::Pvc { base, .. } => *base as usize,
            // One-page boards mirror P1. Larger boards start at page 1.
            _ if self.cart.len() > BANK => (1 + usize::from(bank)) * BANK,
            _ => 0,
        }
    }

    pub(super) fn guarded_read(&mut self, ram: &[u8], addr: u32) -> u16 {
        let window = self.cart_word(self.bank_offset(addr & !1));
        match &mut self.protection {
            Protection::Link { .. } => {
                u16::from_be_bytes([self.link_read(addr), self.link_read(addr + 1)])
            }
            Protection::Answer { bytes } => {
                let value = (*bytes >> 24) as u8;
                match addr {
                    0x200000 | 0x236000 | 0x236008 | 0x255550 | 0x2ff000 | 0x2ffff0 => value,
                    0x236004 | 0x23600c => value.rotate_left(4),
                    _ => 0,
                }
                .into()
            }
            Protection::Bits { command, counter } if addr == 0x2fffe8 => {
                let bit = match command {
                    1 => {
                        let bit = *counter;
                        *counter = counter.wrapping_add(1);
                        bit.into()
                    }
                    // The game also keeps the position it wants in work RAM.
                    0xfff => i32::from(u16::from_le_bytes([ram[0xf00a], ram[0xf00b]])) - 1,
                    _ => return 0,
                };
                let from = 0xdedd2 + (bit >> 3 & 0xfff) as usize;
                u16::from(self.cart[from ^ 1] >> (!bit & 7) & 1)
            }
            Protection::Sma { .. } if addr == 0x2fe446 => 0x9a37,
            Protection::Sma { wiring, random } if wiring.random.contains(&addr) => draw(random),
            Protection::Pvc { ram, .. } => {
                let at = addr as usize & 0x1ffe;
                u16::from_le_bytes([ram[at], ram[at + 1]])
            }
            _ => window,
        }
    }

    pub(super) fn guarded_read_byte(&mut self, ram: &[u8], addr: u32) -> u8 {
        match self.protection {
            Protection::Link { .. } => self.link_read(addr),
            // Its byte handlers only answer at odd addresses.
            Protection::Answer { .. } if addr & 1 == 0 => 0,
            // Only words advance the counter.
            Protection::Bits { .. } => {
                self.cart_word(self.bank_offset(addr & !1)).to_be_bytes()[addr as usize & 1]
            }
            _ => self.guarded_read(ram, addr & !1).to_be_bytes()[addr as usize & 1],
        }
    }

    fn link_read(&mut self, addr: u32) -> u8 {
        match &mut self.protection {
            Protection::Link { status } if addr == 0x200000 => {
                *status ^= 8;
                *status
            }
            _ => 0,
        }
    }

    /// Write a word, or one byte, anywhere in the window. The second word of
    /// a long can also arrive just past its end.
    pub(super) fn write_window(&mut self, addr: u32, value: u16, word: bool) {
        if self.empty {
            return;
        }
        match &mut self.protection {
            Protection::Link { .. } => return,
            Protection::Answer { bytes } => {
                match (word, addr) {
                    (true, 0x211112) => *bytes = 0xff000000,
                    (true, 0x233332) => *bytes = 0x0000ffff,
                    (true, 0x242812) => *bytes = 0x81422418,
                    (true, 0x244442) => *bytes = 0x00ff0000,
                    (true, 0x255552) => *bytes = 0xff00ff00,
                    (true, 0x256782) => *bytes = 0xf05a3601,
                    (
                        false,
                        0x236001 | 0x236005 | 0x236009 | 0x23600d | 0x255551 | 0x2ff001 | 0x2ffff1,
                    ) => *bytes <<= 8,
                    _ => {}
                }
                return;
            }
            Protection::Header {
                command,
                replaced,
                spilled,
                ..
            } if addr == 0x20aaaa || (!word && addr == 0x20aaab) => {
                // The pin's upper byte handler falls through to the lower one.
                let low = *command & 0xff00 | value & 0xff;
                let steps = match (word, addr & 1) {
                    (true, _) => [value; 2],
                    (_, 0) => [value << 8 | *command & 0xff, value << 8 | value],
                    _ => [low; 2],
                };
                for step in steps {
                    if matches!(step, 0x0090 | 0x00f0) {
                        // Only the vector table in use sees the new header.
                        replaced[usize::from(self.board_vectors)] = step == 0x0090;
                        *spilled = if step == 0x0090 { 1 } else { 2 };
                    }
                    *command = step;
                }
                self.show_header();
                return;
            }
            Protection::Bits { command, counter } => {
                match addr {
                    0x2fffe0 if word => *command = 0,
                    0x2fffe2 | 0x2fffe4 if word => *command |= value,
                    0x2fffea if word => *counter = 0,
                    0x2ffff0 => self.set_bank(value as u8 & 7),
                    _ => {}
                }
                return;
            }
            Protection::Sma { wiring, .. } => {
                if word && addr == wiring.port {
                    let bank = cipher::permute(value.into(), &wiring.lines) & 63;
                    self.set_bank(bank as u8);
                }
                return;
            }
            Protection::Pvc { ram, .. } => {
                if addr < 0x2fe000 {
                    return;
                }
                let at = addr as usize & 0x1fff;
                if word {
                    ram[at & !1..][..2].copy_from_slice(&value.to_le_bytes());
                } else {
                    ram[at ^ 1] = value as u8;
                }
                self.pvc_command(at);
                return;
            }
            _ => {}
        }
        if addr >= 0x2ffff0 && self.cart.len() > BANK {
            // Only three bank lines. Absent sockets select the first bank.
            let bank = value as u8 & 7;
            self.set_bank(if self.valid_bank(bank) { bank } else { 0 });
        }
    }

    fn pvc_command(&mut self, at: usize) {
        let fixed = (u32::from(self.cart[0x108]) & 0x10) << 16;
        let Protection::Pvc { ram, base } = &mut self.protection else {
            return;
        };
        match at {
            // Unpack a color into five bits per channel and the dark bit.
            0x1fe0..=0x1fe1 => {
                let [low, high] = [ram[0x1fe0], ram[0x1fe1]];
                ram[0x1fe2] = (low & 15) << 1 | high >> 4 & 1;
                ram[0x1fe3] = low >> 4 << 1 | high >> 5 & 1;
                ram[0x1fe4] = (high & 15) << 1 | high >> 6 & 1;
                ram[0x1fe5] = high >> 7;
            }
            // And back again.
            0x1fe8..=0x1feb => {
                let [red, green, blue, dark] = [0x1fe8, 0x1fe9, 0x1fea, 0x1feb].map(|i| ram[i]);
                ram[0x1fec] = red >> 1 | green >> 1 << 4;
                ram[0x1fed] =
                    blue >> 1 | (red & 1) << 4 | (green & 1) << 5 | (blue & 1) << 6 | dark << 7;
            }
            0x1ff0..=0x1ff3 => {
                // The lowest and highest bits read back clear, but still
                // count this time.
                let bank = u32::from_le_bytes([ram[0x1ff1], ram[0x1ff2], ram[0x1ff3], 0]);
                *base = bank + fixed;
                ram[0x1ff0] = 0xa0;
                ram[0x1ff1] &= 0xfe;
                ram[0x1ff3] &= 0x7f;
                self.set_bank(0);
            }
            _ => {}
        }
    }

    pub(super) fn reset_bank(&mut self) {
        if let Protection::Pvc { base, .. } = &mut self.protection {
            *base = BANK as u32;
        }
        if let Protection::Header { command, .. } = &mut self.protection {
            *command = 0;
        }
        self.set_bank(0);
    }
}

#[cfg(test)]
mod tests;
