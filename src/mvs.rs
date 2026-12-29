//! MVS main processor diagnostics for standard cartridges.
//!
//! Behavioral reference: FBNeo 88e7f4a5, NeoLoadCode, NeoUpdateVector,
//! NeoLoadADPCM, MapVectorTable, Bankswitch and NeoMapActiveCartridge.
//! Team FB Neo © 2004–2025; Final Burn © 2001 Dave. See LICENSE-FBNeo
//! (including MAME notices) and docs/reference.md for terms.

mod board;
mod cabinet;
mod card;
pub(crate) use card::Card;
mod calendar;
mod cipher;
mod protection;
mod sound;
mod video;
mod ym;

use crate::catalog::{self, Board, Placement, Wiring};
use crate::media::{Archive, Member};
pub use board::{Boot, Boundary};
pub use cabinet::{Inputs, Panel};
use protection::Protection;

const BANK: usize = 0x100000;
const BIOS_BASE: u32 = 0xc00000;
const VECTOR_BYTES: u32 = 0x80;

/// 68000 registers and first instruction word observed on the reset bus.
#[derive(Debug, PartialEq, Eq)]
pub struct ResetFetch {
    /// Set ID from the validated cartridge, not the archive filename.
    pub set: &'static str,
    /// Initial supervisor stack pointer.
    pub stack: u32,
    /// Initial program counter.
    pub pc: u32,
    /// Word fetched from the initial PC. Not decoded or executed.
    pub word: u16,
}

/// Diagnostic view of one slot's program and vector mapping, not a playable core.
pub struct ProgramBus {
    set: &'static str,
    cart: Vec<u8>,
    bank: u8,
    // Where the switched window starts in the cartridge, from `bank`.
    window: usize,
    protection: Protection,
    // Addresses its data reads answer, checked before the window.
    guarded: std::ops::Range<u32>,
    /// The controls this cartridge was built for.
    panel: Panel,
    /// Leaves the coin switches off the board's usual port.
    no_coins: bool,
    /// Runs on its own system ROM, so it can't share a motherboard.
    own_bios: bool,
    /// A one-game board, whose system ROM never shows the cartridge's vectors.
    dedicated: bool,
    sound: Vec<u8>,
    samples: Vec<u8>,
    delta: Option<Vec<u8>>,
    graphics: video::Graphics,
    bios: Vec<u8>,
    bios_index: u8,
    sm1: Vec<u8>,
    board_vectors: bool,
    empty: bool,
}

/// The motherboard's chips from neogeo.zip.
struct System {
    /// The BIOS found, which isn't always the one asked for.
    index: u8,
    bios: Vec<u8>,
    sm1: Vec<u8>,
    sfix: Vec<u8>,
}

impl System {
    fn load(firmware: &[u8], wanted: u8) -> Result<Self, String> {
        if usize::from(wanted) >= catalog::SYSTEM_ROMS.len() {
            return Err("invalid MVS BIOS selection".into());
        }
        let mut archive = Archive::open_firmware(firmware)?;
        let missing: Vec<_> = catalog::REQUIRED_SYSTEM_ROMS
            .iter()
            .filter(|(_, chip)| !archive.members().contains(chip))
            .map(|(name, chip)| format!("{name} (CRC {:08x})", chip.crc))
            .collect();
        if !missing.is_empty() {
            return Err(format!("missing {}", missing.join(", ")));
        }
        let index = catalog::available_bios(wanted, archive.members());
        Ok(Self {
            index,
            bios: archive.read_first(catalog::SYSTEM_ROMS[usize::from(index)].1)?,
            sm1: archive.read_first(catalog::SM1)?,
            sfix: archive.read_first(catalog::SFIX)?,
        })
    }
}

/// The 128 KiB banks a JAMMA board shows with its switches set to Asia/Europe:
/// one at the start, chosen by the lowest region switch, then one by both.
fn dedicated_bios(rom: &[u8]) -> Vec<u8> {
    [1, 2, 2, 2]
        .iter()
        .flat_map(|bank| &rom[bank * 0x20000..][..0x20000])
        .copied()
        .collect()
}

impl ProgramBus {
    // Generated ROMs for no-content SDK and export checks. The same scheduler,
    // input ports, sound chip and video DAC execute as for a loaded cartridge.
    pub(crate) fn self_test() -> Self {
        let mut bios = vec![0; 0x20000];
        bios[..8].copy_from_slice(&[0x10, 0, 0x00, 0xff, 0xc0, 0, 0x80, 0]);
        let words: &[u16] = &[
            0x1039, 0x0030, 0, // MOVE.B P1,D0
            0x13c0, 0x0010, 1, // MOVE.B D0,work RAM+1
            0x13c0, 0x0040, 0x1fff, // MOVE.B D0,background low
            0x13c0, 0x0030, 1,      // watchdog kick
            0x60e6, // BRA start
        ];
        for (slot, word) in bios[0x80..].as_chunks_mut::<2>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        let mut sound = Vec::new();
        for (address, value) in [(0, 128), (7, 0x3e), (8, 12)] {
            // LD A,reg; OUT (4),A; LD A,value; OUT (5),A
            sound.extend([0x3e, address, 0xd3, 4, 0x3e, value, 0xd3, 5]);
        }
        sound.push(0x76); // HALT
        let graphics = video::Graphics::new(
            320,
            vec![0; 0x20000],
            vec![0; 0x20000],
            vec![vec![0; 64]; 2],
        );
        Self::assemble(
            "self-test",
            Placement::Linear,
            vec![vec![0; BANK]],
            bios,
            sound,
            vec![0; 256],
            graphics,
        )
    }

    /// Check all required streams and assemble the CPU-visible program regions.
    ///
    /// # Errors
    /// Rejects unsupported, incomplete, ambiguous or corrupt media.
    pub fn load(parent: &[u8], firmware: &[u8]) -> Result<Self, String> {
        Self::load_with_bios(parent, firmware, 0)
    }

    pub(crate) fn load_with_bios(
        parent: &[u8],
        firmware: &[u8],
        index: u8,
    ) -> Result<Self, String> {
        let mut game = Archive::open(parent).map_err(|e| format!("parent: {e}"))?;
        let set = catalog::identify(game.members())?;
        Self::load_cartridge(&mut game, set, firmware, index)
    }

    pub(crate) fn load_cartridge(
        game: &mut Archive<'_>,
        set: &catalog::Set,
        firmware: &[u8],
        index: u8,
    ) -> Result<Self, String> {
        let mut sound = game.read_first(set.sound)?;
        let dedicated = set.wiring == Wiring::Dedicated;
        if dedicated || set.wiring == Wiring::Cmc50 {
            sound = cipher::sound(sound);
        }
        let mut samples = Self::read_samples(game, set.samples)?;
        cipher::samples(set.board, &mut samples);
        let cart = set
            .program
            .iter()
            .map(|&m| game.read_first(m))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{}: {e}", set.id))?;
        let System {
            index,
            bios,
            mut sm1,
            sfix,
        } = System::load(firmware, index).map_err(|e| format!("neogeo.zip: {e}"))?;
        // FBNeo only lets a Universe BIOS replace a cartridge's own.
        let (index, bios) = match set.bios {
            Some(own) if dedicated => (0, dedicated_bios(&game.read_first(own)?)),
            Some(own) if !catalog::is_universe(index) => (0, game.read_first(own)?),
            _ => (index, bios),
        };
        // The one-slot v6 board has no sound program of its own.
        if index == 0 || set.bios.is_some() {
            sm1.clear();
        }
        let chips = set
            .sprites
            .iter()
            .map(|&m| game.read_first(m))
            .collect::<Result<_, _>>()?;
        let chips = cipher::sprites(set.wiring, chips, &sound);
        let text = match set.fixed {
            Some(chip) => game.read_first(chip)?,
            None if dedicated => cipher::dedicated_text(&chips),
            None => cipher::text(&chips),
        };
        let mut graphics = video::Graphics::new(set.width, text, sfix, chips);
        graphics.alternate_text = set.alternate_text;
        // NeoInitSprites, once per slot. The home run scene depends on it.
        graphics.limit_sprites = matches!(set.id, "bstars" | "bstarsh");
        let mut program =
            Self::assemble(set.id, set.placement, cart, bios, sound, samples, graphics);
        let mut start = 0;
        for &member in set.overlay {
            let chip = game.read_first(member)?;
            program.cart[start..start + chip.len()].copy_from_slice(&chip);
            start += chip.len();
        }
        cipher::program(set.board, &mut program.cart);
        program.protect(Protection::new(set.board, &program.cart));
        program.panel = set.panel;
        program.no_coins = set.board == Board::VLiner;
        program.own_bios = set.bios.is_some();
        program.dedicated = dedicated;
        program.bios_index = index;
        program.sm1 = sm1;
        if !set.delta.is_empty() {
            program.delta = Some(Self::read_samples(game, set.delta)?);
        }
        Ok(program)
    }

    fn read_samples(game: &mut Archive<'_>, members: &[Member]) -> Result<Vec<u8>, String> {
        // NeoLoadADPCM uses the first chip's stride independently per region.
        // A may have a short final chip; catalog B sockets are uniform.
        let Some(stride) = members.first().map(|chip| chip.size) else {
            return Ok(Vec::new());
        };
        let mut samples = vec![0; members.len() * stride];
        let chips = samples.chunks_exact_mut(stride).zip(members);
        for (slot, &member) in chips.filter(|(_, member)| member.crc != 0) {
            slot[..member.size].copy_from_slice(&game.read_first(member)?);
        }
        Ok(samples)
    }

    fn assemble(
        set: &'static str,
        placement: Placement,
        program: Vec<Vec<u8>>,
        bios: Vec<u8>,
        sound: Vec<u8>,
        samples: Vec<u8>,
        graphics: video::Graphics,
    ) -> Self {
        let mut sockets = program.into_iter();
        let mut cart = sockets.next().expect("cartridge requires P1");
        // SWAPP is wired on P1 only. Additional sockets follow in physical order.
        match placement {
            Placement::Linear => {}
            Placement::ExchangeHalves => {
                let half = cart.len() / 2;
                cart.rotate_left(half);
            }
            Placement::Interleaved => {
                let other = sockets.next().expect("expected a P pair");
                let words = cart.as_chunks::<2>().0.iter().zip(other.as_chunks::<2>().0);
                cart = words.flat_map(|(&[a, b], &[c, d])| [a, b, c, d]).collect();
            }
            Placement::Bytes => {
                let other = sockets.next().expect("expected a P pair");
                cart = cart
                    .into_iter()
                    .zip(other)
                    .flat_map(<[u8; 2]>::from)
                    .collect();
            }
            Placement::Sma => cart.splice(..0, vec![0; BANK - cart.len()]).for_each(drop),
        }
        for chip in sockets {
            cart.extend_from_slice(&chip);
        }
        // FBNeo rounds the allocation up before choosing the mapping. A 512 KiB
        // P1 has a zero-filled upper half, not a second copy of its first half.
        cart.resize(cart.len().next_multiple_of(BANK), 0);
        let mut bios = bios;
        bios.resize(0x80000, 0);
        Self {
            set,
            bank: 0,
            window: if cart.len() > BANK { BANK } else { 0 },
            cart,
            protection: Protection::None,
            guarded: 0..0,
            panel: Panel::Standard,
            no_coins: false,
            own_bios: false,
            dedicated: false,
            sound,
            samples,
            delta: None,
            graphics,
            bios,
            bios_index: 0,
            sm1: Vec::new(),
            board_vectors: true,
            empty: false,
        }
    }

    /// Restore the board vector latch and sample the two vectors and first word.
    ///
    /// # Errors
    /// Returns an error on an odd PC or a fetch outside the modeled ROMs.
    pub fn reset_fetch(&mut self) -> Result<ResetFetch, String> {
        self.reset_mapping();
        let stack = self.vector(0)?;
        let pc = self.vector(4)?;
        let word = self
            .read_word(pc)
            .ok_or("invalid reset instruction address")?;
        Ok(ResetFetch {
            set: self.set,
            stack,
            pc,
            word,
        })
    }

    fn vector(&self, address: u32) -> Result<u32, String> {
        let high = self.read_word(address).ok_or("missing vector high word")?;
        let low = self
            .read_word(address + 2)
            .ok_or("missing vector low word")?;
        Ok(u32::from(high) << 16 | u32::from(low))
    }

    /// Read an aligned 68000 ROM word. Unmodeled addresses return `None`.
    pub fn read_word(&self, address: u32) -> Option<u16> {
        let address = address & 0xffffff;
        if address & 1 != 0 {
            return None;
        }
        if self.empty {
            match address {
                0..VECTOR_BYTES => {
                    return Some(u16::from_le_bytes([
                        self.bios[address as usize],
                        self.bios[address as usize + 1],
                    ]));
                }
                VECTOR_BYTES..=0x3ff => return Some(0),
                0x400..=0x0fffff | 0x200000..=0x2fffff => return Some(0xffff),
                _ => {}
            }
        }
        // Only the first 128 bytes trade places; the rest of both pages stay put.
        let (region, offset) = match address {
            0..VECTOR_BYTES if self.board_vectors => (&self.bios, address as usize),
            0..=0x0fffff => (&self.cart, address as usize),
            0x200000..=0x2fffff => (&self.cart, self.bank_offset(address)),
            BIOS_BASE..=0xc7ffff => {
                let offset = address - BIOS_BASE;
                if !self.empty && !self.dedicated && self.board_vectors && offset < VECTOR_BYTES {
                    (&self.cart, offset as usize)
                } else {
                    (&self.bios, offset as usize)
                }
            }
            // A JAMMA board repeats its last bank through the whole megabyte.
            0xc80000..=0xcfffff if self.dedicated => {
                (&self.bios, 0x60000 | address as usize & 0x1ffff)
            }
            _ => return None,
        };
        // P1 and SP1 dumps store the low byte of each 68000 word first.
        Some(u16::from_le_bytes([
            *region.get(offset)?,
            *region.get(offset + 1)?,
        ]))
    }

    // Even long reads use a single Sek mapping. The two 1 KiB vector
    // overlays are separate allocations; their padding is not live ROM.
    fn rom_long(&self, address: u32) -> Option<u32> {
        let hi = self.read_word(address)?;
        let lo = match address {
            0x3fe | 0xc003fe if self.board_vectors || self.empty => 0,
            0x0ffffe | 0x2ffffe if self.empty => 0xffff,
            0x0ffffe => self.cart_word(BANK),
            0x2ffffe => self.cart_word(self.window + BANK),
            _ => self.read_word(address + 2).unwrap_or(0),
        };
        Some(u32::from(hi) << 16 | u32::from(lo))
    }

    fn cart_word(&self, offset: usize) -> u16 {
        self.cart
            .get(offset..offset + 2)
            .map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    #[inline(always)]
    fn bank_offset(&self, address: u32) -> usize {
        self.window + (address as usize - 0x200000)
    }

    fn set_bank(&mut self, bank: u8) {
        self.bank = bank;
        self.window = self.window_base(bank);
    }

    fn valid_bank(&self, bank: u8) -> bool {
        match self.protection {
            Protection::Sma { .. } => bank < 64,
            Protection::Pvc { .. } => bank == 0,
            Protection::Bits { .. } => bank < 8,
            _ => bank == 0 || (bank < 8 && (1 + usize::from(bank)) * BANK < self.cart.len()),
        }
    }

    fn reset_mapping(&mut self) {
        self.map_vectors(true);
        self.reset_bank();
    }

    /// Write a vector or program-bank strobe. Returns false for unmodeled registers.
    pub fn vector_strobe(&mut self, address: u32) -> bool {
        match address & 0xff001f {
            0x3a0003 => self.map_vectors(true),
            0x3a0013 => self.map_vectors(false),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests;
