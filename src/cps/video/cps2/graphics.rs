//! Nonlinear four-chip banks in standard CPS-2 parent layouts.
//! FBNeo 88e7f4a5 d_cps2.cpp and cps.cpp. See docs/reference.md.

use super::super::unpack;
use crate::media::{Archive, Member};

pub struct Layout<'a> {
    pub id: &'static str,
    pub banks: &'a [(usize, [u32; 4])],
}

impl Layout<'_> {
    // CpsGetROMs uses the largest chip as the stride for ascending
    // sizes (19xx), but packs decreasing banks together (avsp, ddsom).
    fn stride(&self) -> usize {
        if self.banks.is_sorted_by_key(|&(size, _)| size) {
            self.banks.last().map_or(0, |&(size, _)| size * 8)
        } else {
            0
        }
    }

    pub fn pen_count(&self) -> usize {
        let stride = self.stride();
        self.banks
            .iter()
            .map(|(size, _)| stride.max(size * 8))
            .sum()
    }
}

pub const LAYOUTS: &[Layout] = &[
    Layout {
        id: "avsp",
        banks: &[
            (0x200000, [0x8f8b5ae4, 0xb00280df, 0x94403195, 0xe1981245]),
            (0x100000, [0x39933b1e, 0x85412860, 0x2e2beb06, 0xe4798d1a]),
        ],
    },
    Layout {
        id: "sfa3",
        banks: &[
            (0x400000, [0x0f7a60d9, 0x8e933741, 0xd6e98147, 0xf31a728a]),
            (0x400000, [0x5ff98297, 0x52b5bdee, 0x40631ed5, 0x763409b4]),
        ],
    },
    Layout {
        id: "19xx",
        banks: &[
            (0x080000, [0x427aeb18, 0x63bdbf54, 0x2dfe18b5, 0xcbef9579]),
            (0x200000, [0xe916967c, 0x6e75f3db, 0x2213e798, 0xab9d5b96]),
        ],
    },
    Layout {
        id: "ddsom",
        banks: &[
            (0x400000, [0xa46b4e6e, 0xd5fc50fc, 0x837c0867, 0xbb0ec21c]),
            (0x200000, [0x6d824ce2, 0x79682ae5, 0xacddd149, 0x117fb0c0]),
        ],
    },
    Layout {
        id: "spf2t",
        banks: &[(0x100000, [0x2d4881cb, 0x4b0fd1be, 0xe43aac33, 0x7f536ff1])],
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
        Self::load_from(&mut Archive::open(bytes)?, LAYOUTS)
    }

    pub(in crate::cps) fn load_from(
        archive: &mut Archive<'_>,
        layouts: &[Layout],
    ) -> Result<Self, String> {
        let mut found = layouts.iter().filter(|layout| {
            layout.banks.iter().any(|&(size, crcs)| {
                crcs.iter()
                    .any(|&crc| archive.contains(Member::new(size, crc)))
            })
        });
        let layout = found.next().ok_or("unknown CPS-2 graphics layout")?;
        if found.next().is_some() {
            return Err("mixed CPS-2 graphics banks".into());
        }
        let stride = layout.stride();
        let mut pens = Vec::with_capacity(layout.pen_count());
        for &(size, crcs) in layout.banks {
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
            // A zero-filled packed gap is transparent in raw pen order.
            if size * 8 < stride {
                pens.resize(pens.len() + stride - size * 8, 15);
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
