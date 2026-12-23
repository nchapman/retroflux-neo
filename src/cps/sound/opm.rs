//! YM2151 (OPM) synthesis and the buffered CPS-1 routes. Source-guided
//! Rust port, FBNeo 88e7f4a5, burn/snd/{ym2151.c,ym2151.h,burn_ym2151.cpp}.
//! (c) 1997-2002 Jarek Burczynski (s0246@poczta.onet.pl, bujar@mame.net)
//! Some of the optimizing ideas by Tatsuyuki Satoh.
//! Local noncommercial diagnostic; see LICENSE-FBNeo and docs/reference.md.

use crate::yamaha::{self, Wave};
use modulation::Modulation;
use operator::Operator;

mod measurements;
mod modulation;
mod operator;
mod state;
#[cfg(test)]
mod tests;

const RATE: usize = 3_579_540 / 64;
const OUTPUT: usize = 48_000;
const STEP: usize = (RATE << 16) / OUTPUT;
const HISTORY: usize = 4;

pub(super) struct Stream {
    chip: Chip,
    start: u64,
    phase: usize,
    samples: Vec<[i16; 2]>,
}

impl Stream {
    pub fn new() -> Self {
        Self {
            chip: Chip::new(),
            start: 0,
            phase: 0,
            samples: vec![[0; 2]; HISTORY],
        }
    }

    fn render(&mut self, count: usize) {
        while self.samples.len() < HISTORY + count {
            self.samples.push(self.chip.sample());
        }
    }

    pub fn write(&mut self, at: u64, reg: u8, value: u8) {
        let elapsed = at - self.start;
        self.render((elapsed * RATE as u64 / 4_000_000) as usize);
        self.chip.write(reg, value);
    }

    pub fn timer_a(&mut self) {
        self.chip.csm = 2;
    }

    pub fn mix(&mut self, mono: &[i16; 805], out: &mut [[i16; 2]; 805]) {
        self.render(out.len() * RATE / OUTPUT + 1);
        for (frame, &adpcm) in out.iter_mut().zip(mono) {
            let start = HISTORY + (self.phase >> 16) - 3;
            let weights = yamaha::coefficients((self.phase >> 4) & 4095);
            let mut total = [0; 2];
            for (pair, w) in self.samples[start..].iter().zip(weights) {
                for (sum, s) in total.iter_mut().zip(pair) {
                    *sum += i32::from(*s) * w;
                }
            }
            *frame = total.map(|sum| {
                let fm = (f64::from(sum / 16384) * 0.35) as i32;
                (fm + i32::from(adpcm)).clamp(-32768, 32767) as i16
            });
            self.phase += STEP;
        }
        self.samples.drain(..self.phase >> 16);
        self.phase &= 65535;
        self.start += 67_080;
    }
}

struct Chip {
    wave: Wave,
    channels: [Channel; 8],
    tick: u32,
    divider: u8,
    modulation: Modulation,
    csm: u8,
}

impl Chip {
    fn new() -> Self {
        let mut chip = Self {
            wave: Wave::new(),
            channels: Default::default(),
            tick: 0,
            divider: 0,
            modulation: Modulation::default(),
            csm: 0,
        };
        for ch in &mut chip.channels {
            ch.tune();
        }
        chip
    }

    fn write(&mut self, reg: u8, value: u8) {
        if reg == 8 {
            let ch = &mut self.channels[usize::from(value & 7)];
            for (op, mask) in ch.ops.iter_mut().zip([8, 32, 16, 64]) {
                op.key(1, value & mask != 0, ch.code, self.tick);
            }
        } else if reg < 32 {
            self.modulation.write(reg, value);
        } else {
            self.channels[usize::from(reg & 7)].write(reg, value);
        }
    }

    fn sample(&mut self) -> [i16; 2] {
        self.divider += 1;
        if self.divider == 3 {
            self.divider = 0;
            self.tick = self.tick.wrapping_add(1);
            for ch in &mut self.channels {
                for op in &mut ch.ops {
                    op.clock(ch.code, self.tick, false);
                }
            }
        }

        let mut stereo = [0; 2];
        for (index, ch) in self.channels.iter_mut().enumerate() {
            let noise = if index == 7 {
                self.modulation.sign()
            } else {
                None
            };
            let signal = ch.render(&self.wave, self.modulation.am, noise);
            for (sum, gate) in stereo.iter_mut().zip([64, 128]) {
                if ch.control & gate != 0 {
                    *sum += signal;
                }
            }
        }
        // Modulation is sampled after output, before phase accumulation.
        let pm = self.modulation.advance();
        for ch in &mut self.channels {
            ch.advance(pm);
            if self.csm != 0 {
                for op in &mut ch.ops {
                    op.key(2, self.csm == 2, ch.code, self.tick);
                }
            }
        }
        self.csm = self.csm.saturating_sub(1);
        stereo.map(|s| s.clamp(-32768, 32767) as i16)
    }
}

#[derive(Default)]
struct Channel {
    ops: [Operator; 4],
    control: u8,
    code: u8,
    fraction: u8,
    sensitivity: u8,
    history: [i32; 2],
    delay: i32,
}

impl Channel {
    fn write(&mut self, reg: u8, value: u8) {
        match reg {
            0x20..=0x27 => self.control = value,
            0x28..=0x2f => {
                self.code = value & 127;
                self.tune();
            }
            0x30..=0x37 => {
                self.fraction = value >> 2;
                self.tune();
            }
            0x38..=0x3f => self.sensitivity = value,
            _ => {
                let slot = usize::from(reg >> 3 & 3);
                self.ops[slot].write(reg, value);
                let index = self.index();
                self.ops[slot].tune(self.code, index);
            }
        }
    }

    fn index(&self) -> i32 {
        i32::from(self.code - self.code / 4) * 64 + i32::from(self.fraction)
    }

    fn tune(&mut self) {
        let index = self.index();
        for op in &mut self.ops {
            op.tune(self.code, index);
        }
    }

    fn advance(&mut self, pm: i32) {
        let index = self.index();
        let offset = match self.sensitivity >> 4 & 7 {
            0 => 0,
            n @ 1..=5 => pm >> (6 - n),
            n => pm << (n - 5),
        };
        for op in &mut self.ops {
            op.advance(self.code, index, offset);
        }
    }

    fn render(&mut self, wave: &Wave, am: i32, noise: Option<i32>) -> i32 {
        let am = match self.sensitivity & 3 {
            0 => 0,
            n => am << (n - 1),
        };
        yamaha::route(
            self.control & 7,
            self.control >> 3 & 7,
            &mut self.history,
            &mut self.delay,
            |slot, offset| {
                self.ops[slot].sample(wave, offset, am, if slot == 3 { noise } else { None })
            },
        )
    }
}
