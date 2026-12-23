//! Nonlinear four-chip banks in the two CPS-2 parent layouts.
//! FBNeo 88e7f4a5 d_cps2.cpp and cps.cpp. See docs/reference.md.

use super::super::unpack;
use crate::media::{Archive, Member};

struct Layout {
    id: &'static str,
    banks: [(usize, [u32; 4]); 2],
}
const LAYOUTS: &[Layout] = &[
    Layout {
        id: "avsp",
        banks: [
            (0x200000, [0x8f8b5ae4, 0xb00280df, 0x94403195, 0xe1981245]),
            (0x100000, [0x39933b1e, 0x85412860, 0x2e2beb06, 0xe4798d1a]),
        ],
    },
    Layout {
        id: "sfa3",
        banks: [
            (0x400000, [0x0f7a60d9, 0x8e933741, 0xd6e98147, 0xf31a728a]),
            (0x400000, [0x5ff98297, 0x52b5bdee, 0x40631ed5, 0x763409b4]),
        ],
    },
];

/// Device-order pen numbers. The upper address lines wrap at the next
/// power of two, but a hole in the last bank is not an alias of bank zero.
pub struct Graphics {
    id: &'static str,
    pens: Vec<u8>,
}

impl Graphics {
    /// Decode only the graphics chips from a supported parent ZIP. This
    /// does not validate other regions or establish a runnable game.
    ///
    /// # Errors
    /// Rejects incomplete, mixed, duplicate and corrupt graphics sets.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        let mut archive = Archive::open(bytes)?;
        let mut found = LAYOUTS.iter().filter(|layout| {
            layout.banks.iter().any(|&(size, crcs)| {
                crcs.iter()
                    .any(|&crc| archive.contains(Member::new(size, crc)))
            })
        });
        let layout = found.next().ok_or("unknown CPS-2 graphics layout")?;
        if found.next().is_some() {
            return Err("mixed CPS-2 graphics banks".into());
        }
        let mut pens = Vec::with_capacity(layout.banks.iter().map(|(size, _)| size * 8).sum());
        for (size, crcs) in layout.banks {
            let [a, b, c, d] = crcs.map(|crc| Member::new(size, crc));
            let chips = [
                archive.read(a)?,
                archive.read(b)?,
                archive.read(c)?,
                archive.read(d)?,
            ];
            for start in (0..size).step_by(0x80000) {
                decode_block(
                    chips.each_ref().map(|chip| &chip[start..start + 0x80000]),
                    &mut pens,
                );
            }
        }
        Ok(Self {
            id: layout.id,
            pens,
        })
    }

    /// Matched graphics layout, independent of the program revision.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// Raw pens in fetch order, with 15 transparent.
    pub fn pens(&self) -> &[u8] {
        &self.pens
    }
}

// Within each half-megabyte of a chip, the two words of each longword
// belong to different halves of the destination. Adjacent chip pairs
// contribute the low and high planes of eight pixels each.
fn decode_block(chips: [&[u8]; 4], out: &mut Vec<u8>) {
    for half in [0, 2] {
        for i in (half..chips[0].len()).step_by(4) {
            for [a, b] in chips.as_chunks::<2>().0 {
                out.extend(unpack([a[i], a[i + 1], b[i], b[i + 1]]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_word_follows_all_first_words_in_the_block() {
        let mut out = Vec::new();
        decode_block(
            [
                &[128, 64, 0, 0, 0, 0, 0, 0],
                &[32, 16, 0, 0, 0, 0, 0, 0],
                &[255, 255, 0, 0, 0, 0, 0, 0],
                &[0, 0, 0, 128, 0, 1, 0, 0],
            ],
            &mut out,
        );
        assert_eq!(out.len(), 64);
        assert_eq!(&out[..8], &[1, 2, 4, 8, 0, 0, 0, 0]);
        assert_eq!(&out[8..16], &[3; 8]);
        assert_eq!(out[31], 8);
        assert_eq!(out[40], 8);
    }
}
