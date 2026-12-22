//! MVS main processor diagnostics for the two reviewed parent sets.
//!
//! Behavioral reference: FBNeo 88e7f4a5, NeoLoadCode, NeoUpdateVector,
//! MapVectorTable and NeoMapActiveCartridge. See docs/reference.md for terms.

// Declare each scalar register list once, in wire order. Compound devices
// handle their own children, variable spans and invariants separately.
macro_rules! registers {
    ($($field:ident),+ $(,)?) => {
        fn save_registers(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
            $(w.write(&self.$field)?;)+
            Ok(())
        }

        fn load_registers(&mut self, r: &mut retroflux_state::Reader<'_>) -> retroflux_state::Result<()> {
            $(self.$field = r.read()?;)+
            Ok(())
        }
    };
}

mod board;
mod calendar;
mod sound;
mod video;
mod ym;

use crate::catalog::{self, Placement};
use crate::media::Archive;
pub use board::{Boot, Boundary, Inputs};

const BANK: usize = 0x100000;
const BIOS_BASE: u32 = 0xc00000;
const VECTOR_BYTES: u32 = 0x80;

/// 68000 registers and first instruction word observed on the reset bus.
#[derive(Debug, PartialEq, Eq)]
pub struct ResetFetch {
    /// Parent set ID from the validated cartridge, not the archive filename.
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
    sound: Vec<u8>,
    samples: Vec<u8>,
    graphics: video::Graphics,
    bios: Vec<u8>,
    board_vectors: bool,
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
            vec![0; BANK],
            bios,
            sound,
            vec![0; 256],
            graphics,
        )
    }

    /// Check all required streams and assemble the CPU-visible program regions.
    ///
    /// # Errors
    /// Rejects unsupported, incomplete, ambiguous or corrupt pilot media.
    pub fn load(parent: &[u8], firmware: &[u8]) -> Result<Self, String> {
        let mut game = Archive::open(parent).map_err(|e| format!("parent: {e}"))?;
        let set = catalog::identify(&game)?;
        if game.len() != set.sprites.len() + set.samples.len() + 3 {
            return Err(format!("{}: unexpected parent member count", set.id));
        }
        let sound = game.read(set.sound)?;
        // Both boards share the V region between A and Delta-T. NeoLoadADPCM
        // places chips at V1 strides, leaving the short final socket padded.
        let stride = set.samples[0].size;
        let mut samples = vec![0; set.samples.len() * stride];
        for (slot, &member) in samples.chunks_exact_mut(stride).zip(set.samples) {
            slot[..member.size].copy_from_slice(&game.read(member)?);
        }
        let cart = game
            .read(set.program)
            .map_err(|e| format!("{}: {e}", set.id))?;
        let mut board = Archive::open(firmware).map_err(|e| format!("neogeo.zip: {e}"))?;
        let bios = board.program(catalog::MVS_EUR, &[catalog::SM1], false)?;
        let chips = set
            .sprites
            .iter()
            .map(|&m| game.read(m))
            .collect::<Result<_, _>>()?;
        let graphics = video::Graphics::new(
            set.width,
            game.read(set.fixed)?,
            board.read(catalog::SFIX)?,
            chips,
        );
        Ok(Self::assemble(
            set.id,
            set.placement,
            cart,
            bios,
            sound,
            samples,
            graphics,
        ))
    }

    fn assemble(
        set: &'static str,
        placement: Placement,
        mut cart: Vec<u8>,
        bios: Vec<u8>,
        sound: Vec<u8>,
        samples: Vec<u8>,
        graphics: video::Graphics,
    ) -> Self {
        if matches!(placement, Placement::ExchangeHalves) {
            let half = cart.len() / 2;
            cart.rotate_left(half);
        }
        // FBNeo rounds the allocation up before choosing the mapping. A 512 KiB
        // P1 has a zero-filled upper half, not a second copy of its first half.
        cart.resize(cart.len().next_multiple_of(BANK), 0);
        Self {
            set,
            cart,
            sound,
            samples,
            graphics,
            bios,
            board_vectors: true,
        }
    }

    /// Restore the board vector latch and sample the two vectors and first word.
    ///
    /// # Errors
    /// Returns an error on an odd PC or a fetch outside the modeled ROMs.
    pub fn reset_fetch(&mut self) -> Result<ResetFetch, String> {
        self.board_vectors = true;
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
        // Only the first 128 bytes trade places; the rest of both pages stay put.
        let (region, offset) = match address {
            0..VECTOR_BYTES if self.board_vectors => (&self.bios, address as usize),
            0..=0x0fffff => (&self.cart, address as usize),
            0x200000..=0x2fffff => {
                let bank = if self.cart.len() > BANK { BANK } else { 0 };
                (&self.cart, bank + (address as usize - 0x200000))
            }
            BIOS_BASE..=0xc7ffff => {
                let offset = address - BIOS_BASE;
                if self.board_vectors && offset < VECTOR_BYTES {
                    (&self.cart, offset as usize)
                } else {
                    (&self.bios, offset as usize)
                }
            }
            _ => return None,
        };
        // P1 and SP1 dumps store the low byte of each 68000 word first.
        Some(u16::from_le_bytes([
            *region.get(offset)?,
            *region.get(offset + 1)?,
        ]))
    }

    /// Write a vector-select strobe. Returns false for unmodeled registers.
    pub fn write_byte(&mut self, address: u32, _value: u8) -> bool {
        match address & 0xff001f {
            0x3a0003 => self.board_vectors = true,
            0x3a0013 => self.board_vectors = false,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests;
