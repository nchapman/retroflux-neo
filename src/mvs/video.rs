//! MVS register file and raster events at 100% CPU speed. See FBNeo 88e7f4a5,
//! neo_run.cpp (NeoFrame, NeoIRQUpdate, video handlers) and neo_palette.cpp.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

mod fixed;
mod sprites;

pub(super) struct Graphics {
    pub(super) width: usize,
    text: [fixed::Fixed; 2],
    sprites: sprites::Sprites,
}

impl Graphics {
    pub(super) fn new(width: usize, game: Vec<u8>, board: Vec<u8>, chips: Vec<Vec<u8>>) -> Self {
        Self {
            width,
            text: [fixed::Fixed::new(game), fixed::Fixed::new(board)],
            sprites: sprites::Sprites::new(chips),
        }
    }
}

pub(super) const LINE: u64 = 768;
pub(super) const FRAME: u64 = 264 * LINE;

pub(super) struct Video {
    vram: Vec<u16>,
    address: u16,
    modulo: u16,
    colors: Vec<u8>,
    converted: Vec<u32>,
    refresh: bool,
    pub(super) pixels: Vec<u32>,
    first: usize,
    palette: usize,
    pub(super) board_text: bool,
    dark: bool,
    control: u16,
    interval: u32,
    timer: Option<u64>,
    pending: u8,
    pub(super) level: u8,
    delay: u16,
    animation: u16,
}

impl Video {
    registers!(
        address, modulo, board_text, dark, control, interval, pending, level, delay, animation
    );

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        w.write(&(self.palette != 0))?;
        w.write(&self.timer.unwrap_or(u64::MAX))?;
        w.bytes(&self.colors)?;
        for word in &self.vram {
            w.write(word)?;
        }
        Ok(())
    }

    pub(super) fn load(r: &mut Reader<'_>, width: usize, start: u64) -> Result<Self, CoreError> {
        let mut video = Self::new(width);
        video.load_registers(r)?;
        video.select(usize::from(r.read::<bool>()?));
        let due = r.read::<u64>()?;
        if video.delay > 255
            || video.interval > 0x7fffffff
            || !matches!((video.pending, video.level), (0, 0) | (4 | 6, 1))
            || (due != u64::MAX && !(start..=start + 0x7fffffff + LINE).contains(&due))
        {
            return Err("invalid MVS video boundary".into());
        }
        video.timer = (due != u64::MAX).then_some(due);
        r.bytes_into(&mut video.colors)?;
        for word in &mut video.vram {
            *word = r.read()?;
        }
        // begin() reconstructs the palette before any visible scanline.
        video.refresh = true;
        Ok(video)
    }
}

impl Video {
    pub(super) fn new(width: usize) -> Self {
        Self {
            vram: vec![0; 0x10000],
            address: 0,
            modulo: 0,
            colors: vec![0; 0x4000],
            converted: vec![0; 8192],
            refresh: false,
            pixels: vec![0; width * 224],
            first: 16,
            palette: 0,
            board_text: false,
            dark: false,
            control: 4 << 8,
            interval: 0,
            timer: None,
            pending: 0,
            level: 0,
            delay: 0,
            animation: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.remap();
        self.address = 0;
        self.modulo = 0;
        self.palette = 0;
        self.board_text = false;
        self.control = 4 << 8;
        self.interval = 0;
        self.timer = None;
        self.pending = 0;
        self.level = 0;
        self.delay = 0;
        self.animation = 0;
    }

    pub(super) fn select(&mut self, bank: usize) {
        self.palette = bank * 0x2000;
    }

    pub(super) fn color(&self, addr: usize) -> u8 {
        // Only the first 8 KiB page is remapped on bank changes.
        let base = if addr < 0x402000 { self.palette } else { 0 };
        self.colors[base + (addr & 0x1fff)]
    }

    pub(super) fn paint(&mut self, addr: usize, value: u8) {
        // Unlike reads, NeoPalWriteByte/Word use the selected bank throughout
        // the entire 4 MiB write aperture, including the high mirrors.
        let index = self.palette + (addr & 0x1fff);
        if self.colors[index] != value {
            self.colors[index] = value;
            let word = index & !1;
            self.converted[index / 2] = fixed::color(
                u16::from_be_bytes([self.colors[word], self.colors[word + 1]]),
                self.dark,
            );
        }
    }

    pub(super) fn shadow(&mut self, dark: bool) {
        self.dark = dark;
        self.refresh = true;
    }

    pub(super) fn remap(&mut self) {
        self.vram[0x7500..0x7600].fill(0);
    }

    // The board clears before the visible portion, but sprite fetches use
    // live video memory and the palette active at each raster boundary.
    pub(super) fn begin(&mut self) {
        if std::mem::take(&mut self.refresh) {
            for (color, &bytes) in self
                .converted
                .iter_mut()
                .zip(self.colors.as_chunks::<2>().0)
            {
                *color = fixed::color(u16::from_be_bytes(bytes), self.dark);
            }
        }
        self.pixels.fill(self.converted[self.palette / 2 + 0xfff]);
        self.first = 16;
    }

    fn draw_to(&mut self, gfx: &Graphics, end: usize) {
        if end <= self.first {
            return;
        }
        let bank = self.palette / 2;
        gfx.sprites.draw(
            &mut self.pixels,
            gfx.width,
            self.first..end,
            &self.vram,
            self.animation,
            &self.converted[bank..bank + 4096],
        );
        self.first = end;
    }

    pub(super) fn raster(&mut self, gfx: &Graphics, at: u64) {
        let line = ((at / LINE + 248) % 264) as usize;
        self.draw_to(gfx, line.saturating_sub(5).min(240));
    }

    pub(super) fn finish(&mut self, gfx: &Graphics) {
        self.draw_to(gfx, 240);
        let bank = self.palette / 2;
        gfx.text[usize::from(self.board_text)].draw(
            &mut self.pixels,
            gfx.width,
            &self.vram,
            &self.converted[bank..bank + 4096],
        );
    }

    pub(super) fn read(&self, at: u64, addr: u32) -> u16 {
        match addr & 6 {
            4 => self.modulo,
            6 => {
                let line = (at / LINE + 248) % 264;
                ((line + 248) as u16) << 7 | (self.animation & 7)
            }
            _ => self.vram[self.address as usize],
        }
    }

    pub(super) fn write(&mut self, at: u64, addr: u32, value: u16) {
        match addr & 14 {
            0 => self.address = value,
            2 => {
                self.vram[self.address as usize] = value;
                // Auto-increment wraps inside the selected bank, even backwards.
                self.address =
                    (self.address & 0x8000) | (self.address.wrapping_add(self.modulo) & 0x7fff);
            }
            4 => self.modulo = value,
            6 => self.control = value,
            8 => self.interval = self.interval & 0xffff | u32::from(value & 0x7fff) << 16,
            10 => {
                self.interval = self.interval & 0xffff0000 | u32::from(value);
                if self.control & 0x20 != 0 {
                    self.schedule(at, 8);
                }
            }
            12 => {
                self.pending &= !(value as u8);
                self.level = if self.pending & 4 != 0 {
                    1
                } else {
                    self.pending
                };
            }
            _ => {}
        }
    }

    fn schedule(&mut self, at: u64, offset: u64) {
        let cycles = (u64::from(self.interval) + offset) * 2;
        self.timer = (cycles < 0x7fff_ffff).then_some(at + cycles);
    }

    pub(super) fn poll(&mut self, at: u64) -> bool {
        if self.control & 0x10 != 0
            && let Some(due) = self.timer
            && due <= at
        {
            self.pending |= 2;
            self.level = 2;
            self.timer = None;
            if self.control & 0x80 != 0 {
                self.schedule(due, 1);
            }
            return true;
        }
        false
    }

    pub(super) fn line_zero(&mut self) {
        if self.control & 8 == 0 {
            self.delay += 1;
            if self.delay > self.control >> 8 {
                self.delay = 0;
                self.animation = self.animation.wrapping_add(1);
            }
        }
    }

    pub(super) fn vblank(&mut self, at: u64) {
        self.pending |= 4;
        self.level = 1;
        if self.control & 0x40 != 0 {
            self.schedule(at, 0);
        } else if self.timer.is_some_and(|due| due < at) {
            self.timer = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_keeps_finished_sprite_lines_but_draws_text_only_at_the_end() {
        let blank = vec![0; 0x20000];
        let mut board = blank.clone();
        board[16] = 2; // top left of tile zero
        let gfx = Graphics::new(320, blank, board, vec![vec![255; 64]; 2]);
        let mut video = Video::new(320);
        video.vram[0x8200] = (496 << 7) | 1;
        video.vram[0x8000] = 0x0fff;
        video.paint(30, 0x80);
        video.begin();
        // Physical line 29, latched through line 23 (8 visible rows).
        video.raster(&gfx, 45 * LINE);
        video.select(1);
        video.paint(30, 0xff);
        video.paint(31, 0xff);
        video.board_text = true;
        video.finish(&gfx);
        assert_eq!(video.pixels[0], 0);
        assert_eq!(video.pixels[1], 0x040404);
        assert_eq!(video.pixels[7 * 320], 0x040404);
        assert_eq!(video.pixels[8 * 320 + 1], 0xffffff);
        assert_eq!(video.pixels[16 * 320 + 1], 0);
    }
}
