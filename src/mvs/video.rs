//! MVS register file and raster events at 100% CPU speed. See FBNeo 88e7f4a5,
//! neo_run.cpp (NeoFrame, NeoIRQUpdate, video handlers) and neo_palette.cpp.

pub(super) const LINE: u64 = 768;
pub(super) const FRAME: u64 = 264 * LINE;

pub(super) struct Video {
    vram: Vec<u16>,
    address: u16,
    modulo: u16,
    colors: Vec<u8>,
    palette: usize,
    pub(super) board_text: bool,
    pub(super) dark: bool,
    control: u16,
    interval: u32,
    timer: Option<u64>,
    pending: u8,
    pub(super) level: u8,
    delay: u16,
    animation: u16,
}

impl Video {
    pub(super) fn new() -> Self {
        Self {
            vram: vec![0; 0x10000],
            address: 0,
            modulo: 0,
            colors: vec![0; 0x4000],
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
        self.colors[self.palette + (addr & 0x1fff)] = value;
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

    pub(super) fn poll(&mut self, at: u64) {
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
        }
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
