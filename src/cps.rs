//! Standard CPS-1 board and CPS-2 hardware diagnostics.
//!
//! Behavioral reference: FBNeo 88e7f4a5, Cps1LoadRoms, CpsMemInit and the
//! 68000 interface's ReadWord and FetchWord. See docs/reference.md for terms.

/// Default CPS-2 main budget at 59.63 Hz.
#[cfg(any(test, feature = "diagnostics"))]
pub const CPS2_MAIN_CYCLES: u32 = 1_180_000_000 / 5963;

mod board;
mod catalog;
#[cfg(any(test, feature = "diagnostics"))]
pub mod eeprom;
#[cfg(any(test, feature = "diagnostics"))]
pub mod qsound;
#[cfg(any(test, feature = "diagnostics"))]
pub mod raster_board;
mod sound;
mod video;
#[cfg(any(test, feature = "diagnostics"))]
pub use video::cps2;

#[cfg(test)]
pub(crate) use board::test_board;
pub use board::{Boot, Boundary, Inputs};

use crate::media::Archive;
use catalog::{A_BOARD_PLDS, SETS, Set};

/// 68000 vectors and first instruction word sampled at reset.
#[derive(Debug, PartialEq, Eq)]
pub struct ResetFetch {
    /// Validated parent ID, independent of archive and member names.
    pub set: &'static str,
    /// Initial supervisor stack pointer.
    pub stack: u32,
    /// Initial program counter, before masking to the 24-bit bus.
    pub pc: u32,
    /// First instruction word, not decoded or executed.
    pub word: u16,
}

/// Standard boards map the same ROM for data and instruction fetches.
pub struct ProgramBus {
    set: &'static str,
    wiring: catalog::Wiring,
    words: Vec<u16>,
    pixels: Vec<u8>,
    stars: Vec<u8>,
    audio: sound::Roms,
}

impl ProgramBus {
    /// Validate a self-contained CPS-1 parent ZIP by size and CRC.
    /// Keep the programs, samples and decoded tiles resident. Listed PLDs may be omitted.
    ///
    /// # Errors
    /// Rejects unsupported, incomplete, ambiguous, mixed or corrupt archives.
    pub fn load(parent: &[u8]) -> Result<Self, String> {
        Self::load_from(parent, SETS)
    }

    fn load_from(parent: &[u8], sets: &[Set]) -> Result<Self, String> {
        let mut archive = Archive::open(parent).map_err(|e| format!("parent: {e}"))?;
        Self::select(&mut archive, sets)?.ok_or_else(|| "unsupported CPS-1 parent program".into())
    }

    pub(crate) fn try_load(archive: &mut Archive<'_>) -> Result<Option<Self>, String> {
        Self::select(archive, SETS)
    }

    fn select(archive: &mut Archive<'_>, sets: &[Set]) -> Result<Option<Self>, String> {
        let mut candidates = sets.iter().filter(|s| archive.contains(s.lanes[0][0]));
        let Some(set) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Err("multiple CPS-1 parent programs".into());
        }
        Self::assemble(archive, set)
            .map(Some)
            .map_err(|e| format!("{}: {e}", set.id))
    }

    fn assemble(archive: &mut Archive<'_>, set: &Set) -> Result<Self, String> {
        let mut expected = set.lanes.len() * 2
            + usize::from(set.tail.is_some())
            + set.tiles.len()
            + 1
            + set.samples.len();
        for &member in A_BOARD_PLDS.iter().chain(set.optional) {
            if archive.contains(member) {
                archive.read(member)?;
                expected += 1;
            }
        }
        if archive.len() != expected {
            return Err("unexpected parent member count".into());
        }
        let mut samples = Vec::new();
        for &member in set.samples {
            samples.extend(archive.read(member)?);
        }

        // FBNeo places the first chip at odd offsets of a low-byte-first buffer.
        // Build logical words directly, without a host-endian memory overlay.
        let mut words = Vec::with_capacity(0x80000);
        for &[high, low] in set.lanes {
            let high = archive.read(high)?;
            let low = archive.read(low)?;
            words.extend(
                high.into_iter()
                    .zip(low)
                    .map(|(h, l)| u16::from_be_bytes([h, l])),
            );
        }
        if let Some((member, order)) = set.tail {
            let data = archive.read(member)?;
            let (pairs, _) = data.as_chunks::<2>();
            let decode = match order {
                catalog::WordOrder::Little => u16::from_le_bytes,
                catalog::WordOrder::Big => u16::from_be_bytes,
            };
            words.extend(pairs.iter().copied().map(decode));
        }
        let (pixels, stars) = video::decode(archive, set.tiles, set.wiring.display)?;
        Ok(Self {
            set: set.id,
            wiring: set.wiring,
            pixels,
            stars,
            audio: sound::Roms {
                program: archive.read(set.sound)?,
                samples,
            },
            words,
        })
    }

    /// Read an aligned word in the 24-bit ROM window; no mirrors or open-bus values.
    pub fn read_word(&self, address: u32) -> Option<u16> {
        let address = address & 0xffffff;
        if address & 1 != 0 {
            return None;
        }
        self.words.get((address / 2) as usize).copied()
    }

    /// Read one ROM byte in 68000 address order.
    pub fn read_byte(&self, address: u32) -> Option<u8> {
        let word = self.read_word(address & !1)?;
        Some(word.to_be_bytes()[(address & 1) as usize])
    }

    /// Sample the supervisor stack pointer, initial PC and first instruction.
    ///
    /// # Errors
    /// Rejects an odd PC or a fetch outside program ROM.
    pub fn reset_fetch(&self) -> Result<ResetFetch, String> {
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
}

#[cfg(test)]
mod tests;
