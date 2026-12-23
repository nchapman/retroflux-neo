//! Standard CPS-1 video and shared Capcom tile and palette paths.
//! Behavioral reference: FBNeo 88e7f4a5, capcom/cps*.cpp, ctv_do.h.

#[cfg(any(test, feature = "diagnostics"))]
pub mod cps2;
#[cfg(test)]
mod tests;

use super::ProgramBus;
use crate::media::{Archive, Member};

const WIDTH: usize = 384;
const HEIGHT: usize = 224;
const PAGE: usize = 512;

#[derive(Clone, Copy)]
pub(super) enum Layout {
    S224B,
    Stf29,
    Dm620,
    St24M1,
    Yi24B,
}

struct Controls {
    order: usize,
    enable: [u16; 3],
    priority: [usize; 4],
    palette: usize,
}

impl Layout {
    fn controls(self) -> Controls {
        match self {
            Self::S224B => Controls {
                order: 0x6e,
                enable: [2, 4, 8],
                priority: [0x66, 0x70, 0x68, 0x72],
                palette: 0x6a,
            },
            Self::Yi24B => Controls {
                order: 0x68,
                enable: [2, 8, 32],
                priority: [0x6a, 0x6c, 0x6e, 0x70],
                palette: 0x72,
            },
            Self::Stf29 | Self::Dm620 | Self::St24M1 => Controls {
                order: 0x66,
                enable: if matches!(self, Self::Stf29) {
                    [8, 16, 32]
                } else {
                    [2, 4, 8]
                },
                priority: [0x68, 0x6a, 0x6c, 0x6e],
                palette: 0x70,
            },
        }
    }

    // Convert tile numbers to 128-pixel units before applying the board's
    // bank selects. On STF29 all three scroll planes live in the last bank.
    fn map(self, layer: usize, tile: u16) -> Option<usize> {
        let address = usize::from(tile) << [1, 0, 1, 3][layer];
        let mapped = match (self, layer, address) {
            // DM620 selects the narrow banks first, then mirrors the wide bank.
            (Self::Dm620, 3, 0x8000..=0xbfff) => 0x8000 + (address & 0x1fff),
            (Self::Dm620, 0, 0x2000..=0x3fff) => 0xa000 + (address & 0x1fff),
            (Self::Dm620, _, 0..=0x1ffff) => address & 0x7fff,
            (Self::St24M1, 1, 0x7000..=0x7fff) | (Self::St24M1, 3, 0..=0x7fff) => 0x8000 + address,
            (Self::St24M1, 0, 0..=0x4fff)
            | (Self::St24M1, 2, 0x4000..=0x7fff)
            | (Self::Yi24B, 0, 0..=0x1fff)
            | (Self::Yi24B, 1, 0x4000..=0x47ff)
            | (Self::Yi24B, 2, 0x4800..=0x7fff)
            | (Self::Yi24B, 3, 0x2000..=0x3fff)
            | (Self::S224B, 0, 0..=0x43ff)
            | (Self::S224B, 1, 0x4400..=0x4bff)
            | (Self::S224B, 2, 0x6000..=0x7fff)
            | (Self::S224B, 3, 0x4c00..=0x5fff)
            | (Self::Stf29, 0, 0..=0x11fff) => address,
            (Self::Stf29, 1, 0x4000..=0x4fff)
            | (Self::Stf29, 2, 0x5000..=0x7fff)
            | (Self::Stf29, 3, 0x2000..=0x3fff) => 0x10000 + address,
            _ => return None,
        };
        Some(mapped * 128)
    }
}

// Retain raw pen numbers: 15 is transparent; priority masks and palette
// indices then need no inversion.
pub(super) fn decode(
    archive: &mut Archive<'_>,
    mut chips: &[Member],
    layout: Layout,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut pixels = Vec::with_capacity(chips.iter().map(|m| m.size * 2).sum());
    let mut stars = Vec::new();
    while let Some(first) = chips.first() {
        // One 64-bit fetch takes either eight bytes or four words. Width
        // can change at each bank, even within one parent.
        let width = if first.size < 0x80000 { 1 } else { 2 };
        let (bank, rest) = chips
            .split_at_checked(8 / width)
            .ok_or("incomplete graphics bank")?;
        if bank.iter().any(|m| m.size != first.size) || !first.size.is_multiple_of(2) {
            return Err("inconsistent graphics bank".into());
        }
        let lanes = bank
            .iter()
            .map(|&m| archive.read(m))
            .collect::<Result<Vec<_>, _>>()?;
        if pixels.is_empty() && matches!(layout, Layout::St24M1) {
            for lane in lanes.iter().step_by(4 / width).take(2) {
                stars.extend(lane.iter().step_by(width).take(4096));
            }
        }
        for offset in (0..first.size).step_by(width) {
            for half in lanes.chunks_exact(4 / width) {
                let planes = if width == 1 {
                    [
                        half[0][offset],
                        half[1][offset],
                        half[2][offset],
                        half[3][offset],
                    ]
                } else {
                    [
                        half[0][offset],
                        half[0][offset + 1],
                        half[1][offset],
                        half[1][offset + 1],
                    ]
                };
                pixels.extend(unpack(planes));
            }
        }
        chips = rest;
    }
    Ok((pixels, stars))
}

fn unpack(planes: [u8; 4]) -> [u8; 8] {
    std::array::from_fn(|x| {
        planes.iter().enumerate().fold(0, |pen, (bit, value)| {
            pen | (((value >> (7 - x)) & 1) << bit)
        })
    })
}

pub(super) struct Video {
    pub ram: Vec<u8>,
    pub registers: [u8; 256],
    pub screen: Vec<u32>,
    palette_dma: Vec<u8>,
    palette: Vec<u32>,
    objects: Vec<[u16; 4]>,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            ram: vec![0; 0x30000],
            registers: [0; 256],
            screen: vec![0; WIDTH * HEIGHT],
            palette_dma: vec![0; 12 * PAGE],
            palette: vec![0; 6 * PAGE],
            objects: Vec::with_capacity(256),
        }
    }
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn region(ram: &[u8], address: u16, alignment: usize, len: usize) -> Option<&[u8]> {
    let start = ((usize::from(address) << 8) & !(alignment - 1)).checked_sub(0x900000)?;
    ram.get(start..start + len)
}

fn rgb(value: u16) -> u32 {
    let value = u32::from(value);
    let brightness = 15 + 2 * (value >> 12);
    let component = |shift: u32| ((value >> shift) & 15) * 17 * brightness / 45;
    component(8) << 16 | component(4) << 8 | component(0)
}

// Disabled pages before the first active page do not consume source data.
fn update_palette(palette: &mut [u32], source: &[u8], pages: u8) {
    let first = pages.trailing_zeros() as usize;
    for (page, colors) in palette
        .as_chunks_mut::<PAGE>()
        .0
        .iter_mut()
        .enumerate()
        .skip(first)
    {
        if pages & (1 << page) == 0 {
            continue;
        }
        for (i, color) in colors.iter_mut().enumerate() {
            *color = rgb(word(source, ((page - first) * PAGE + i) * 2));
        }
    }
}

impl Video {
    pub fn save(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
        w.bytes(&self.ram)?;
        w.bytes(&self.registers)?;
        w.bytes(&self.palette_dma)?;
        for color in &self.palette {
            w.write(color)?;
        }
        w.write(&(self.objects.len() as u16))?;
        for object in &self.objects {
            w.write(object)?;
        }
        Ok(())
    }

    pub fn load(r: &mut retroflux_state::Reader<'_>) -> Result<Self, retroflux_sdk::CoreError> {
        let mut video = Self::default();
        r.bytes_into(&mut video.ram)?;
        r.bytes_into(&mut video.registers)?;
        r.bytes_into(&mut video.palette_dma)?;
        for color in &mut video.palette {
            *color = r.read()?;
            if *color > 0xffffff {
                return Err("invalid CPS-1 palette".into());
            }
        }
        let count = r.read::<u16>()?;
        if count > 256 {
            return Err("invalid CPS-1 object count".into());
        }
        for _ in 0..count {
            let object = r.read::<[u16; 4]>()?;
            if object[3] >= 0xff00 || object[0] | object[3] == 0 {
                return Err("invalid CPS-1 object".into());
            }
            video.objects.push(object);
        }
        Ok(video)
    }

    pub fn write(&mut self, layout: Layout, offset: usize, value: u8) {
        self.registers[offset ^ 1] = value;
        if offset != 0x0b {
            return;
        }
        if let Some(src) = region(
            &self.ram,
            word(&self.registers, 10),
            0x400,
            self.palette_dma.len(),
        ) {
            self.palette_dma.copy_from_slice(src);
        }
        let pages = self.registers[layout.controls().palette] & 63;
        update_palette(&mut self.palette, &self.palette_dma, pages);
    }

    // The two star planes share an enable but have independent scroll and
    // palette pages. Unlike tile pens, star colors index FBNeo's reversed
    // palette directly. Star control reference: loic.petit, via cps_draw.cpp.
    fn draw_stars(&mut self, stars: &[u8], frame: u64) {
        for (plane, entries) in stars.as_chunks::<4096>().0.iter().enumerate() {
            let sx = usize::from(word(&self.registers, 0x18 + plane * 4)) + 64;
            let sy = usize::from(word(&self.registers, 0x1a + plane * 4)) + 16;
            for (index, &value) in entries.iter().enumerate() {
                if value == 15 {
                    continue;
                }
                let x = ((index >> 8) * 32 + usize::from(value & 31)).wrapping_sub(sx) & 511;
                let y = index.wrapping_sub(sy) & 255;
                if x < WIDTH && y < HEIGHT {
                    let period = if value & 128 == 0 { 15 } else { 14 };
                    let color = usize::from(value >> 5) * 16 + ((frame >> 4) % period) as usize;
                    self.screen[y * WIDTH + x] = self.palette[(4 + plane) * PAGE + (color ^ 15)];
                }
            }
        }
    }

    pub fn draw(&mut self, program: &ProgramBus, frame: u64) {
        let layout = program.wiring.display;
        let controls = layout.controls();
        let order = word(&self.registers, controls.order);
        let layers: [usize; 4] =
            std::array::from_fn(|slot| usize::from(order >> (6 + 2 * slot) & 3));
        self.screen.fill(self.palette[6 * PAGE - 1]);
        if order & 0x30 != 0 && !program.stars.is_empty() {
            self.draw_stars(&program.stars, frame);
        }
        let renderer = Renderer {
            layout,
            pixels: &program.pixels,
            ram: &self.ram,
            reg: &self.registers,
            palette: &self.palette,
            masks: controls
                .priority
                .map(|offset| word(&self.registers, offset)),
        };
        let objects = region(&self.ram, word(&self.registers, 0), 0x800, 0x800);
        // An invalid table clears the slot without rotating the buffers.
        if objects.is_none() {
            self.objects.clear();
        }
        let mut previous = None;
        for (slot, &layer) in layers.iter().enumerate() {
            let duplicate = layers[slot + 1..].contains(&layer);
            if duplicate {
                previous = None;
            } else if layer == 0 {
                renderer.sprites(&mut self.screen, &self.objects);
                if let Some(below) = previous {
                    renderer.scroll(&mut self.screen, below, true);
                }
                previous = None;
            } else if order & controls.enable[layer - 1] != 0 {
                renderer.scroll(&mut self.screen, layer, false);
                previous = Some(layer);
            } else {
                previous = None;
            }
        }
        // The object list is double buffered. Changes become visible one
        // frame later, with the palette and layer order of that later frame.
        self.objects.clear();
        if let Some(table) = objects {
            for entry in table.as_chunks::<8>().0 {
                let object = [0, 2, 4, 6].map(|offset| word(entry, offset));
                if object[3] >= 0xff00 {
                    break;
                }
                if object[0] | object[3] != 0 {
                    self.objects.push(object);
                }
            }
        }
    }
}

struct Renderer<'a> {
    layout: Layout,
    pixels: &'a [u8],
    ram: &'a [u8],
    reg: &'a [u8],
    palette: &'a [u32],
    masks: [u16; 4],
}

fn tile_offset(x: usize, y: usize, size: usize) -> usize {
    // A column spans 256 vertical pixels before the next page.
    let rows = 256 / size;
    ((y & (64 - rows)) * 64 + (x & 63) * rows + y % rows) * 4
}

fn flip(coord: usize, size: usize, reversed: bool) -> usize {
    if reversed { size - 1 - coord } else { coord }
}

// Standard boards use the same column-major maps, scroll offsets, row table
// and tile flips. Address decoding and priority are board-specific.
struct Span {
    dest: std::ops::Range<usize>,
    code: u16,
    attr: u16,
    row: usize,
    left: usize,
}

fn scroll_spans(
    ram: &[u8],
    registers: &[u8],
    layer: usize,
    lines: std::ops::Range<usize>,
    mut emit: impl FnMut(Span),
) {
    let reg = |offset| word(registers, offset);
    let Some(table) = region(ram, reg(2 * layer), 0x4000, 0x4000) else {
        return;
    };
    let rows = if layer == 2 && reg(0x22) & 1 != 0 {
        region(ram, reg(8), 0x800, 0x800)
    } else {
        None
    };
    let sx = usize::from(reg(8 + 4 * layer)) + 64;
    let sy = usize::from(reg(10 + 4 * layer)) + 16;
    let size = 4 << layer;
    for y in lines {
        let row = (usize::from(reg(0x20)) + 16 + y) & 1023;
        let shift = sx + rows.map_or(0, |r| usize::from(word(r, 2 * row)));
        let mut x = 0;
        while x < WIDTH {
            let left = (x + shift) % size;
            let count = (size - left).min(WIDTH - x);
            let offset = tile_offset((x + shift) / size, (y + sy) / size, size);
            let attr = word(table, offset + 2);
            let dest = y * WIDTH + x;
            emit(Span {
                dest: dest..dest + count,
                code: word(table, offset),
                attr,
                row: flip((y + sy) % size, size, attr & 64 != 0) * size.max(16),
                left,
            });
            x += count;
        }
    }
}

fn object_tiles(x: i32, y: i32, base: usize, attr: u16, mut draw: impl FnMut(i32, i32, usize)) {
    let width = usize::from(attr >> 8 & 15) + 1;
    let height = usize::from(attr >> 12) + 1;
    for dy in 0..height {
        let py = y + flip(dy, height, attr & 64 != 0) as i32 * 16;
        if !(-15..HEIGHT as i32).contains(&py) {
            continue;
        }
        for dx in 0..width {
            let px = x + flip(dx, width, attr & 32 != 0) as i32 * 16;
            if !(-15..WIDTH as i32).contains(&px) {
                continue;
            }
            let tile = (base & !15) + 16 * dy + ((base + dx) & 15);
            draw(px, py, tile);
        }
    }
}

impl Renderer<'_> {
    fn scroll(&self, screen: &mut [u32], layer: usize, high: bool) {
        let size = 4 << layer;
        scroll_spans(self.ram, self.reg, layer, 0..HEIGHT, |span| {
            if let Some(tile) = self.layout.map(layer, span.code) {
                let attr = span.attr;
                let mask = if high {
                    self.masks[usize::from(attr >> 7 & 3)]
                } else {
                    0xffff
                };
                let start = tile + span.row;
                if let Some(pens) = self.pixels.get(start..start + size) {
                    let base = layer * PAGE + usize::from(attr & 31) * 16;
                    paint(
                        &mut screen[span.dest],
                        pens,
                        span.left,
                        attr,
                        &self.palette[base..],
                        mask,
                    );
                }
            }
        });
    }

    fn sprites(&self, screen: &mut [u32], objects: &[[u16; 4]]) {
        for &[x, y, code, attr] in objects.iter().rev() {
            let Some(start) = self.layout.map(0, code) else {
                continue;
            };
            let base = (start / 256) | (usize::from(y & 0x6000) << 3);
            let x = i32::from(x & 511);
            let x = if x >= 448 { x - 512 } else { x } - 64;
            let y = i32::from((y & 511) ^ 256) - 256 - 16;
            object_tiles(x, y, base, attr, |px, py, tile| {
                self.sprite_tile(screen, px, py, tile, attr)
            });
        }
    }

    fn sprite_tile(&self, screen: &mut [u32], x: i32, y: i32, tile: usize, attr: u16) {
        let address = (tile * 256) & (self.pixels.len().next_power_of_two() - 1);
        let Some(data) = self.pixels.get(address..address + 256) else {
            return;
        };
        let left = x.max(0) as usize;
        let right = (x + 16).min(WIDTH as i32) as usize;
        let palette = &self.palette[usize::from(attr & 31) * 16..];
        for line in y.max(0)..(y + 16).min(HEIGHT as i32) {
            let v = flip((line - y) as usize, 16, attr & 64 != 0) * 16;
            let row = line as usize * WIDTH;
            paint(
                &mut screen[row + left..row + right],
                &data[v..v + 16],
                (-x).max(0) as usize,
                attr,
                palette,
                0xffff,
            );
        }
    }
}

fn paint(out: &mut [u32], pens: &[u8], left: usize, attr: u16, palette: &[u32], mask: u16) {
    for (i, pixel) in out.iter_mut().enumerate() {
        let pen = pens[flip(left + i, pens.len(), attr & 32 != 0)];
        if pen != 15 && mask & (1 << pen) != 0 {
            *pixel = palette[usize::from(pen)];
        }
    }
}
