//! DL-1425 device diagnostic for CPS-2. Timing follows the 8 MHz sound
//! CPU, nominal 48 kHz, four-point interpolation and unity stereo routing.
//! Behavioral reference: Ian Karlsson's QSound emulation in FBNeo 88e7f4a5.
//! See docs/reference.md. Not a CPS-2 machine or a CPS-1 sound replacement.

mod board;
mod calibration;
pub(super) mod roms;
mod spatial;
mod voices;

#[cfg(test)]
pub(super) use board::test_program;
pub use board::{MAIN_CYCLES, SoundBoard};
pub use roms::SoundRoms;
use spatial::{Echo, Side};
use voices::{Adpcm, Pcm};

/// Z80 budget at 59.63 Hz.
pub const CYCLES: u32 = 800_000_000 / 5963;
/// Fixed stereo block size for the verification profile.
pub const PAIRS: usize = 805;
const STEP: u32 = ((4096u64 * 60_000_000) / 2496 / 48_000) as u32;

/// A stereo processor with frame-local Z80 timestamps, retaining the
/// signal history and fractional sample clock across frame boundaries.
pub struct QSound<'a> {
    samples: &'a [u8],
    dsp: Dsp,
    previous: [[i16; 2]; 4],
    phase: u32,
    output: [[i16; 2]; PAIRS],
    filled: usize,
}

impl<'a> QSound<'a> {
    /// Connect the assembled sample bytes, in DSP address order.
    pub fn new(samples: &'a [u8]) -> Self {
        Self {
            samples,
            dsp: Dsp::new(),
            previous: [[0; 2]; 4],
            phase: 0,
            output: [[0; 2]; PAIRS],
            filled: 0,
        }
    }

    /// Poll the command port. Bit 7 is asserted by a normal DSP tick.
    pub fn status(&mut self, cycle: u32) -> u8 {
        self.sync(cycle);
        if self.dsp.ready { 128 } else { 0 }
    }

    /// Commit a 16-bit command at the register-select write. Any command,
    /// even one to an unmapped register, deasserts ready.
    pub fn write(&mut self, cycle: u32, register: u8, value: u16) {
        self.sync(cycle);
        self.dsp.write(register, value);
    }

    /// Complete this frame and start the next frame's timestamp domain.
    pub fn finish(&mut self) -> &[[i16; 2]; PAIRS] {
        self.sync(CYCLES);
        self.filled = 0;
        &self.output
    }

    fn sync(&mut self, cycle: u32) {
        let target = (cycle.min(CYCLES) * PAIRS as u32 / CYCLES) as usize;
        while self.filled < target {
            self.phase += STEP;
            if self.phase >= 4096 {
                self.phase -= 4096;
                self.previous.rotate_left(1);
                self.previous[3] = self.dsp.tick(self.samples);
            }
            let weights = crate::yamaha::coefficients(self.phase as usize);
            let mut mix = [0; 2];
            for (pair, weight) in self.previous.iter().zip(weights) {
                for (sum, &sample) in mix.iter_mut().zip(pair) {
                    *sum += i32::from(sample) * weight;
                }
            }
            self.output[self.filled] = mix.map(|s| (s / 16384).clamp(-32768, 32767) as i16);
            self.filled += 1;
        }
    }
}

// DSP entry addresses written by the audio program.
const INIT_B: u16 = 0x61a;
const LOAD_A: u16 = 0x039;
const LOAD_B: u16 = 0x04f;
const RUN_A: u16 = 0x314;
const RUN_B: u16 = 0x6b2;

struct Dsp {
    state: u16,
    next: u16,
    slot: usize,
    ready: bool,
    adjust: bool,
    output: [i16; 2],
    mixer: Mixer,
}

impl Dsp {
    fn new() -> Self {
        Self {
            state: 0,
            next: 0,
            slot: 0,
            ready: false,
            adjust: false,
            output: [0; 2],
            mixer: Mixer::new(false),
        }
    }

    fn tick(&mut self, data: &[u8]) -> [i16; 2] {
        match self.state {
            RUN_A | RUN_B => {
                self.ready = true;
                self.output = self.mixer.mix(
                    data,
                    self.slot,
                    self.state == RUN_B,
                    std::mem::take(&mut self.adjust),
                );
                self.advance(6);
            }
            LOAD_A | LOAD_B => {
                let second = self.state == LOAD_B;
                for side in &mut self.mixer.sides {
                    side.refresh(second);
                }
                self.next = if second { RUN_B } else { RUN_A };
                self.state = self.next;
            }
            _ => {
                // A mode change holds the previous stereo output through
                // three initialization ticks and one coefficient reload.
                if self.slot == 0 {
                    let second = self.state == INIT_B;
                    self.mixer = Mixer::new(second);
                    self.next = if second { LOAD_B } else { LOAD_A };
                    self.adjust = true;
                    self.ready = false;
                }
                self.advance(3);
            }
        }
        self.output
    }

    fn advance(&mut self, period: usize) {
        self.slot += 1;
        if self.slot == period {
            self.slot = 0;
            self.state = self.next;
        }
    }

    fn write(&mut self, register: u8, value: u16) {
        self.ready = false;
        let index = usize::from(register);
        let mixer = &mut self.mixer;
        match register {
            0..=0x7f => mixer.pcm_register(index, value),
            0x80..=0x92 => mixer.pan[index - 0x80] = value,
            0x93 => mixer.echo.gain = value as i16,
            0xba..=0xc9 => mixer.pcm[index - 0xba].send = value as i16,
            0xca..=0xd5 => {
                let voice = &mut mixer.adpcm[(index - 0xca) / 4];
                match (index - 0xca) % 4 {
                    0 => voice.start = value,
                    1 => voice.end = value,
                    2 => voice.bank = value,
                    _ => voice.gain = value as i16,
                }
            }
            0xd6..=0xd8 => mixer.adpcm[index - 0xd6].trigger = value != 0,
            0xd9 => mixer.echo.end = value,
            0xe2 => self.adjust = value != 0,
            0xe3 => self.next = value,
            0xda..=0xe1 | 0xe4..=0xe7 => {
                let base = match register {
                    0xda..=0xdd => 0xda,
                    0xde..=0xe1 => 0xde,
                    _ => 0xe4,
                };
                let side = &mut mixer.sides[(index - base) / 2];
                let path = if index % 2 == 0 {
                    &mut side.wet
                } else {
                    &mut side.dry
                };
                match base {
                    0xda => path.filter.selector = value,
                    0xde => path.delay = value as i16,
                    _ => path.volume = value as i16,
                }
            }
            _ => (),
        }
    }
}

struct Mixer {
    pcm: [Pcm; 16],
    adpcm: [Adpcm; 3],
    pan: [u16; 19],
    echo: Echo,
    sides: [Side; 2],
}

impl Mixer {
    fn new(second: bool) -> Self {
        let mut pcm: [Pcm; 16] = Default::default();
        let mut adpcm: [Adpcm; 3] = Default::default();
        for voice in &mut pcm {
            voice.bank = 0x8000;
        }
        for voice in &mut adpcm {
            voice.bank = 0x8000;
        }
        Self {
            pcm,
            adpcm,
            pan: [0x120; 19],
            echo: Echo::new(second),
            sides: [Side::new(second, false), Side::new(second, true)],
        }
    }

    fn pcm_register(&mut self, index: usize, value: u16) {
        let channel = index / 8;
        let voice = &mut self.pcm[channel];
        match index % 8 {
            // The bank port precedes the rest of its voice by one channel.
            0 => self.pcm[(channel + 1) % 16].bank = value,
            1 => voice.address = value as i16,
            2 => voice.rate = value,
            3 => voice.fraction = value,
            4 => voice.repeat = value as i16,
            5 => voice.end = value as i16,
            6 => voice.gain = value as i16,
            _ => (),
        }
    }

    fn mix(&mut self, data: &[u8], slot: usize, second: bool, adjust: bool) -> [i16; 2] {
        let mut send = 0i32;
        let mut voices = [0; 19];
        for (sample, voice) in voices.iter_mut().zip(&mut self.pcm) {
            *sample = voice.tick(data);
            send = send.wrapping_add(i32::from(*sample) * i32::from(voice.send));
        }
        self.adpcm[slot % 3].tick(data, slot >= 3);
        for (sample, voice) in voices[16..].iter_mut().zip(&self.adpcm) {
            *sample = voice.output;
        }
        let echo = self.echo.tick(send, second);
        self.sides
            .each_mut()
            .map(|side| side.tick(&voices, &self.pan, echo, second, adjust))
    }
}

#[cfg(test)]
mod tests;
