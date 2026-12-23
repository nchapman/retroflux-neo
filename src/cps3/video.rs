//! Standard-width CPS-3 video RAM, list DMA and RGB565 scanout.
//! FBNeo 88e7f4a5, cps3run.cpp (see docs/reference.md).

mod objects;
mod score;
#[cfg(test)]
mod tests;

const WIDTH: usize = 384;
const HEIGHT: usize = 224;
const PITCH: usize = 1024;
const SPRITE_WORDS: usize = 0x20000;
const HEADERS: usize = 0x800;
const SCORE_WORDS: usize = 0x4000;

/// One display interval. Words are numeric SH-2 longwords, not host bytes.
/// Object commands and scroll offsets latch together. Maps, layer controls,
/// full-screen scaling and the score plane remain live.
pub struct Frame<'a> {
    /// Full 512 KiB sprite RAM, including map and row tables.
    pub ram: &'a [u32],
    /// Buffered list in the same address space as sprite RAM.
    pub list: &'a [u32],
    /// Live display registers.
    pub registers: &'a [u32; 64],
    /// Global scroll pairs sampled on the list strobe.
    pub scroll: &'a [u32; 8],
    /// All eight character banks in SH-2 byte order.
    pub characters: &'a [u8],
    /// Resolved RGB565 palette.
    pub colors: &'a [u16],
    /// Score plane: descriptors, row offsets and glyphs.
    pub score: &'a [u32],
    /// Score map bank control.
    pub score_bank: u32,
    /// Score palette page.
    pub score_page: u16,
}

pub(super) struct Video {
    ram: Box<[u32]>,
    list: Box<[u32]>,
    registers: [u32; 64],
    scroll: [u32; 8],
    strobe: u16,
    score: Box<[u32]>,
    score_bank: u32,
    score_page: u16,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            ram: vec![0; SPRITE_WORDS].into_boxed_slice(),
            list: vec![0; SPRITE_WORDS].into_boxed_slice(),
            registers: [0; 64],
            scroll: [0; 8],
            strobe: 0,
            score: vec![0; SCORE_WORDS].into_boxed_slice(),
            score_bank: 0,
            score_page: 0,
        }
    }
}

fn half(word: u32, address: u32) -> u16 {
    (word >> (16 - (address & 2) * 8)) as u16
}

fn put(word: &mut u32, address: u32, value: u16) {
    let shift = 16 - (address & 2) * 8;
    *word = (*word & !(0xffff << shift)) | (u32::from(value) << shift);
}

impl Video {
    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.list.fill(0);
        self.registers.fill(0);
        self.scroll.fill(0);
        self.score.fill(0);
        self.strobe = 0;
        self.score_bank = 0;
        self.score_page = 0;
    }

    pub fn frame<'a>(&'a self, characters: &'a [u8], colors: &'a [u16]) -> Frame<'a> {
        Frame {
            ram: &self.ram,
            list: &self.list,
            registers: &self.registers,
            scroll: &self.scroll,
            characters,
            colors,
            score: &self.score,
            score_bank: self.score_bank,
            score_page: self.score_page,
        }
    }

    pub fn read(&self, address: u32) -> u16 {
        let word = match address {
            0x0400_0000..=0x0407_ffff => self.ram[(address as usize & 0x7ffff) / 4],
            0x0504_0000..=0x0504_ffff => self.score[(address as usize & 0xffff) / 4],
            _ => return 0,
        };
        half(word, address)
    }

    pub fn write_byte(&mut self, address: u32, value: u8) {
        match address {
            0x0505_0020..=0x0505_0023 => {
                let mut bytes = self.score_bank.to_be_bytes();
                bytes[(address & 3) as usize] = value;
                self.score_bank = u32::from_be_bytes(bytes);
            }
            0x0505_0024..=0x0505_0025 => {
                let mut bytes = self.score_page.to_be_bytes();
                bytes[(address & 1) as usize] = value;
                self.score_page = u16::from_be_bytes(bytes);
            }
            _ => (),
        }
    }

    pub fn write_ram(&mut self, address: u32, value: u16) {
        match address {
            0x0400_0000..=0x0407_ffff => put(
                &mut self.ram[(address as usize & 0x7ffff) / 4],
                address,
                value,
            ),
            0x0504_0000..=0x0504_ffff => put(
                &mut self.score[(address as usize & 0xffff) / 4],
                address,
                value,
            ),
            _ => (),
        }
    }

    pub fn write(&mut self, address: u32, value: u16) -> Result<(), &'static str> {
        match address {
            0x040c_0080 | 0x040c_0084 | 0x040c_0088 => (),
            0x040c_0082 => {
                let previous = std::mem::replace(&mut self.strobe, value);
                if previous & 9 == 9 && value & 9 == 8 {
                    self.latch()?;
                }
            }
            0x040c_0000..=0x040c_00ff => put(
                &mut self.registers[(address as usize & 255) / 4],
                address,
                value,
            ),
            0x0505_0020 | 0x0505_0022 => put(&mut self.score_bank, address, value),
            0x0505_0024 => self.score_page = value,
            _ => (),
        }
        Ok(())
    }

    fn latch(&mut self) -> Result<(), &'static str> {
        for i in (0..HEADERS).step_by(4) {
            self.list[i..i + 4].copy_from_slice(&self.ram[i..i + 4]);
            let command = self.ram[i];
            if command >> 31 != 0 {
                break;
            }
            // DMA uses the full address; the drawing circuit ignores
            // the low four bits when selecting a sublist.
            let start = (command as usize & 0x7fff) * 4;
            let range = start..start + length(command);
            let source = self
                .ram
                .get(range.clone())
                .ok_or("sprite DMA outside RAM")?;
            self.list[range].copy_from_slice(source);
        }
        self.scroll.copy_from_slice(&self.registers[..8]);
        Ok(())
    }
}

fn length(command: u32) -> usize {
    ((command as usize >> 16) & 511) * 4
}

/// Indexed working surface and the resolved 384×224 output. Keep this
/// across draws: at zero zoom the driver samples the previous origin.
pub struct Display {
    indices: Box<[u32]>,
    pixels: Box<[u16]>,
    width: usize,
    height: usize,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            indices: vec![0; PITCH * (HEIGHT * 2 + 1)].into_boxed_slice(),
            pixels: vec![0; WIDTH * HEIGHT].into_boxed_slice(),
            width: 0,
            height: 0,
        }
    }
}

impl Display {
    /// Render from one complete set of video regions.
    ///
    /// # Errors
    /// Rejects incomplete memory, out-of-range descriptors and wide video.
    pub fn draw(&mut self, frame: &Frame<'_>) -> Result<&[u16], &'static str> {
        if frame.ram.len() != SPRITE_WORDS
            || frame.list.len() != SPRITE_WORDS
            || frame.score.len() != SCORE_WORDS
            || frame.characters.len() != 0x800000
            || frame.colors.len() != 0x20000
        {
            return Err("invalid CPS-3 video region length");
        }
        if frame.registers[25] >> 16 == 0x265 {
            return Err("wide CPS-3 mode not supported");
        }
        let zoom = (frame.registers[27] as usize & 255).min(128);
        self.width = WIDTH * zoom / 64;
        self.height = HEIGHT * zoom / 64;
        for row in &mut self.indices.as_chunks_mut::<PITCH>().0[..self.height] {
            row[..self.width].fill(0);
        }
        self.objects(frame)?;
        for (y, row) in self
            .pixels
            .as_chunks_mut::<WIDTH>()
            .0
            .iter_mut()
            .enumerate()
        {
            let source = &self.indices[y * zoom / 64 * PITCH..];
            for (x, dest) in row.iter_mut().enumerate() {
                *dest = frame.colors[source[x * zoom / 64] as usize];
            }
        }
        score::overlay(frame, &mut self.pixels)?;
        Ok(&self.pixels)
    }
}
