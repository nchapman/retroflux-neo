//! PROM and tile paths of d_pacman.cpp; see pac.rs for credits and terms.
use super::{COLOR, FLIP, POS, TILE};

const WIDTH: usize = 288;
const HEIGHT: usize = 224;

pub(super) struct Video {
    chars: Vec<u8>,
    sprites: Vec<u8>,
    palette: [u32; 128],
    opaque: [bool; 128],
    pub screen: Vec<u32>,
}

fn rgb(bits: u8) -> u32 {
    let bit = |n: u32| u32::from((bits >> n) & 1);
    let channel = |n| bit(n) * 33 + bit(n + 1) * 71 + bit(n + 2) * 151;
    (channel(0) << 16) | (channel(3) << 8) | (bit(6) * 81 + bit(7) * 174)
}

fn decode(bytes: &[u8], side: usize) -> Vec<u8> {
    // Each byte supplies four pixels, high nibble first plane. The last
    // group of four columns is stored before the others in both layouts.
    let mut pixels = Vec::with_capacity(bytes.len() * 4);
    for tile in bytes.chunks_exact(side * side / 4) {
        for y in 0..side {
            for x in 0..side {
                let column = ((x + 4) % side) / 4;
                let byte = tile[(y / 8) * 32 + column * 8 + y % 8] >> (3 - x % 4);
                pixels.push(((byte >> 3) & 2) | (byte & 1));
            }
        }
    }
    pixels
}

impl Video {
    pub fn new(gfx: &[u8], color: &[u8], lookup: &[u8]) -> Self {
        Self {
            chars: decode(&gfx[..4096], 8),
            sprites: decode(&gfx[4096..], 16),
            palette: std::array::from_fn(|i| rgb(color[usize::from(lookup[i] & 15)])),
            opaque: std::array::from_fn(|i| lookup[i] & 15 != 0),
            screen: vec![0; WIDTH * HEIGHT],
        }
    }

    pub fn render(&mut self, ram: &[u8]) {
        // The standard driver only applies the cocktail latch to sprites.
        for row in 0..28 {
            for col in 0..36 {
                let offset = match col {
                    2..=33 => (row + 2) * 32 + col - 2,
                    _ => ((col + 30) % 32) * 32 + row + 2,
                };
                let tile = usize::from(ram[TILE + offset]) * 64;
                let color = usize::from(ram[COLOR + offset] & 31) * 4;
                for y in 0..8 {
                    let dest = (row * 8 + y) * WIDTH + col * 8;
                    for x in 0..8 {
                        self.screen[dest + x] =
                            self.palette[color + usize::from(self.chars[tile + y * 8 + x])];
                    }
                }
            }
        }
        for slot in (0..16).step_by(2).rev() {
            self.sprite(ram, slot);
        }
    }

    fn sprite(&mut self, ram: &[u8], slot: usize) {
        let attr = ram[0x7f0 + slot];
        let tile = usize::from(attr >> 2) * 256;
        let color = usize::from(ram[0x7f1 + slot] & 31) * 4;
        let x = i32::from(ram[POS + slot + 1]);
        let y = i32::from(ram[POS + slot]);
        let (left, top, flags) = if ram[FLIP] != 0 {
            (x, 239 - y, attr ^ 3)
        } else {
            (272 - x, y - 31, attr)
        };
        let flip = usize::from(flags & 1) * 15 + usize::from((flags >> 1) & 1) * 240;
        for dy in 0..16 {
            let sy = (top + dy) as usize;
            if sy >= HEIGHT {
                continue;
            }
            for dx in 0..16 {
                let sx = (left + dx) as usize;
                if sx >= WIDTH {
                    continue;
                }
                let index = tile + (((dy * 16 + dx) as usize) ^ flip);
                let pen = color + usize::from(self.sprites[index]);
                if self.opaque[pen] {
                    self.screen[sy * WIDTH + sx] = self.palette[pen];
                }
            }
        }
    }
}
