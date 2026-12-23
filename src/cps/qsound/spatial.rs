//! Stereo field, feedback and filtering. Accumulators on the DSP wrap
//! before the explicit limiting stages. See docs/reference.md.

use super::calibration::{DIRECT, IMPULSES, SPATIAL, window};

pub(super) struct Echo {
    pub end: u16,
    pub gain: i16,
    history: [i16; 1024],
    cursor: usize,
    previous: i32,
}

impl Echo {
    pub fn new(second: bool) -> Self {
        Self {
            end: Self::base(second) + 6,
            gain: 0,
            history: [0; 1024],
            cursor: 0,
            previous: 0,
        }
    }

    fn base(second: bool) -> u16 {
        if second { 0x53c } else { 0x554 }
    }

    pub fn tick(&mut self, send: i32, second: bool) -> i32 {
        let length = (self.end.wrapping_sub(Self::base(second)) as i16).clamp(0, 1024);
        let delayed = i32::from(self.history[self.cursor]);
        let output = (delayed + self.previous) >> 1;
        self.previous = delayed;
        let feedback = output * i32::from(self.gain);
        self.history[self.cursor] = (send.wrapping_add(feedback) >> 14) as i16;
        self.cursor += 1;
        if self.cursor >= length as usize {
            self.cursor = 0;
        }
        output
    }
}

fn gains(pan: u16, right: bool) -> [i16; 2] {
    let index = |n: u16| usize::from(if right { 32 - n } else { n });
    match pan {
        0x110..=0x130 => SPATIAL[index(pan - 0x110)],
        0x140..=0x160 => [DIRECT[index(pan - 0x140)], 0],
        _ => [0, 0],
    }
}

pub(super) struct Side {
    pub dry: Path,
    pub wet: Path,
    right: bool,
}

impl Side {
    pub fn new(second: bool, right: bool) -> Self {
        let (dry, wet) = if second {
            let selector = if right { 0xfa4 } else { 0xf73 };
            (
                Path::new(selector, 0),
                Path::new(selector, i16::from(!right)),
            )
        } else {
            (
                Path::new(0, if right { 48 } else { 46 }),
                Path::new(if right { 0xe11 } else { 0xdb2 }, 0),
            )
        };
        Self { dry, wet, right }
    }

    pub fn refresh(&mut self, second: bool) {
        self.wet.filter.load(if second { 45 } else { 95 });
        if second {
            self.dry.filter.load(44);
        }
    }

    pub fn tick(
        &mut self,
        voices: &[i16; 19],
        pan: &[u16; 19],
        echo: i32,
        second: bool,
        adjust: bool,
    ) -> i16 {
        let mut mix = [0i32; 2];
        // The left echo bypasses the wet filter. The right echo does not.
        mix[usize::from(self.right)] = echo << 14;
        for (&voice, &position) in voices.iter().zip(pan) {
            for (acc, volume) in mix.iter_mut().zip(gains(position, self.right)) {
                *acc = acc.wrapping_add(i32::from(voice) * i32::from(volume));
            }
        }
        let [dry, wet] = mix.map(|v| (v.clamp(-0x1fff_ffff, 0x1fff_ffff) >> 14) as i16);
        let a = self.dry.tick(dry, second, adjust);
        let b = self.wet.tick(wet, true, adjust);
        let rounded = a.wrapping_add(b).wrapping_add(8192) >> 14;
        rounded.clamp(-32767, 32767) as i16
    }
}

pub(super) struct Path {
    pub filter: Filter,
    pub delay: i16,
    pub volume: i16,
    buffer: [i16; 51],
    read: usize,
    write: usize,
}

impl Path {
    fn new(selector: u16, delay: i16) -> Self {
        Self {
            filter: Filter::new(selector),
            delay,
            volume: 0x3fff,
            buffer: [0; 51],
            read: 0,
            write: 0,
        }
    }

    fn tick(&mut self, input: i16, filtered: bool, adjust: bool) -> i32 {
        self.buffer[self.write] = if filtered {
            self.filter.tick(input)
        } else {
            input
        };
        let output = i32::from(self.buffer[self.read]) * i32::from(self.volume);
        self.write = (self.write + 1) % 51;
        self.read = if adjust {
            (self.write as i32 - i32::from(self.delay)).rem_euclid(51) as usize
        } else {
            (self.read + 1) % 51
        };
        output
    }
}

pub(super) struct Filter {
    pub selector: u16,
    impulse: [i16; 95],
    history: [i16; 94],
    oldest: usize,
    length: usize,
}

impl Filter {
    fn new(selector: u16) -> Self {
        Self {
            selector,
            impulse: [0; 95],
            history: [0; 94],
            oldest: 0,
            length: 0,
        }
    }

    fn load(&mut self, length: usize) {
        self.oldest = 0;
        self.length = length;
        let start = usize::from(self.selector);
        // The short filters, mute and passthrough share a single window.
        // Responses are measured newest tap first.
        if (0xf2e..0xfff).contains(&start) {
            for (i, tap) in self.impulse.iter_mut().enumerate() {
                *tap = window(start + 94 - i);
            }
        } else {
            // A null lookup in the pin skips the coefficient upload.
            // Preserve the prior response; mute has its own selector.
            let bank = (start as i32 - 0xd53) / 95;
            if let Some(response) = IMPULSES.get(bank as usize) {
                self.impulse = *response;
            }
        }
    }

    fn tick(&mut self, input: i16) -> i16 {
        let Some(n) = self.length.checked_sub(1) else {
            return 0;
        };
        let (earlier, later) = self.history[..n].split_at(self.oldest);
        let samples = std::iter::once(&input)
            .chain(earlier.iter().rev())
            .chain(later.iter().rev());
        let response = &self.impulse[95 - self.length..];
        let total = samples.zip(response).fold(0i32, |sum, (&v, &gain)| {
            sum.wrapping_add(i32::from(v) * i32::from(gain))
        });
        self.history[self.oldest] = input;
        self.oldest = (self.oldest + 1) % n;
        (total >> 14) as i16
    }
}
