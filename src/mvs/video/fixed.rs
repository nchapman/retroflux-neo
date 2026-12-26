//! MVS fixed layer (S1 or board SFIX) and palette DAC.
//!
//! Behavioral sources: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! burn/drv/neogeo/{neo_text.cpp, neo_text_render.h, neo_palette.cpp,
//! neogeo.cpp, neo_run.cpp}, burn/devices/resnet.{cpp,h} (MAME, Couriersud,
//! resnet.h: BSD-3-Clause), burner/libretro/{libretro,retro_common}.cpp.
//! See LICENSE-FBNeo for terms and notices (Team FB Neo © 2004–2025,
//! Final Burn © 2001 Dave, MAME and contributors).

pub(in crate::mvs) struct Fixed {
    tiles: Vec<Tile>,
}

struct Tile {
    rows: [[u8; 8]; 8],
    visible: u8,
}

impl Fixed {
    pub(in crate::mvs) fn new(mut raw: Vec<u8>) -> Self {
        assert!(
            matches!(raw.len(), 0x10000 | 0x20000 | 0x80000),
            "expected half, one or four fixed banks"
        );
        // The upper half of a bank with a smaller chip is transparent.
        raw.resize(raw.len().max(0x20000), 0);
        // Four vertical strips of pixel pairs, right half first. The left
        // pixel of each pair occupies the low nibble in the original dump.
        let tiles = raw
            .as_chunks::<32>()
            .0
            .iter()
            .map(|tile| {
                let mut visible = 0;
                let rows = std::array::from_fn(|y| {
                    std::array::from_fn(|x| {
                        let strip = (x ^ 4) / 2;
                        let pen = (tile[strip * 8 + y] >> (4 * (x % 2))) & 15;
                        if pen != 0 {
                            visible |= 1 << y;
                        }
                        pen
                    })
                });
                Tile { rows, visible }
            })
            .collect();
        Self { tiles }
    }

    // Row banking reads every other word in two parallel tables. A matching
    // command applies twice before consuming a new pair.
    fn row_banks(vram: &[u16]) -> [usize; 28] {
        let mut command = 0;
        let mut bank = 3;
        let mut repeat = false;
        std::array::from_fn(|_| {
            if repeat {
                repeat = false;
            } else {
                let value = vram[0x7580 + command];
                if vram[0x7500 + command] == 0x0200 && value & 0xff00 == 0xff00 {
                    bank = usize::from(!value & 3);
                    repeat = true;
                }
                command += 2;
            }
            bank
        })
    }

    /// Overlay the visible fixed cells after sprites. VRAM addresses are
    /// word indices; the caller supplies the active XRGB8888 palette bank.
    pub(in crate::mvs) fn draw(
        &self,
        target: &mut [u32],
        width: usize,
        vram: &[u16],
        palette: &[u32],
        alternate: bool,
    ) {
        assert!(matches!(width, 304 | 320));
        assert_eq!(target.len(), width * 224);
        assert_eq!(palette.len(), 4096);
        let palettes = palette.as_chunks::<16>().0;
        // The map is column-major, 32 cells tall. Drop two rows at each
        // end, plus one column on either side in the narrow display mode.
        let first = (320 - width) / 16;
        let map = &vram[0x7000..0x7500];
        let banked = self.tiles.len() > 4096;
        let rows = if banked && !alternate {
            Self::row_banks(vram)
        } else {
            [0; 28]
        };
        for (y, band) in target.chunks_exact_mut(width * 8).enumerate() {
            for x in 0..width / 8 {
                let column = first + x;
                let cell = usize::from(map[column * 32 + y + 2]);
                let bank = if banked && alternate {
                    // Each word packs six two-bit selectors, leftmost first.
                    let selectors = vram[0x7501 + y + (column / 6) * 32];
                    usize::from((!selectors >> (2 * (5 - column % 6))) & 3)
                } else {
                    rows[y]
                };
                let tile = &self.tiles[(bank << 12) + (cell & 0xfff)];
                // Blank cells leave the sprite layer untouched. For sparse
                // glyphs visit only rows that contain a nonzero pen.
                #[cfg(feature = "profile")]
                crate::profile::count(|w| w.fixed_rows += u64::from(tile.visible.count_ones()));
                let mut visible = tile.visible;
                while visible != 0 {
                    let row = visible.trailing_zeros() as usize;
                    visible &= visible - 1;
                    let start = row * width + x * 8;
                    let dest = &mut band[start..start + 8];
                    let colors = &palettes[cell >> 12];
                    for (pixel, &pen) in dest.iter_mut().zip(&tile.rows[row]) {
                        if pen != 0 {
                            *pixel = colors[usize::from(pen & 15)];
                        }
                    }
                }
            }
        }
    }
}

// Each driven input contributes its conductance to the numerator. Shadow
// adds a 150-ohm path to ground, not a second full-scale normalization.
const fn levels(pulldown: f64) -> [u32; 64] {
    let ohms = [8200.0, 3900.0, 2200.0, 1000.0, 470.0, 220.0];
    let mut table = [0; 64];
    let mut code = 0;
    while code < table.len() {
        let mut total = pulldown;
        let mut high = 0.0;
        let mut bit = 0;
        while bit < ohms.len() {
            let conductance = 1.0 / ohms[bit];
            total += conductance;
            if code & (1 << bit) != 0 {
                high += conductance;
            }
            bit += 1;
        }
        table[code] = (255.0 * high / total + 0.5) as u32;
        code += 1;
    }
    table
}

pub(in crate::mvs) fn color(word: u16, dark: bool) -> u32 {
    const DAC: [[u32; 64]; 2] = [levels(0.0), levels(1.0 / 150.0)];
    let levels = &DAC[usize::from(dark)];
    // D RGB RRRR GGGG BBBB: D is a shared *positive* low bit, independent
    // of the shadow latch. Round to the pinned 8-bit channels.
    let w = usize::from(word);
    let channel = |shift: usize, extra: usize| {
        levels[((w >> shift) & 15) * 4 + ((w >> extra) & 1) * 2 + (w >> 15)]
    };
    let r = channel(8, 14);
    let g = channel(4, 13);
    let b = channel(0, 12);
    (r << 16) | (g << 8) | b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_commands_take_two_rows_and_default_to_the_last_bank() {
        let mut raw = vec![0; 0x80000];
        for (i, bank) in raw.as_chunks_mut::<0x20000>().0.iter_mut().enumerate() {
            bank[16] = 1 + i as u8;
        }
        let mut vram = vec![0; 65536];
        vram[0x7502] = 0x0200;
        vram[0x7582] = 0xff02;
        vram[0x7504] = 0x0200;
        vram[0x7584] = 0xff03;
        let mut frame = vec![0; 320 * 224];
        let palette: Vec<_> = (0..4096).collect();
        Fixed::new(raw).draw(&mut frame, 320, &vram, &palette, false);
        let rows: Vec<_> = frame.iter().step_by(320 * 8).take(5).copied().collect();
        assert_eq!(rows, [4, 2, 2, 1, 1]);
    }

    #[test]
    fn split_channel_bits_and_shadow() {
        assert_eq!(color(0x8000, false), 0x040404);
        assert_eq!(color(0xffff, false), 0xffffff);
        for (word, normal, shadow) in [
            (0, 0, 0),
            (0x8000, 0x0020, 0),
            (0x4000, 0x0800, 0),
            (0x2000, 0x0040, 0x0020),
            (0x1000, 0x0001, 0),
            (0xabcd, 0xbe9b, 0x63af),
            (0x7fff, 0xffdf, 0x8c71),
            (0xffff, 0xffff, 0x8c71),
        ] {
            let rgb565 = |x: u32| (x >> 8 & 0xf800) | (x >> 5 & 0x07e0) | (x >> 3 & 31);
            assert_eq!(rgb565(color(word, false)), normal);
            assert_eq!(rgb565(color(word, true)), shadow);
        }
    }

    #[test]
    fn raw_pairs_overlay_only_nonzero_pens() {
        let mut raw = vec![0; 0x20000];
        let tile = &mut raw[0x1ffe0..];
        tile[16] = 0x21;
        tile[24] = 0x43;
        tile[0] = 0x65;
        tile[8] = 0x87;
        tile[15] = 0xf0;
        let mut vram = vec![0; 65536];
        vram[0x7022] = 0xffff;
        let mut frame = vec![0xaaaa; 304 * 224];
        let mut expected = frame.clone();
        expected[..8].copy_from_slice(&[241, 242, 243, 244, 245, 246, 247, 248]);
        expected[7 * 304 + 7] = 255;
        let palette: Vec<_> = (0..4096).collect();
        Fixed::new(raw).draw(&mut frame, 304, &vram, &palette, false);
        assert_eq!(frame, expected);
    }

    #[test]
    fn sparse_rows_preserve_the_underlying_pixels_for_every_visibility_mask() {
        let mut raw = vec![0; 0x20000];
        let mut vram = vec![0; 65536];
        let mut frame = vec![42; 320 * 224];
        let mut expected = frame.clone();
        for mask in 0..256 {
            let x = mask % 40;
            let y = mask / 40;
            vram[0x7000 + 32 * x + y + 2] = 0x3000 | mask as u16;
            for row in 0..8 {
                if mask & (1 << row) != 0 {
                    raw[mask * 32 + 8 + row] = 0xf0;
                    expected[(8 * y + row) * 320 + 8 * x + 7] = 63;
                }
            }
        }
        let palette: Vec<_> = (0..4096).collect();
        Fixed::new(raw).draw(&mut frame, 320, &vram, &palette, false);
        assert_eq!(frame, expected);
    }

    #[test]
    fn narrow_view_is_center_crop_of_visible_rows() {
        let mut raw = vec![0; 0x20000];
        raw[..32].fill(0x11);
        let fixed = Fixed::new(raw);
        let mut vram = vec![0; 65536];
        for (index, cell) in vram[0x7000..0x7500].iter_mut().enumerate() {
            let bank = (index / 32 + index % 32) % 16;
            *cell = (bank as u16) << 12;
        }
        let palette: Vec<_> = (0..4096).collect();
        for width in [320, 304] {
            let mut frame = vec![0; width * 224];
            fixed.draw(&mut frame, width, &vram, &palette, false);
            for (i, &pixel) in frame.iter().enumerate() {
                let x = i % width + if width == 304 { 8 } else { 0 };
                let y = i / width + 16;
                assert_eq!(pixel, (((x / 8 + y / 8) % 16) * 16 + 1) as u32);
            }
        }
    }

    #[test]
    fn a_half_size_chip_leaves_the_upper_tiles_blank() {
        let fixed = Fixed::new(vec![0x11; 0x10000]);
        let mut vram = vec![0; 65536];
        vram[0x7000..0x7500].fill(0x07ff);
        let palette: Vec<_> = (0..4096).collect();
        let mut frame = vec![42; 320 * 224];
        fixed.draw(&mut frame, 320, &vram, &palette, false);
        assert!(frame.iter().all(|&pixel| pixel == 1));
        vram[0x7000..0x7500].fill(0x0800);
        frame.fill(42);
        fixed.draw(&mut frame, 320, &vram, &palette, false);
        assert!(frame.iter().all(|&pixel| pixel == 42));
    }
}
