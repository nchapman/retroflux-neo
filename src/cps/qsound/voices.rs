//! Voice engines for the DL-1425. See docs/reference.md.

/// The two CPS-2 parents use the default address mask. Without the
/// external bank enable the DSP does not read from sample ROM.
fn sample(data: &[u8], bank: u16, address: u16) -> i32 {
    if bank & 0x8000 == 0 || data.len() < 2 {
        return 0;
    }
    let index = (usize::from(bank & 0x7fff) << 16) | usize::from(address);
    i32::from(data[index & (data.len() - 1)] as i8)
}

#[derive(Default)]
pub(super) struct Pcm {
    pub bank: u16,
    pub address: i16,
    pub rate: u16,
    pub fraction: u16,
    pub repeat: i16,
    pub end: i16,
    pub gain: i16,
    pub send: i16,
}

impl Pcm {
    pub fn tick(&mut self, data: &[u8]) -> i16 {
        let source = sample(data, self.bank, self.address as u16);
        let output = (source * i32::from(self.gain)) >> 6;
        // The address comparison is signed, even across the 0x7fff seam.
        let mut cursor =
            (i32::from(self.address) << 12) + i32::from(self.fraction >> 4) + i32::from(self.rate);
        if cursor >> 12 >= i32::from(self.end) {
            cursor -= i32::from(self.repeat) << 12;
        }
        let cursor = cursor.clamp(-(1 << 27), (1 << 27) - 1);
        self.address = (cursor >> 12) as i16;
        self.fraction = (cursor << 4) as u16;
        output as i16
    }
}

#[derive(Default)]
pub(super) struct Adpcm {
    pub start: u16,
    pub end: u16,
    pub bank: u16,
    pub gain: i16,
    pub trigger: bool,
    address: u16,
    level: i16,
    step: i32,
    pub output: i16,
}

impl Adpcm {
    pub fn tick(&mut self, data: &[u8], low: bool) {
        if !low {
            if std::mem::take(&mut self.trigger) {
                self.address = self.start;
                self.step = 10;
                self.level = self.gain;
                self.output = 0;
            } else if self.address == self.end {
                self.level = 0;
            }
        }
        let byte = sample(data, self.bank, self.address) as i8;
        let code = if low {
            self.address = self.address.wrapping_add(1);
            (byte << 4) >> 4
        } else {
            byte >> 4
        };
        // Nibble zero, like negative codes, moves the predictor down.
        let magnitude = i32::from(code).abs();
        let change = (magnitude * 2 + 1) * self.step / 2;
        let next = i32::from(self.output) + if code <= 0 { -change } else { change };
        self.output = ((next.clamp(-32768, 32767) * i32::from(self.level)) >> 16) as i16;
        let scale = match magnitude {
            0..=3 => 58,
            4 => 77,
            5 => 102,
            6 => 128,
            _ => 154,
        };
        self.step = (self.step * scale / 64).clamp(1, 2000);
    }
}
