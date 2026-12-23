//! Object and tilemap commands share a list and draw in list order.

use super::{Display, Frame, HEADERS, PITCH, length};

fn x(word: u32) -> i32 {
    ((word >> 16) & 1023) as i32
}

fn y(word: u32) -> i32 {
    (word & 1023) as i32
}

fn signed(value: i32) -> i32 {
    ((value + 512) & 1023) - 512
}

struct Group {
    x: i32,
    y: i32,
    scroll_y: i32,
    attributes: u32,
}

impl Group {
    fn new(header: &[u32], scroll: u32) -> Self {
        Self {
            x: x(header[1]) + x(scroll) + 1,
            // Vertical coordinates count backwards from 1023, with
            // a 17-line offset for objects and 18 for tilemap strips.
            y: 1023 - 17 - y(header[1]) - y(scroll),
            scroll_y: y(scroll),
            attributes: header[2],
        }
    }
}

struct Axis {
    count: i32,
    flip: bool,
    step: i32,
    size: i32,
}

impl Axis {
    fn new(count_code: u32, extent: i32, flip: bool) -> Self {
        // A non-integral scale gets an extra destination pixel to
        // cover seams. Origins still advance by the unrounded step.
        let count = 1 << (count_code - 1);
        let step = (extent << 16) / count;
        let size = ((step + 0x8000) >> 16) + i32::from(step % (16 << 16) != 0);
        Self {
            count,
            flip,
            step,
            size,
        }
    }

    fn offset(&self, i: i32) -> i32 {
        (i * self.step) >> 16
    }

    fn position(&self, origin: i32, i: i32) -> i32 {
        let delta = self.offset(i);
        signed(if self.flip {
            origin - delta
        } else {
            origin + delta
        })
    }

    fn texel(&self, pixel: i32) -> usize {
        let index = if self.flip {
            self.size - 1 - pixel
        } else {
            pixel
        };
        ((index * ((16 << 16) / self.size)) >> 16) as usize
    }
}

struct Sprite {
    left: i32,
    top: i32,
    columns: Axis,
    rows: Axis,
    code: usize,
    palette: u32,
    depth: u32,
    blend: bool,
}

impl Sprite {
    fn new(group: &Group, item: &[u32]) -> Self {
        let global = group.attributes;
        let local = item[0];
        let flags = local ^ (global >> 16);
        let width = ((item[2] >> 16) & 127) as i32 + 1;
        let height = ((item[2] >> 24) & 127) as i32 + 1;
        let columns = Axis::new(item[2] & 3, width, flags & 0x1000 != 0);
        let rows = Axis::new((item[2] >> 2) & 3, height, flags & 0x800 != 0);
        let left = group.x
            + x(item[1])
            + if columns.flip {
                columns.offset(columns.count - 1) - width / 2
            } else {
                width / 2 - width
            };
        let mut top = group.y - y(item[1]) - height / 2;
        if rows.flip {
            top += rows.offset(rows.count - 1);
        }
        let palette = if global & (1 << 29) != 0 {
            global >> 16
        } else {
            local
        } & 511;
        let format = if global & (1 << 30) != 0 {
            global >> 16
        } else {
            local
        };
        Self {
            left,
            top,
            columns,
            rows,
            code: (local >> 17) as usize,
            palette,
            depth: if format & 512 != 0 { 6 } else { 8 },
            blend: (local | (global >> 16)) & 0x400 != 0,
        }
    }

    fn color(&self, previous: u32, pen: u32) -> u32 {
        if !self.blend {
            (self.palette << self.depth) | pen
        } else if self.depth == 6 {
            previous | ((pen & 15) << 13)
        } else {
            previous | ((pen & 1) << 15) | ((self.palette & 1) << 16)
        }
    }
}

impl Display {
    pub(super) fn objects(&mut self, frame: &Frame<'_>) -> Result<(), &'static str> {
        for header in frame.list[..HEADERS].as_chunks::<4>().0 {
            let command = header[0];
            if command >> 31 != 0 {
                break;
            }
            let start = (command as usize & 0x7ff0) * 4;
            let items = frame
                .list
                .get(start..start + length(command))
                .ok_or("sprite list outside RAM")?;
            let group = Group::new(header, frame.scroll[(command >> 28) as usize]);
            for item in items.as_chunks::<4>().0 {
                if item[2] & 12 == 0 {
                    continue;
                }
                if item[2] & 3 == 0 {
                    self.map(frame, &group, item)?;
                } else {
                    self.sprite(frame, &Sprite::new(&group, item))?;
                }
            }
        }
        Ok(())
    }

    fn sprite(&mut self, frame: &Frame<'_>, sprite: &Sprite) -> Result<(), &'static str> {
        let mut code = sprite.code;
        for col in 0..sprite.columns.count {
            let left = sprite.columns.position(sprite.left, col);
            for row in 0..sprite.rows.count {
                let top = sprite.rows.position(sprite.top, row);
                let tile = frame
                    .characters
                    .get(code * 256..(code + 1) * 256)
                    .ok_or("sprite tile outside character RAM")?;
                code += 1;
                let right = (left + sprite.columns.size).min(self.width as i32);
                let bottom = (top + sprite.rows.size).min(self.height as i32);
                if right <= left.max(0) {
                    continue;
                }
                for py in top.max(0)..bottom {
                    let source = &tile[sprite.rows.texel(py - top) * 16..];
                    let line = &mut self.indices[py as usize * PITCH..];
                    for px in left.max(0)..right {
                        let pen = source[sprite.columns.texel(px - left)];
                        if pen != 0 {
                            let dest = &mut line[px as usize];
                            *dest = sprite.color(*dest, u32::from(pen));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn map(&mut self, frame: &Frame<'_>, group: &Group, item: &[u32]) -> Result<(), &'static str> {
        let layer = (item[2] as usize >> 4) & 3;
        let regs = &frame.registers[8 + layer * 4..];
        if regs[1] & 0x8000 == 0 {
            return Ok(());
        }
        let base = ((regs[2] as usize >> 16) & 127) * 1024;
        let rows = ((regs[2] as usize >> 24) & 127) * 1024;
        let first = 1023 - 18 - y(item[1]) - group.scroll_y;
        let height = ((item[2] >> 24) & 127) as i32 + 1;
        for dy in 0..=height {
            let py = ((first + dy) & 1023) as usize;
            if py > self.height {
                continue;
            }
            let line = (py + y(regs[0]) as usize + 4) & 1023;
            let mut scroll = (regs[0] >> 16) as usize;
            if regs[1] & 0x4000 != 0 {
                scroll += x(frame.ram[rows + ((line + 16) & 1023)]) as usize;
            }
            let row = base + (((line / 16 + 1) & 63) * 64);
            let dest = &mut self.indices[py * PITCH..][..PITCH];
            for col in 0..(self.width.saturating_sub(1) / 16 + 2) {
                let index = row + ((col + scroll / 16) & 63);
                let entry = *frame.ram.get(index).ok_or("tile map outside sprite RAM")?;
                let tile = (entry >> 17) as usize;
                let palette = (entry & 511) << if entry & 512 != 0 { 6 } else { 8 };
                let sy = (line & 15) ^ if entry & 0x800 != 0 { 15 } else { 0 };
                let flip = if entry & 0x1000 != 0 { 15 } else { 0 };
                let source = &frame.characters[tile * 256 + sy * 16..];
                for tx in 0..16 {
                    let pen = source[tx ^ flip];
                    if pen != 0
                        && let Some(px) = (col * 16 + tx).checked_sub(scroll & 15)
                    {
                        dest[px] = palette | u32::from(pen);
                    }
                }
            }
        }
        Ok(())
    }
}
