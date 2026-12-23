//! Character RAM in SH-2 address order. Commands live in this same RAM,
//! so fetch each descriptor only after the previous transfer completes.

const BANK: usize = 1 << 20;
const SIZE: usize = 8 * BANK;

pub(super) struct Characters {
    ram: Box<[u8]>,
    bank: usize,
    source: u16,
    table: usize,
}

impl Characters {
    pub fn new() -> Self {
        Self {
            ram: vec![0; SIZE].into_boxed_slice(),
            bank: 0,
            source: 0,
            table: 0,
        }
    }

    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.bank = 0;
        self.source = 0;
        self.table = 0;
    }

    pub fn bytes(&self) -> &[u8] {
        &self.ram
    }

    pub fn select(&mut self, value: u16) {
        self.bank = usize::from(value & 7) * BANK;
    }

    pub fn read(&self, offset: usize) -> u16 {
        let index = self.bank + offset;
        u16::from_be_bytes([self.ram[index], self.ram[index + 1]])
    }

    pub fn write(&mut self, offset: usize, value: u16) {
        let index = self.bank + offset;
        self.ram[index..index + 2].copy_from_slice(&value.to_be_bytes());
    }

    pub fn start(&mut self, value: u16) {
        self.source = value;
    }

    pub fn execute(&mut self, command: u16, data: &[u8]) -> Result<bool, &'static str> {
        if command & 0x40 == 0 {
            return Ok(false);
        }
        let start = (usize::from(command & 63) << 16) | usize::from(self.source);
        let mut interrupt = false;
        for index in (0..0x1000).step_by(3) {
            let offset = (start + index) * 4;
            let bytes = self
                .ram
                .get(offset..offset + 12)
                .ok_or("character DMA list outside RAM")?;
            let (words, _) = bytes.as_chunks::<4>();
            let op = u32::from_be_bytes(words[0]);
            if op == 0x0100_0000 {
                break;
            }
            let dest = (u32::from_be_bytes(words[1]) << 3) as usize;
            let src = (u32::from_be_bytes(words[2]) << 1).wrapping_sub(0x40_0000) as usize;
            let count = (((op & 0x1f_ffff) + 1) * 8) as usize;
            match (op >> 21) & 7 {
                0 => self.copy(data, src, dest, count)?,
                2 => self.unpack(data, src, dest, count, Encoding::SixBit)?,
                3 => self.unpack(data, src, dest, count, Encoding::EightBit)?,
                4 => self.table = src,
                _ => return Err("unknown character DMA command"),
            }
            interrupt = true;
        }
        Ok(interrupt)
    }

    fn copy(
        &mut self,
        data: &[u8],
        source: usize,
        destination: usize,
        count: usize,
    ) -> Result<(), &'static str> {
        let out = self
            .ram
            .get_mut(destination..)
            .and_then(|tail| tail.get_mut(..count))
            .ok_or("character DMA destination outside RAM")?;
        // Raw transfers (including Red Earth) reverse both sets of byte
        // lanes. They cancel only if the word source is also long-aligned.
        let start = source & !3;
        let input = data
            .get(start..)
            .ok_or("character DMA source outside user data")?;
        if source == start {
            out.copy_from_slice(input.get(..count).ok_or("short character DMA source")?);
        } else {
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = *input
                    .get((2 + (i ^ 3)) ^ 3)
                    .ok_or("short character DMA source")?;
            }
        }
        Ok(())
    }

    fn unpack(
        &mut self,
        data: &[u8],
        source: usize,
        dest: usize,
        count: usize,
        mode: Encoding,
    ) -> Result<(), &'static str> {
        let mut input = data.get(source..).unwrap_or_default().iter().copied();
        let mut next = || input.next().ok_or("short character DMA stream");
        if dest >= SIZE {
            return Err("character DMA destination outside RAM");
        }
        let mut pixels = Pixels {
            memory: &mut self.ram,
            start: dest,
            written: 0,
            previous: None,
            duplicate: false,
        };
        loop {
            let control = match mode {
                Encoding::SixBit => 0,
                Encoding::EightBit => next()?,
            };
            for bit in (0..8).rev() {
                let code = next()?;
                let indirect = match mode {
                    Encoding::SixBit => code & 0x80 != 0,
                    Encoding::EightBit => control & (1 << bit) != 0,
                };
                let bytes = if indirect {
                    let index = usize::from(code & 127) * 2;
                    data.get(self.table..)
                        .and_then(|d| d.get(index..index + 2))
                        .ok_or("short character DMA table")?
                } else {
                    std::slice::from_ref(&code)
                };
                for &byte in bytes {
                    match mode {
                        Encoding::SixBit => {
                            pixels.six(byte);
                            // A run can overshoot the byte budget, but a
                            // second dictionary byte cannot start after it.
                            if pixels.written >= count || pixels.start + pixels.written >= SIZE {
                                return Ok(());
                            }
                        }
                        Encoding::EightBit => pixels.eight(byte),
                    }
                }
                if pixels.written >= count {
                    return Ok(());
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Encoding {
    SixBit,
    EightBit,
}

struct Pixels<'a> {
    memory: &'a mut [u8],
    start: usize,
    written: usize,
    previous: Option<u8>,
    duplicate: bool,
}

impl Pixels<'_> {
    fn six(&mut self, byte: u8) {
        let index = self.start + self.written;
        if byte & 0x40 != 0 {
            let repeat = usize::from(byte & 63) + 1;
            let end = (index + repeat).min(SIZE);
            self.memory[index..end].fill(self.previous.unwrap_or(0) & 63);
            self.written += end - index;
        } else {
            self.memory[index] = byte;
            self.previous = Some(byte);
            self.written += 1;
        }
    }

    fn eight(&mut self, byte: u8) {
        let (pixel, repeat) = if self.duplicate {
            self.duplicate = false;
            (self.previous.unwrap(), byte.wrapping_add(1))
        } else {
            self.duplicate = self.previous == Some(byte);
            self.previous = Some(byte);
            (byte, 1)
        };
        for _ in 0..repeat {
            self.memory[(self.start + self.written) & (SIZE - 1)] = pixel;
            self.written += 1;
        }
    }
}
