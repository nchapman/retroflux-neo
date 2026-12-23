//! Standard CPS-2 raster compositor. See docs/reference.md for the
//! pinned Capcom video paths. This device does not schedule the CPU.

mod controller;
pub(in crate::cps) mod graphics;
pub use controller::{Controller, Event, Ports};
#[cfg(test)]
mod tests;
use super::{HEIGHT, PAGE, WIDTH, flip, object_tiles, scroll_spans, word};
pub use graphics::Graphics;

/// Registers active from this visible scanline until the next split.
/// Like the board's video RAM, register words are in little-endian order.
pub struct Raster {
    /// First visible line of this interval (0 through 223).
    pub start: u8,
    /// Captured scroll pointers, coordinates and layer controls.
    pub registers: [u8; 256],
}

/// Palette DMA latch and the four visible pages (objects and scrolls).
pub struct Palette {
    latch: [u8; 0x1800],
    colors: [u32; 2048],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            latch: [0; 0x1800],
            colors: [0; 2048],
        }
    }
}

impl Palette {
    /// Write to the low byte of the palette pointer. If the source is
    /// outside VRAM the previous latch is still applied with the new mask.
    pub fn transfer(&mut self, ram: &[u8; 0x30000], registers: &[u8; 256]) {
        if let Some(src) = super::region(ram, word(registers, 10), 0x400, self.latch.len()) {
            self.latch.copy_from_slice(src);
        }
        super::update_palette(&mut self.colors, &self.latch, registers[0x70]);
    }

    /// Apply an already captured DMA block with a page-enable mask.
    pub fn load_latch(&mut self, source: &[u8; 0x1800], pages: u8) {
        self.latch.copy_from_slice(source);
        super::update_palette(&mut self.colors, &self.latch, pages);
    }

    /// Visible object and scroll colors in raw pen order.
    pub fn colors(&self) -> &[u32; 2048] {
        &self.colors
    }
}

/// Inputs at the end of the active display interval.
pub struct Frame<'a> {
    /// Tile maps and line scroll tables.
    pub ram: &'a [u8; 0x30000],
    /// Inactive bank, starting at object zero.
    pub objects: &'a [u8; 0x2000],
    /// Latched 0x400000 register bytes in bus order.
    pub output: &'a [u8; 16],
    /// One snapshot at line zero, plus any visible raster interrupts.
    pub raster: &'a [Raster],
    /// RGB entries in raw pen order, including transparent slots.
    pub palette: &'a [u32; 2048],
}

/// Latched objects survive for one frame. Raster settings, palette and
/// scroll memory always belong to the frame being displayed.
pub struct Display {
    objects: Vec<[u16; 4]>,
    offset: [u8; 2],
    priority: Vec<u8>,
    screen: Vec<u32>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            objects: Vec::with_capacity(1024),
            offset: [0; 2],
            priority: vec![0; WIDTH * HEIGHT],
            screen: vec![0; WIDTH * HEIGHT],
        }
    }
}

impl Display {
    /// Draw one frame and latch this frame's object list for the next.
    ///
    /// # Errors
    /// Invalid split tables are rejected before changing the object latch.
    pub fn draw(&mut self, gfx: &Graphics, frame: &Frame<'_>) -> Result<&[u32], &'static str> {
        let pens = gfx.pens();
        self.compose(pens, frame)
    }

    pub(in crate::cps) fn compose(
        &mut self,
        pens: &[u8],
        frame: &Frame<'_>,
    ) -> Result<&[u32], &'static str> {
        let raster = frame.raster;
        if raster.first().is_none_or(|r| r.start != 0)
            || raster.iter().any(|r| usize::from(r.start) >= HEIGHT)
            || raster.windows(2).any(|r| r[0].start >= r[1].start)
        {
            return Err("invalid CPS-2 raster intervals");
        }
        let mask = pens.len().next_power_of_two() - 1;
        self.screen.fill(0);
        self.priority.fill(0);
        let mut target = Target {
            screen: &mut self.screen,
            priority: &mut self.priority,
            pens,
            mask,
            palette: frame.palette,
        };
        // Object order resolves overlap independently of scroll priority.
        // Keep the winning object's level; a covering scroll pen wins ties.
        for &obj in &self.objects {
            target.object(obj, self.offset, frame.output[9]);
        }
        let priority = u16::from_be_bytes([frame.output[4], frame.output[5]]);
        for (i, r) in raster.iter().enumerate() {
            let end = raster
                .get(i + 1)
                .map_or(HEIGHT, |next| usize::from(next.start));
            let control = word(&r.registers, 0x66);
            for (layer, level) in layers(control, priority).into_iter().rev().flatten() {
                if control & (1 << layer) != 0 {
                    let lines = usize::from(r.start)..end;
                    target.scroll(frame.ram, &r.registers, layer, level, lines);
                }
            }
        }
        self.offset = [frame.output[9], frame.output[11]];
        self.objects.clear();
        for entry in frame.objects.as_chunks::<8>().0 {
            let object = [0, 2, 4, 6].map(|i| word(entry, i));
            if object[1] & 0x8000 != 0 || object[3] >= 0xff00 {
                break;
            }
            if object[0] | object[3] != 0 {
                self.objects.push(object);
            }
        }
        Ok(&self.screen)
    }
}

// Top to bottom: retain only the highest occurrence. Even a disabled
// plane can constrain the priority of the planes below it.
fn layers(control: u16, priority: u16) -> [Option<(usize, u8)>; 4] {
    let mut seen = 1u8;
    let mut ceiling = 7;
    std::array::from_fn(|slot| {
        let layer = usize::from((control >> (12 - 2 * slot)) & 3);
        let bit = 1 << layer;
        if seen & bit != 0 {
            return None;
        }
        seen |= bit;
        ceiling = ceiling.min(((priority >> (4 * layer)) & 7) as u8);
        Some((layer, ceiling))
    })
}

struct Target<'a> {
    screen: &'a mut [u32],
    priority: &'a mut [u8],
    pens: &'a [u8],
    mask: usize,
    palette: &'a [u32],
}

impl Target<'_> {
    fn scroll(
        &mut self,
        ram: &[u8],
        reg: &[u8],
        layer: usize,
        level: u8,
        lines: std::ops::Range<usize>,
    ) {
        let size = 4 << layer;
        scroll_spans(ram, reg, layer, lines, |span| {
            let tile = 0x1000000 + usize::from(span.code) * size * size.max(16);
            let start = (tile & self.mask) + span.row;
            let Some(pens) = self.pens.get(start..start + size) else {
                return;
            };
            let base = layer * PAGE + usize::from(span.attr & 31) * 16;
            for (i, index) in span.dest.enumerate() {
                let pen = pens[flip(span.left + i, size, span.attr & 32 != 0)];
                if pen != 15 && self.priority[index] <= level {
                    self.screen[index] = self.palette[base + usize::from(pen)];
                }
            }
        });
    }

    fn object(&mut self, [x, y, code, attr]: [u16; 4], offset: [u8; 2], current_x: u8) {
        let level = (x >> 13) as u8;
        let signed = |v: u16| i32::from((v & 1023) ^ 512) - 512;
        let adjust = if attr & 128 != 0 {
            u16::from(current_x)
        } else {
            0
        };
        let x = signed(x.wrapping_add(adjust)) - i32::from(offset[0]);
        let base = usize::from(code) | (usize::from(y & 0x6000) << 3);
        let y = signed(y) - i32::from(offset[1]);
        let palette = usize::from(attr & 31) * 16;
        object_tiles(x, y, base, attr, |left, top, tile| {
            let start = (tile * 256) & self.mask;
            let Some(pens) = self.pens.get(start..start + 256) else {
                return;
            };
            for py in top.max(0)..(top + 16).min(HEIGHT as i32) {
                let row = 16 * flip((py - top) as usize, 16, attr & 64 != 0);
                for px in left.max(0)..(left + 16).min(WIDTH as i32) {
                    let pen = pens[row + flip((px - left) as usize, 16, attr & 32 != 0)];
                    if pen != 15 {
                        let i = py as usize * WIDTH + px as usize;
                        self.priority[i] = level;
                        self.screen[i] = self.palette[palette + usize::from(pen)];
                    }
                }
            }
        });
    }
}
