//! Only the audio devices' ROMs. FBNeo 88e7f4a5 d_cps2.cpp and
//! CpsGetROMs in cps.cpp. See docs/reference.md for terms.

use super::SoundBoard;
use crate::media::{Archive, Member};

struct Layout {
    id: &'static str,
    program: &'static [Member],
    samples: [Member; 2],
}

const AUDIO: &[Layout] = &[
    Layout {
        id: "avsp",
        program: &[Member::new(0x20000, 0x2d3b4220)],
        samples: [
            Member::new(0x200000, 0x83499817),
            Member::new(0x200000, 0xf4110d49),
        ],
    },
    Layout {
        id: "sfa3",
        program: &[
            Member::new(0x20000, 0xde810084),
            Member::new(0x20000, 0x72445dc4),
        ],
        samples: [
            Member::new(0x400000, 0x1c89eed1),
            Member::new(0x400000, 0xf392b13a),
        ],
    },
];

/// Validated Z80 and sample regions for one sound board. This is not an
/// identification or validation of the rest of the game.
pub struct SoundRoms {
    id: &'static str,
    program: Vec<u8>,
    samples: Vec<u8>,
}

impl SoundRoms {
    /// Read the audio members of an Alien vs. Predator or Street Fighter
    /// Alpha 3 parent ZIP, identified by size and CRC. Ignore non-audio data.
    ///
    /// # Errors
    /// Rejects incomplete, ambiguous, mixed or corrupt sound regions.
    pub fn load(parent: &[u8]) -> Result<Self, String> {
        Self::load_from(parent, AUDIO)
    }

    fn load_from(parent: &[u8], layouts: &[Layout]) -> Result<Self, String> {
        let mut archive = Archive::open(parent)?;
        let mut candidates = layouts.iter().filter(|layout| {
            layout
                .program
                .iter()
                .chain(&layout.samples)
                .any(|&chip| archive.contains(chip))
        });
        let layout = candidates
            .next()
            .ok_or("unrecognized CPS-2 audio members")?;
        if candidates.next().is_some() {
            return Err("mixed CPS-2 sound regions".into());
        }
        let mut program = Vec::new();
        for &chip in layout.program {
            program.extend(archive.read(chip)?);
        }
        let mut samples = Vec::new();
        for chip in layout.samples {
            let mut data = archive.read(chip)?;
            // These parents use word-wide sample chips, not linear SIMMs.
            for pair in data.as_chunks_mut::<2>().0 {
                pair.swap(0, 1);
            }
            samples.extend(data);
        }
        Ok(Self {
            id: layout.id,
            program,
            samples,
        })
    }

    /// Short name of the matched sound layout.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// Connect a freshly powered sound board to these ROMs.
    ///
    /// # Errors
    /// The Z80 fixed bank must be present.
    pub fn power_on(&self) -> Result<SoundBoard<'_>, &'static str> {
        SoundBoard::new(&self.program, &self.samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    const TEST: &[Layout] = &[
        Layout {
            id: "first",
            program: &[Member::new(2, 0x30694c07), Member::new(2, 0xeb3c8bb0)],
            samples: [Member::new(4, 0xa6669d7d), Member::new(4, 0x4d0ca3eb)],
        },
        Layout {
            id: "second",
            program: &[Member::new(4, 0xe03b8bdf)],
            samples: [Member::new(4, 1), Member::new(4, 2)],
        },
    ];

    fn load(members: &[&str]) -> Result<SoundRoms, String> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (i, data) in members.iter().enumerate() {
            zip.start_file(format!("{i}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        SoundRoms::load_from(&zip.finish().unwrap().into_inner(), TEST)
    }

    #[test]
    fn sound_program_is_linear_but_samples_reverse_each_word() {
        let roms = load(&["4567", "CD", "unrelated", "AB", "0123"]).unwrap();
        assert_eq!(roms.id(), "first");
        assert_eq!(roms.program, b"ABCD");
        assert_eq!(roms.samples, b"10325476");
        assert!(roms.power_on().is_err());
    }

    #[test]
    fn rejects_incomplete_duplicate_and_mixed_regions() {
        assert!(load(&["AB", "CD", "0123"]).is_err());
        assert!(load(&["AB", "CD", "0123", "4567", "AB"]).is_err());
        assert!(load(&["AB", "CD", "0123", "4567", "89ab"]).is_err());
        assert!(load(&["unrelated"]).is_err());
    }
}
