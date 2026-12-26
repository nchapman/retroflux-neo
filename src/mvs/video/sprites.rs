//! Active MVS cartridge, normal XRGB8888 layer settings. Behavioral sources:
//! FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab, d_neogeo.cpp,
//! neogeo.cpp (C lanes and planes), neo_run.cpp (slot sizing,
//! NeoInitZoomROM), neo_sprite.cpp and generated neo_sprite_func.h dispatch
//! into neo_sprite_render.h (libretro USE_SPEEDHACKS).
//! Team FB Neo © 2004–2025; Final Burn © 2001 Dave. Retain LICENSE-FBNeo
//! including MAME notices; see docs/reference.md for terms and provenance.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};
use std::ops::Range;
use std::sync::Arc;

pub(super) const BANKS: usize = 381;

// The pin's renderer locals outlive a draw, slot selection and soft reset.
// The bank cutoff alone is recomputed at display start.
pub(super) struct State {
    pub(super) banks: usize,
    strip: Strip,
    // Derived geometry only; tile words and palettes remain live per slice.
    layout: Layout,
    opaque: Vec<Option<Box<Painted>>>,
}

#[derive(Default)]
struct Layout {
    controls: Vec<u16>,
    width: usize,
    banks: usize,
    input: Strip,
    output: Strip,
    visible: Vec<(usize, Strip)>,
    compressed: usize,
    frame: Option<SpriteFrame>,
}

// Dense, vertically compressed strips require individual source lookups
// on every scanline. Keep only a complete sprite pass over a flat clear;
// the fixed layer is still composited from live data after every pass.
struct SpriteFrame {
    graphics: Arc<()>,
    animation: u16,
    background: u32,
    words: Vec<u16>,
    palette: Vec<u32>,
    pixels: Vec<u32>,
}

impl Layout {
    fn resolve(&mut self, vram: &[u16], width: usize, banks: usize, strip: &mut Strip) {
        let controls = &vram[0x8000..0x8400 + banks];
        if self.width == width
            && self.banks == banks
            && self.input == *strip
            && self.controls == controls
        {
            *strip = self.output;
            return;
        }
        self.frame = None;
        self.compressed = 0;
        self.controls.clear();
        self.controls.extend_from_slice(controls);
        self.width = width;
        self.banks = banks;
        self.input = *strip;
        self.visible.clear();
        for bank in 0..banks {
            strip.advance(vram, bank, width);
            let pixels = i32::from(strip.x_zoom) + 1;
            if strip.size != 0 && strip.x > -pixels && strip.x < width as i32 {
                self.compressed += usize::from(strip.y_zoom != 255);
                self.visible.push((bank, *strip));
            }
        }
        self.output = *strip;
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            banks: BANKS,
            strip: Strip::default(),
            layout: Layout::default(),
            opaque: (0..1024).map(|_| None).collect(),
        }
    }
}

impl State {
    pub(super) fn copy_latches(&mut self, other: &Self) {
        self.banks = other.banks;
        self.strip = other.strip;
    }

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.strip.save_registers(w)
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        let mut strip = Strip::default();
        strip.load_registers(r)?;
        if strip.y > 511 || strip.size > 63 || strip.x_zoom > 15 {
            return Err("invalid MVS sprite chain".into());
        }
        self.strip = strip;
        Ok(())
    }

    // NeoSpriteCalcLimit finds one exclusive upper bound for the entire frame.
    // Even offscreen columns count; only vertical coverage matters here.
    pub(super) fn bank_limit(&mut self, vram: &[u16]) -> usize {
        let mut end = 0;
        let strip = &mut self.strip;
        for line in 0..240 {
            let mut count = 0;
            for (bank, &control) in vram[0x8200..0x8200 + BANKS].iter().enumerate() {
                if control & 64 == 0 {
                    strip.y = (512 - (control >> 7)) & 511;
                    strip.size = (control & 63) as u8;
                }
                if (line + 512 - strip.y) & 511 < u16::from(strip.size) * 16 {
                    end = end.max(bank + 1);
                    count += 1;
                    if count == 96 {
                        break;
                    }
                }
            }
        }
        end
    }
}

// Each step adds one source column; the selected columns stay in screen order.
const X_ORDER: [usize; 16] = [8, 4, 12, 2, 14, 6, 10, 0, 9, 3, 15, 7, 13, 1, 11, 5];

pub(in crate::mvs) struct Sprites {
    // Keep an identity alive across slot exchanges without retaining ROMs.
    identity: Arc<()>,
    // Sixteen packed rows per tile, low nibble leftmost.
    tiles: Vec<[u64; 16]>,
    coverage: Vec<u8>,
    columns: [[usize; 16]; 16],
    rows: Vec<[u8; 256]>,
}

impl Sprites {
    pub(in crate::mvs) fn new(chips: Vec<Vec<u8>>) -> Self {
        let (pairs, remainder) = chips.as_chunks::<2>();
        assert!(remainder.is_empty(), "expected C pairs");
        let (last, prefix) = pairs.split_last().expect("expected C pairs");
        for [low, high] in pairs {
            assert_eq!(low.len(), high.len(), "unmatched C pair");
            assert!(
                !low.is_empty() && low.len().is_multiple_of(64),
                "expected whole C tiles"
            );
        }
        let stride = prefix
            .iter()
            .map(|[low, _]| low.len() / 64)
            .max()
            .unwrap_or(0);
        let count = prefix.len() * stride + last[0].len() / 64;
        // Empty sockets within the address mask read as transparent, not mirrors.
        let mut tiles = vec![[0; 16]; count.next_power_of_two()];
        let mut coverage = vec![0; tiles.len()];
        for (pair, [low, high]) in pairs.iter().enumerate() {
            let (low, _) = low.as_chunks::<64>();
            let (high, _) = high.as_chunks::<64>();
            for (index, (a, b)) in low.iter().zip(high).enumerate() {
                let index = pair * stride + index;
                let tile = &mut tiles[index];
                for (y, row) in tile.iter_mut().enumerate() {
                    // Each chip carries two planes. The right half comes first.
                    for x in 0..16 {
                        let i = 2 * y + if x < 8 { 32 } else { 0 };
                        let bit = |byte: u8| u64::from((byte >> (x % 8)) & 1);
                        let pen =
                            bit(a[i]) | bit(a[i + 1]) << 1 | bit(b[i]) << 2 | bit(b[i + 1]) << 3;
                        *row |= pen << (4 * x);
                    }
                }
                coverage[index] = if *tile == [0; 16] {
                    0
                } else if tile.iter().all(|&row| !mixed(row)) {
                    2
                } else {
                    1
                };
            }
        }
        let columns = std::array::from_fn(|zoom| {
            let mut selected = X_ORDER;
            selected[..=zoom].sort_unstable();
            selected
        });
        // A source line enters the zoom table at its bit-reversed priority.
        // Only the first zoom+1 entries are ever sampled in the speedhack path.
        let rows = (0..=255u8)
            .map(|zoom| {
                let mut selected = [0xff; 256];
                for rank in 0..=zoom {
                    selected[rank as usize] = (rank ^ 0x11).reverse_bits();
                }
                selected[..=zoom as usize].sort_unstable();
                selected
            })
            .collect();
        Self {
            identity: Arc::new(()),
            tiles,
            coverage,
            columns,
            rows,
        }
    }

    pub(in crate::mvs) fn draw(
        &self,
        target: &mut [u32],
        state: &mut State,
        lines: Range<usize>,
        vram: &[u16],
        animation: u16,
        palette: &[u32],
    ) {
        let width = target.len() / 224;
        assert!(matches!(width, 304 | 320) && target.len() == width * 224);
        assert!(vram.len() >= 65536 && palette.len() >= 4096);
        assert!(lines.start >= 16 && lines.end <= 240);
        let palettes = palette.as_chunks::<16>().0;
        state
            .layout
            .resolve(vram, width, state.banks, &mut state.strip);
        let words = &vram[..state.banks * 64];
        let background = target[0];
        let cache = state.layout.compressed >= 64
            && lines == (16..240)
            && target.iter().all(|&p| p == background);
        if cache
            && let Some(frame) = &state.layout.frame
            && Arc::ptr_eq(&frame.graphics, &self.identity)
            && frame.animation == animation & 7
            && frame.background == background
            && frame.words == words
            && frame.palette == palette
        {
            target.copy_from_slice(&frame.pixels);
            return;
        }
        for &(bank, strip) in &state.layout.visible {
            let pixels = usize::from(strip.x_zoom) + 1;
            let columns = &self.columns[pixels - 1][..pixels];
            let rows = &self.rows[usize::from(strip.y_zoom)];
            let first = (lines.start + 512 - usize::from(strip.y)) & 511;
            let mut y = lines.start;
            while y < lines.end {
                let distance = (first + y - lines.start) & 511;
                let (source, span) = strip.span(distance, first, rows);
                let count = span.min(lines.end - y);
                let start = y;
                y += count;
                let Some(source) = source else { continue };
                let address = bank * 64 + 2 * (source / 16);
                let attr = vram[address + 1];
                let number = usize::from(vram[address]) | (usize::from(attr & 0xf0) << 12);
                let mask = match attr & 12 {
                    0 => 0,
                    4 => 3,
                    _ => 7,
                };
                let tile =
                    ((number & !mask) | (usize::from(animation) & mask)) & (self.tiles.len() - 1);
                let coverage = self.coverage[tile];
                if coverage == 0 {
                    continue;
                }
                let colors = &palettes[usize::from(attr >> 8)];
                let flip_y = if attr & 2 != 0 { 15 } else { 0 };
                if coverage == 2
                    && pixels == 16
                    && strip.x >= 0
                    && strip.x as usize + 16 <= width
                    && count >= 4
                {
                    let key = (tile, attr & 1);
                    let entry = state.opaque[tile & 1023].get_or_insert_with(|| {
                        Box::new(Painted {
                            key: (usize::MAX, 0),
                            graphics: self.identity.clone(),
                            colors: [0; 16],
                            rows: [[0; 16]; 16],
                        })
                    });
                    if entry.key != key
                        || &entry.colors != colors
                        || !Arc::ptr_eq(&entry.graphics, &self.identity)
                    {
                        entry.key = key;
                        entry.graphics = self.identity.clone();
                        entry.colors = *colors;
                        for (row, &data) in entry.rows.iter_mut().zip(&self.tiles[tile]) {
                            for (x, pixel) in row.iter_mut().enumerate() {
                                let col = if attr & 1 == 0 { x } else { 15 - x };
                                *pixel = colors[((data >> (4 * col)) & 15) as usize];
                            }
                        }
                    }
                    #[cfg(feature = "profile")]
                    crate::profile::count(|w| w.sprite_rows[0] += count as u64);
                    for offset in 0..count {
                        let base = (start + offset - 16) * width + strip.x as usize;
                        target[base..base + 16]
                            .copy_from_slice(&entry.rows[((source + offset) & 15) ^ flip_y]);
                    }
                    continue;
                }
                let tile = &self.tiles[tile];
                for offset in 0..count {
                    let data = tile[((source + offset) & 15) ^ flip_y];
                    if data != 0 {
                        let base = (start + offset - 16) * width;
                        plot_row(
                            &mut target[base..base + width],
                            strip.x,
                            data,
                            columns,
                            attr & 1 != 0,
                            colors,
                        );
                    }
                }
            }
        }
        if cache {
            state.layout.frame = Some(SpriteFrame {
                graphics: self.identity.clone(),
                animation: animation & 7,
                background,
                words: words.to_vec(),
                palette: palette.to_vec(),
                pixels: target.to_vec(),
            });
        }
    }
}

struct Painted {
    key: (usize, u16),
    graphics: Arc<()>,
    colors: [u32; 16],
    rows: [[u32; 16]; 16],
}

fn mixed(data: u64) -> bool {
    data.wrapping_sub(0x1111_1111_1111_1111) & !data & 0x8888_8888_8888_8888 != 0
}

fn plot_row(
    dest: &mut [u32],
    left: i32,
    data: u64,
    columns: &[usize],
    flip: bool,
    colors: &[u32; 16],
) {
    // The common unshrunk, unclipped row needs neither column lookups
    // nor per-pixel clipping. Reverse nibble order once for a flipped row.
    if columns.len() == 16 && left >= 0 && left as usize + 16 <= dest.len() {
        // Subtract one per nibble: a previously clear high bit can
        // become set only on borrow. The first borrow proves a zero pen;
        // propagation into later nibbles doesn't affect the yes/no test.
        let mixed = mixed(data);
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.sprite_rows[usize::from(mixed)] += 1);
        let dest = &mut dest[left as usize..left as usize + 16];
        let data = if flip {
            let bytes = data.swap_bytes();
            ((bytes & 0x0f0f_0f0f_0f0f_0f0f) << 4) | ((bytes & 0xf0f0_f0f0_f0f0_f0f0) >> 4)
        } else {
            data
        };
        if !mixed {
            for (x, pixel) in dest.iter_mut().enumerate() {
                *pixel = colors[((data >> (4 * x)) & 15) as usize];
            }
            return;
        }
        for (x, pixel) in dest.iter_mut().enumerate() {
            let pen = ((data >> (4 * x)) & 15) as usize;
            if pen != 0 {
                *pixel = colors[pen];
            }
        }
    } else {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.sprite_rows[2] += 1);
        for (dx, &x) in columns.iter().enumerate() {
            let pen = ((data >> (4 * x)) & 15) as usize;
            let dx = if flip { columns.len() - 1 - dx } else { dx };
            if pen != 0
                && let Some(pixel) = dest.get_mut((left + dx as i32) as usize)
            {
                *pixel = colors[pen];
            }
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Strip {
    x: i32,
    y: u16,
    x_zoom: u8,
    y_zoom: u8,
    size: u8,
}

impl Strip {
    registers!(x, y, x_zoom, y_zoom, size);

    fn advance(&mut self, vram: &[u16], bank: usize, width: usize) {
        let zoom = vram[0x8000 + bank];
        let control = vram[0x8200 + bank];
        if control & 64 == 0 {
            self.x = i32::from(vram[0x8400 + bank] >> 7) - (320 - width) as i32 / 2;
            self.y = (512 - (control >> 7)) & 511;
            self.size = (control & 63) as u8;
            self.y_zoom = zoom as u8;
        } else {
            self.x = self.x.wrapping_add(i32::from(self.x_zoom) + 1);
        }
        // Empty strips neither replace the horizontal zoom nor wrap X.
        if self.size != 0 {
            if self.x >= 480 {
                self.x -= 512;
            }
            self.x_zoom = ((zoom >> 8) & 15) as u8;
        }
    }

    // Return a run of consecutive rows from one tile or a gap. At full
    // height both halves (including repeats) map directly to the ring.
    // Short strips can skip to wrap without changing the slice entry.
    fn span(&self, d: usize, first: usize, rows: &[u8; 256]) -> (Option<usize>, usize) {
        if d >= usize::from(self.size) * 16 {
            (None, 512 - d)
        } else if self.y_zoom == 255 {
            (Some(d), 16 - d % 16)
        } else {
            (self.source(d, first, rows), 1)
        }
    }

    // Two 16-tile halves are anchored at opposite ends of the 512-line ring.
    // Sizes >32 allow one extra copy inward from each end. A copy begun in
    // the first half of the ring finishes even if it crosses the midpoint;
    // a raster slice beginning past the midpoint starts from the other end.
    fn source(&self, d: usize, first: usize, rows: &[u8; 256]) -> Option<usize> {
        let h = usize::from(self.y_zoom) + 1;
        let repeat = self.size > 32;
        // The speedhack tries the preceding copy once. If the slice enters
        // the back half even earlier, it abandons the strip, not just that
        // row. A later raster slice gets a fresh entry point.
        if repeat && d >= 256 && h < 128 && first < 512 - 2 * h {
            return None;
        }
        if d < h {
            Some(rows[d] as usize)
        } else if repeat && first.min(d) < 256 && d < 2 * h {
            Some(256 + rows[d - h] as usize)
        } else if d >= 512 - h {
            Some(256 + rows[d + h - 512] as usize)
        } else if repeat && d >= 256 && d >= 512 - 2 * h {
            Some(rows[d + 2 * h - 512] as usize)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Vec<u32> {
        (0..4096).map(|pen| 0x8000 | pen).collect()
    }

    fn bank(vram: &mut [u16], index: usize, x: u16, y: u16, size: u16, zoom: u16) {
        vram[0x8000 + index] = zoom;
        vram[0x8200 + index] = ((512 - y) << 7) | size;
        vram[0x8400 + index] = x << 7;
    }

    #[test]
    fn cutoff_uses_the_highest_qualifying_bank_even_on_hidden_or_wrapped_rows() {
        let mut vram = vec![0; 65536];
        assert_eq!(State::default().bank_limit(&vram), 0);
        // At y=16 the first 96 consume the line. At y=0 the last
        // wrapped strip qualifies, raising the cutoff for *all* lines.
        for i in 0..96 {
            bank(&mut vram, i, 0, 16, 1, 0);
        }
        bank(&mut vram, 180, 0, 16, 1, 0);
        bank(&mut vram, 380, 0, 240, 1, 0);
        assert_eq!(State::default().bank_limit(&vram), 96);
        bank(&mut vram, 200, 0, 497, 1, 0);
        assert_eq!(State::default().bank_limit(&vram), 201);
        bank(&mut vram, 380, 0, 239, 1, 0);
        assert_eq!(State::default().bank_limit(&vram), 381);
    }

    #[test]
    fn cutoff_shares_vertical_latches_but_leaves_horizontal_zoom_untouched() {
        let mut vram = vec![0; 65536];
        let mut state = State::default();
        bank(&mut vram, 0, 12, 0, 32, 0x7ff);
        state.strip.advance(&vram, 0, 320);
        vram[0x8200..0x8200 + BANKS].fill(64);
        assert_eq!(state.bank_limit(&vram), 96);
        bank(&mut vram, 1, 123, 18, 7, 0);
        state.bank_limit(&vram);
        state.strip.advance(&vram, 0, 320);
        assert_eq!((state.strip.x, state.strip.y), (20, 18));
        assert_eq!((state.strip.y_zoom, state.strip.size), (255, 7));
    }

    #[test]
    fn entering_full_wrap_before_the_last_two_copies_skips_the_half() {
        let sprites = Sprites::new(vec![vec![0xff; 64]; 2]);
        let mut vram = vec![0; 65536];
        // At line 16 the distance is 383: one row too early for either
        // trailing copy at height 64. A fresh slice at line 17 can enter.
        bank(&mut vram, 0, 0, 145, 33, 63);
        let mut state = State::default();
        let mut target = vec![0; 320 * 224];
        sprites.draw(&mut target, &mut state, 16..18, &vram, 0, &palette());
        assert_eq!(target[320], 0);
        sprites.draw(&mut target, &mut state, 17..18, &vram, 0, &palette());
        assert_eq!(target[320], 0x800f);
    }

    #[test]
    fn lanes_half_order_flips_crop_and_slice() {
        let mut chips = vec![vec![0; 64]; 2];
        chips[0][32] = 1;
        chips[0][33] = 2;
        chips[1][32] = 4;
        chips[1][33] = 8;
        chips[1][0] = 1;
        let sprites = Sprites::new(chips);
        let mut vram = vec![0; 65536];
        bank(&mut vram, 0, 8, 16, 1, 0xfff);
        bank(&mut vram, 1, 16, 16, 1, 0xfff);
        vram[1] = 0x1200;
        vram[65] = 0xff03;
        let mut state = State::default();
        let mut target = vec![42; 304 * 224];
        sprites.draw(&mut target, &mut state, 16..31, &vram, 0, &palette());
        assert_eq!(
            &target[..9],
            &[0x8121, 0x8122, 0x8124, 0x8128, 42, 42, 42, 42, 0x8124]
        );
        assert!(target[9..].iter().all(|&pixel| pixel == 42));
        sprites.draw(&mut target, &mut state, 31..32, &vram, 0, &palette());
        assert_eq!(
            &target[15 * 304 + 20..15 * 304 + 24],
            &[0x8ff8, 0x8ff4, 0x8ff2, 0x8ff1]
        );
    }

    #[test]
    fn full_width_rows_match_scalar_pens_for_every_transparency_mask() {
        let colors = std::array::from_fn(|i| i as u32 + 100);
        let columns: [usize; 16] = std::array::from_fn(|i| i);
        for mask in 0..=u16::MAX {
            let data = columns.iter().fold(0u64, |packed, &i| {
                let pen = if mask & (1 << i) != 0 { i % 15 + 1 } else { 0 };
                packed | (pen as u64) << (4 * i)
            });
            for flip in [false, true] {
                let mut line = [77; 18];
                plot_row(&mut line, 1, data, &columns, flip, &colors);
                let mut expected = [77; 18];
                for i in columns {
                    if mask & (1 << i) != 0 {
                        expected[if flip { 16 - i } else { i + 1 }] = colors[i % 15 + 1];
                    }
                }
                assert_eq!(line, expected);
            }
        }
    }

    #[test]
    fn dense_zoomed_pass_keeps_live_inputs_across_frames_and_slots() {
        let mut chips = vec![vec![0xff; 128]; 2];
        chips[0][64..].fill(0);
        let sprites = Sprites::new(chips);
        let other = Sprites::new(vec![vec![0; 128]; 2]);
        let mut state = State {
            banks: 64,
            ..State::default()
        };
        let mut vram = vec![0; 65536];
        for i in 0..64 {
            bank(&mut vram, i, i as u16, 16, 1, 0xfe);
        }
        let mut colors = palette();
        let mut frame = vec![0; 320 * 224];
        for pass in 0..11 {
            frame.fill(u32::from(pass >= 6));
            match pass {
                3 => vram[1] = 0x104,
                4 => colors[31] = 123,
                7 => frame[319] = 7,
                8 => vram[0x8400] = 80 << 7,
                _ => {}
            }
            let gfx = if pass == 9 { &other } else { &sprites };
            let animation = u16::from(pass >= 5);
            let mut expected = frame.clone();
            let mut fresh = State {
                banks: 64,
                ..State::default()
            };
            for lines in [16..128, 128..240] {
                gfx.draw(&mut expected, &mut fresh, lines, &vram, animation, &colors);
            }
            gfx.draw(&mut frame, &mut state, 16..240, &vram, animation, &colors);
            assert_eq!(frame, expected, "pass {pass}");
        }
    }

    #[test]
    fn repeated_slices_use_live_tiles_palette_and_changed_control_words() {
        let sprites = Sprites::new(vec![vec![0xff; 64]; 2]);
        let mut state = State {
            banks: 1,
            ..State::default()
        };
        let mut vram = vec![0; 65536];
        let mut frame = vec![0; 320 * 224];
        let mut colors = palette();
        bank(&mut vram, 0, 0, 16, 1, 0xfff);
        for line in 16..22 {
            match line {
                18 => vram[1] = 0x100,
                19 => colors[31] = 123,
                20 => vram[0x8400] = 16 << 7,
                21 => vram[0x8200] = 64, // inherit X and advance again
                _ => {}
            }
            sprites.draw(&mut frame, &mut state, line..line + 1, &vram, 0, &colors);
        }
        for (line, (x, color)) in [
            (0, 0x800f),
            (0, 0x800f),
            (0, 0x801f),
            (0, 123),
            (16, 123),
            (32, 123),
        ]
        .into_iter()
        .enumerate()
        {
            let mut expected = [0; 320];
            expected[x..x + 16].fill(color);
            assert_eq!(&frame[line * 320..(line + 1) * 320], &expected);
        }
    }

    #[test]
    fn cached_opaque_tiles_match_uncached_lines_as_their_inputs_change() {
        // Every pixel is opaque and differs by row, column and tile.
        let graphics = |seed: usize| {
            let mut chips = vec![vec![0; 1026 * 64]; 2];
            for tile in [1, 1025] {
                for y in 0..16 {
                    for x in 0..16 {
                        let pen = (x + 3 * y + tile / 256 + seed) % 15 + 1;
                        let i = tile * 64 + 2 * y + if x < 8 { 32 } else { 0 };
                        for plane in 0..4 {
                            chips[plane / 2][i + plane % 2] |=
                                ((pen >> plane & 1) << (x % 8)) as u8;
                        }
                    }
                }
            }
            Sprites::new(chips)
        };
        let (first, second) = (graphics(0), graphics(5));
        let mut colors = palette();
        let mut vram = vec![0; 65536];
        let mut state = State {
            banks: 1,
            ..State::default()
        };
        // Tiles 1 and 1025 compete for one entry. X=304 touches the edge.
        for (pass, (sprites, tile, attr, x)) in [
            (&first, 1, 0x100, 0),
            (&first, 1, 0x101, 0),
            (&first, 1, 0x102, 304),
            (&first, 1, 0x103, 304),
            (&first, 1025, 0x103, 40),
            (&first, 1, 0x100, 40),
            (&second, 1, 0x100, 40),
            (&second, 1, 0x200, 40),
            (&second, 1, 0x200, 40),
            (&second, 1, 0x200, 305),
        ]
        .into_iter()
        .enumerate()
        {
            if pass == 8 {
                colors[2 * 16 + 7] = 123;
            }
            bank(&mut vram, 0, x, 16, 1, 0xfff);
            vram[0] = tile;
            vram[1] = attr;
            let mut lines = vec![0; 320 * 224];
            for y in 16..32 {
                // A fresh state and a single line never reach the cache.
                let mut fresh = State {
                    banks: 1,
                    ..State::default()
                };
                sprites.draw(&mut lines, &mut fresh, y..y + 1, &vram, 0, &colors);
                assert!(fresh.opaque.iter().all(Option::is_none));
            }
            let mut frame = vec![0; 320 * 224];
            for slice in [16..19, 19..23, 23..32] {
                sprites.draw(&mut frame, &mut state, slice, &vram, 0, &colors);
            }
            assert!(state.opaque[1].is_some());
            assert!(frame == lines, "pass {pass}");
        }
    }

    #[test]
    fn empty_anchors_still_seed_chains_and_the_next_slice() {
        let sprites = Sprites::new(vec![vec![0xff; 64]; 2]);
        let mut vram = vec![0; 65536];
        bank(&mut vram, 0, 40, 16, 1, 0xfff);
        bank(&mut vram, 2, 80, 19, 0, 0x77);
        vram[0x8203] = 64;
        let mut state = State {
            banks: 4,
            ..State::default()
        };
        let mut frame = vec![0; 320 * 224];
        sprites.draw(&mut frame, &mut state, 16..17, &vram, 0, &palette());
        assert_eq!(state.strip.x, 96);
        assert_eq!(
            (state.strip.y, state.strip.size, state.strip.y_zoom),
            (19, 0, 0x77)
        );
        assert_eq!(frame.iter().filter(|&&p| p != 0).count(), 16);
        bank(&mut vram, 3, 100, 21, 0, 0x66);
        sprites.draw(&mut frame, &mut state, 17..18, &vram, 0, &palette());
        assert_eq!(
            (state.strip.x, state.strip.y, state.strip.y_zoom),
            (100, 21, 0x66)
        );
        assert_eq!(state.strip.x_zoom, 15);
    }

    #[test]
    fn sprite_spans_match_individual_samples_across_tiles_and_slice_edges() {
        let mut chips = vec![vec![0; 4 * 64]; 2];
        for (plane, chip) in chips.iter_mut().enumerate() {
            for (i, byte) in chip.iter_mut().enumerate().skip(64) {
                *byte = (i * 37 + plane * 19) as u8;
            }
        }
        let sprites = Sprites::new(chips);
        let palette = palette();
        let mut vram = vec![0; 65536];
        for tile in 0..32 {
            vram[2 * tile] = (tile % 4) as u16;
            vram[2 * tile + 1] = (tile as u16 * 0x800) | (tile / 4 % 4) as u16;
        }
        let mut state = State {
            banks: 1,
            ..State::default()
        };
        for (width, x, y, size, zoom) in [
            (320, 304, 107, 33, 0xfff),
            (304, 8, 497, 9, 0xfff),
            (304, 4, 26, 32, 0xfff),
            (320, 311, 17, 31, 0xfff),
            (320, 15, 95, 33, 0xfbf),
            (304, 6, 32, 32, 0x9ab),
        ] {
            bank(&mut vram, 0, x, y, size, zoom);
            let mut frame = vec![42; width * 224];
            let mut expected = frame.clone();
            let strip = &mut Strip::default();
            strip.advance(&vram, 0, width);
            let rows = &sprites.rows[strip.y_zoom as usize];
            let columns = &sprites.columns[strip.x_zoom as usize][..=strip.x_zoom as usize];
            for lines in [16..29, 29..30, 30..177, 177..240] {
                sprites.draw(&mut frame, &mut state, lines.clone(), &vram, 0, &palette);
                let first = (lines.start + 512 - y as usize) & 511;
                for line in lines {
                    let d = (line + 512 - y as usize) & 511;
                    if d >= usize::from(size) * 16 {
                        continue;
                    }
                    let Some(source) = strip.source(d, first, rows) else {
                        continue;
                    };
                    let address = (source / 16) * 2;
                    let tile = &sprites.tiles[vram[address] as usize];
                    let attr = vram[address + 1];
                    let row = if attr & 2 == 0 {
                        source % 16
                    } else {
                        15 - source % 16
                    };
                    for dx in 0..columns.len() {
                        let screen = (strip.x + dx as i32) as usize;
                        let col = columns[if attr & 1 == 0 {
                            dx
                        } else {
                            columns.len() - dx - 1
                        }];
                        let pen = (tile[row] >> (4 * col)) as usize & 15;
                        if screen < width && pen != 0 {
                            expected[(line - 16) * width + screen] =
                                palette[(attr >> 8) as usize * 16 + pen];
                        }
                    }
                }
            }
            assert_eq!(frame, expected);
        }
    }

    #[test]
    fn short_final_pair_padding_and_masked_aliases() {
        // The 2:2:1 geometry of pbobblen, scaled down to five tiles.
        let mut chips = vec![vec![0; 128]; 4];
        chips.extend([vec![0; 64], vec![0xff; 64]]);
        let sprites = Sprites::new(chips);
        let mut vram = vec![0; 65536];
        for (i, tile) in [4, 5, 6, 7, 12].into_iter().enumerate() {
            bank(&mut vram, i, i as u16, 16, 1, 255);
            vram[i * 64] = tile;
        }
        let mut state = State::default();
        let mut target = vec![0; 320 * 224];
        sprites.draw(&mut target, &mut state, 16..17, &vram, 0, &palette());
        assert_eq!(&target[..5], &[0x800c, 0, 0, 0, 0x800c]);
    }

    #[test]
    fn animation_modes_high_tile_bits_and_last_visible_bank() {
        // Four pairs of 4 MiB C chips: both upper tile bits select C7/C8.
        let mut chips = vec![vec![0; 0x400000]; 8];
        chips[2][64 * 2] = 1;
        chips[7][64 * 6] = 1;
        let sprites = Sprites::new(chips);
        let mut vram = vec![0; 65536];
        for i in 0..382 {
            bank(&mut vram, i, 0, 16, 1, 255);
            vram[i * 64 + 1] = 0x34;
        }
        vram[380 * 64 + 1] = 0x013c;
        vram[379 * 64] = 4;
        vram[0x8400 + 379] = 128;
        vram[378 * 64 + 1] = 0x14;
        vram[0x8400 + 378] = 256;
        let mut state = State::default();
        let mut target = vec![0; 320 * 224];
        sprites.draw(&mut target, &mut state, 16..17, &vram, 14, &palette());
        assert_eq!(&target[..3], &[0x8014, 0x8004, 0x8001]);
    }

    #[test]
    fn chain_inherits_vertical_sampling_and_wraps_after_clipped_column() {
        let mut chips = vec![vec![0; 64]; 2];
        chips[0][16] = 0xff;
        chips[0][48] = 0xff;
        let sprites = Sprites::new(chips);
        let mut vram = vec![0; 65536];
        bank(&mut vram, 0, 510, 16, 1, 0x300);
        bank(&mut vram, 1, 120, 80, 64, 0x1ff);
        vram[64 + 2 * 8 + 1] = 0x0100;
        bank(&mut vram, 2, 319, 16, 1, 0xf00);
        let mut state = State::default();
        let mut target = vec![0; 320 * 224];
        sprites.draw(&mut target, &mut state, 16..240, &vram, 0, &palette());
        assert_eq!(&target[..5], &[0x8001, 0x8001, 0x8011, 0x8011, 0]);
        assert_eq!(target[319], 0x8001);
        assert!(target[320..].iter().all(|&pixel| pixel == 0));
    }

    #[test]
    fn zoom_samples_and_full_strip_overlap_depend_on_slice_entry() {
        let sprites = Sprites::new(vec![vec![0; 64]; 2]);
        assert_eq!(&sprites.columns[5][..6], &[2, 4, 6, 8, 12, 14]);
        assert_eq!(
            &sprites.columns[9][..10],
            &[0, 2, 3, 4, 6, 8, 9, 10, 12, 14]
        );
        for (zoom, rows) in sprites.rows.iter().enumerate() {
            let expected: Vec<_> = (0..=255u8)
                .filter(|y| (y.reverse_bits() ^ 17) as usize <= zoom)
                .collect();
            assert_eq!(&rows[..=zoom], expected);
        }
        let strip = Strip {
            size: 33,
            y_zoom: 191,
            ..Strip::default()
        };
        let rows = &sprites.rows[191];
        assert_eq!(strip.source(260, 230, rows), Some(256 + rows[68] as usize));
        assert_eq!(strip.source(260, 260, rows), Some(rows[132] as usize));
        let normal = Strip { size: 32, ..strip };
        assert_eq!(normal.source(260, 230, rows), None);
        assert_eq!(normal.source(320, 230, rows), Some(256 + rows[0] as usize));
    }

    #[test]
    fn wrapped_y_uses_both_halves_and_honors_short_strip_end() {
        let sprites = Sprites::new(vec![vec![0xff; 64]; 2]);
        let mut vram = vec![0; 65536];
        bank(&mut vram, 0, 0, 32, 32, 255);
        vram[63] = 0x0200;
        bank(&mut vram, 1, 1, 496, 3, 255);
        vram[64 + 5] = 0x0300;
        let mut state = State::default();
        let mut target = vec![0; 320 * 224];
        sprites.draw(&mut target, &mut state, 16..33, &vram, 0, &palette());
        for row in target.chunks(320).take(16) {
            assert_eq!(&row[..2], &[0x802f, 0x803f]);
        }
        assert_eq!(&target[16 * 320..16 * 320 + 2], &[0x800f, 0]);
    }

    #[test]
    #[should_panic(expected = "unmatched C pair")]
    fn rejects_unpaired_planes() {
        Sprites::new(vec![vec![0; 64], vec![0; 128]]);
    }
}
