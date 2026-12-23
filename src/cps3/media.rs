//! Graphics and sample SIMMs only. FBNeo 88e7f4a5 d_cps3.cpp (identities)
//! and cps3run.cpp (RomUser interleave); see docs/reference.md.

use super::Board;
use crate::media::{Archive, Member};

const CHIP: usize = 0x200000;
type Layout = (&'static str, &'static [u32]);
const LAYOUTS: &[Layout] = &[
    (
        "jojo",
        &[
            0xde7fc9c1, 0x43d053d3, 0x2ffd7fa5, 0x4da4985b, 0xfde98d72, 0xedb2a266, 0xbe7cf319,
            0x56fe1a9f, 0xc4e7bf68, 0xb62b2719, 0x18d15809, 0x9af0ad79, 0x4124c1f0, 0x5e001fd1,
            0x9affa23b, 0x2511572a, 0x797615fc, 0x734fd162,
        ],
    ),
    (
        "redearth",
        &[
            0x83350cc5, 0x56734de6, 0x800ea0f1, 0x97e9146c, 0x0cb1d648, 0x7a1099f0, 0xaeff8f54,
            0xf770acd0, 0x301e56f2, 0x2048e103, 0xc9433455, 0xc02171a8, 0x2ddbf276, 0xfea820a6,
            0xc7528df1, 0x2449cf3b, 0x424451b9, 0x9b8cb56b,
        ],
    ),
    (
        "sfiii",
        &[
            0x080b3bd3, 0x5c356f2f, 0xf9c97a45, 0x09de3ead, 0x7dd7e1f3, 0x47a03a3a, 0xe9eb7a26,
            0x7f44395c, 0x9ac080fc, 0x6e2c4c94, 0x8afc22d4, 0x9f3873b8, 0x166b3c97, 0xe5ea2547,
            0xe85b9fdd, 0x362c01b7, 0x9bc108b2, 0xc6f1c066,
        ],
    ),
    (
        "sfiii2",
        &[
            0xdab2d766, 0x1f2aa34b, 0x6f1a04eb, 0xe05ef205, 0xaffb074f, 0x6962872e, 0x6eed87de,
            0xe18f479e, 0x764c2503, 0x3e16af6e, 0x215705e6, 0xe30cbd9c, 0x4185ded9, 0x4e8db013,
            0x08df48ce, 0xbb8f80a5, 0xebdc4787, 0x6b7c550e, 0x56ff8c50, 0x3f2ac3e9, 0x48cda50e,
            0x520c0af6, 0x2edc5986, 0x93ffa199,
        ],
    ),
    (
        "sfiii3",
        &[
            0x7baa1f79, 0x234bf8fe, 0xd9ebc308, 0x293cba77, 0x6055e747, 0x499aa6fc, 0x6c13879e,
            0xcf4f8ede, 0x091fd5ba, 0x0bca8917, 0xa0fd578b, 0x4bf8c699, 0x137b8785, 0x4fb70671,
            0x832374a4, 0x1c88576d, 0xc67d9190, 0x6cb79868, 0xdf69930e, 0x333754e0, 0x78f6d417,
            0x8ccad9b1, 0x85de59e5, 0xee7e29b3, 0x8da69042, 0x1c8c7ac4, 0xa671341d, 0x1a990249,
            0x20cb39ac, 0x5f844b2f, 0x450e8d28, 0xcc5f4187,
        ],
    ),
];

/// Immutable shared graphics and PCM data. A layout does not identify a CPU revision.
pub struct Media {
    id: &'static str,
    data: Vec<u8>,
}

impl Media {
    /// Read the paired device SIMMs from an in-memory parent ZIP. Other regions
    /// are neither loaded nor executed.
    ///
    /// # Errors
    /// Rejects mixed, incomplete, duplicated or corrupt device media.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        Self::assemble(&mut Archive::cps3(bytes)?, LAYOUTS, CHIP)
    }

    fn assemble(
        archive: &mut Archive<'_>,
        layouts: &[Layout],
        size: usize,
    ) -> Result<Self, String> {
        let chip = |crc| Member::new(size, crc);
        let mut matches = layouts
            .iter()
            .filter(|(_, ids)| ids.iter().any(|&crc| archive.contains(chip(crc))));
        let &(id, ids) = matches.next().ok_or("unknown CPS-3 device media")?;
        if matches.next().is_some() {
            return Err("mixed CPS-3 device layouts".into());
        }
        let (pairs, tail) = ids.as_chunks::<2>();
        if !tail.is_empty() {
            return Err("unpaired CPS-3 data SIMM".into());
        }
        let mut data = Vec::with_capacity(ids.len() * size);
        for &[a, b] in pairs {
            let even = archive.read(chip(a))?;
            let odd = archive.read(chip(b))?;
            // Retain physical byte order. DMA and PCM apply different lane selectors.
            for (high, low) in even.into_iter().zip(odd) {
                data.extend([high, low]);
            }
        }
        Ok(Self { id, data })
    }

    /// Device layout name, independent of ZIP filename.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// Connect this device region to a linear SH-2 diagnostic and raw EEPROM.
    ///
    /// # Errors
    /// Returns the same reset-vector validation errors as [Board::new].
    pub fn power_on<'a>(
        &'a self,
        program: &'a [u32],
        image: [u8; 512],
    ) -> Result<Board<'a>, &'static str> {
        Board::new(program, &self.data, image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn load(chips: &[&str]) -> Result<Media, String> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (index, bytes) in chips.iter().enumerate() {
            zip.start_file(index.to_string(), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes.as_bytes()).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        Media::assemble(
            &mut Archive::cps3(&bytes)?,
            &[
                ("test", &[0xa6669d7d, 0x4d0ca3eb]),
                ("other", &[0xe03b8bdf, 0]),
            ],
            4,
        )
    }

    #[test]
    fn simm_lanes_follow_socket_order_not_zip_order() {
        let media = load(&["4567", "unrelated", "0123"]).unwrap();
        assert_eq!(media.data, b"04152637");
        assert_eq!(media.id(), "test");
        let mut board = media
            .power_on(&[8, 0x02080000, 0xaffe0009], [42; 512])
            .unwrap();
        board.advance(Default::default()).unwrap();
        assert_eq!(board.configuration(), &[42; 512]);
    }

    #[test]
    fn reject_partial_duplicate_and_mixed_data_chips() {
        assert!(load(&["0123"]).is_err());
        assert!(load(&["0123", "4567", "4567"]).is_err());
        assert!(load(&["0123", "4567", "89ab"]).is_err());
    }
}
