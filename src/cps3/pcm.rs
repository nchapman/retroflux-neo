//! Sixteen-voice sample playback. Behavioral reference: Philip Bennett's
//! CPS-3 sound emulation in FBNeo 88e7f4a5 (see docs/reference.md).

use super::{FPS_100, PAIRS};

// The internal block uses whole Hz, not the host's fractional frame rate.
const CHIP_BLOCK: usize = (42_954_500 / 3 / 384) / (FPS_100 / 100);
const RATE_Q12: u32 = ((CHIP_BLOCK << 12) / PAIRS) as u32;

#[derive(Default)]
pub(super) struct Mixer {
    voices: [Voice; 16],
    keys: u16,
}

#[derive(Default)]
struct Voice {
    words: [u16; 16],
    offset: u32,
    phase: u16,
}

impl Mixer {
    pub fn read(&self, index: usize) -> u16 {
        match index {
            0..256 => self.voices[index / 16].words[index % 16],
            256 => self.keys,
            _ => 0,
        }
    }

    pub fn write(&mut self, index: usize, value: u16) {
        match index {
            0..256 => self.voices[index / 16].words[index % 16] = value,
            256 => {
                let rising = value & !self.keys;
                for (i, voice) in self.voices.iter_mut().enumerate() {
                    if rising & (1 << i) != 0 {
                        voice.offset = 0;
                        voice.phase = 0;
                    }
                }
                self.keys = value;
            }
            _ => (),
        }
    }

    pub fn render(&mut self, data: &[u8]) -> [[i16; 2]; PAIRS] {
        let mut output = [[0; 2]; PAIRS];
        for (i, voice) in self.voices.iter_mut().enumerate() {
            if self.keys & (1 << i) != 0 {
                voice.mix(data, &mut output);
            }
        }
        output
    }
}

impl Voice {
    fn address(&self, low: usize, high: usize) -> u32 {
        let [lo, hi] = [self.words[low], self.words[high]].map(u32::from);
        (lo | (hi << 16)).wrapping_sub(0x40_0000)
    }

    fn mix(&mut self, data: &[u8], output: &mut [[i16; 2]]) {
        let base = self.address(2, 3);
        let end = self.address(10, 11);
        let repeat = self.address(7, 9);
        let pitch = (u32::from(self.words[6]) * RATE_Q12) >> 12;
        let levels = [self.words[14], self.words[15]].map(|v| i32::from(v as i16));
        let mut phase = u32::from(self.phase);
        for pair in output {
            self.offset = self.offset.wrapping_add(phase >> 12);
            phase &= 0xfff;
            if base.wrapping_add(self.offset) >= end {
                if self.words[5] == 0 {
                    // Exhaustion stops mixing but does not clear the key latch.
                    break;
                }
                self.offset = repeat.wrapping_sub(base);
            }
            let lane = base.wrapping_add(self.offset) ^ 1;
            let Some(&byte) = data.get(lane as usize) else {
                break;
            };
            let sample = i32::from(byte as i8);
            phase += pitch;
            // Clip after each voice; later voices can pull a peak back down.
            for (out, level) in pair.iter_mut().zip(levels) {
                *out = out.saturating_add(((sample * level) >> 8) as i16);
            }
        }
        self.phase = phase as u16;
    }
}
