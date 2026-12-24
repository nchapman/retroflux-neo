//! MVS routes and 4-point conversion. Behavioral sources: FBNeo 88e7f4a5
//! burn/{burn.cpp,burn_sound.cpp,burn_sound.h,snd/burn_ym2610.cpp},
//! drv/neogeo/neo_run.cpp, burner/libretro/libretro.cpp. See docs/reference.md.

use super::interpolation::interpolate;
use retroflux_dsp::floor_pcm;
use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

use super::{adpcm::Adpcm, fm::Fm, psg::Psg};

const INTERNAL: usize = 8_000_000 / 144;
const REQUEST: usize = 48_000;
const FRAMES: usize = (REQUEST * 100 + 5918 / 2) / 5918;
const STEP: usize = (INTERNAL << 16) / REQUEST;
const HISTORY: usize = 4;
const FILL: usize = FRAMES * INTERNAL / REQUEST + 1;

#[derive(Clone)]
pub(super) struct Stream {
    pub(super) fm: Fm,
    pub(super) adpcm: Adpcm,
    pub(super) psg: Psg,
    pub(super) start: u64,
    phase: usize,
    music: Vec<[i16; 2]>,
    mono: Vec<i16>,
    pub(super) pcm: Vec<[i16; 2]>,
}

impl Stream {
    pub(super) fn save(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        self.fm.save(w)?;
        self.psg.save(w)?;
        self.adpcm.save(w)?;
        w.write(&(self.phase as u16))?;
        w.write(&(self.music.len() as u16))?;
        for (music, mono) in self.music.iter().zip(&self.mono) {
            w.write(music)?;
            w.write(mono)?;
        }
        Ok(())
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>, start: u64) -> Result<(), CoreError> {
        self.start = start;
        self.fm.load(r)?;
        self.psg.load(r)?;
        self.adpcm.load(r)?;
        self.phase = usize::from(r.read::<u16>()?);
        let tail = usize::from(r.read::<u16>()?);
        if !(HISTORY..=4096).contains(&tail) {
            return Err("invalid YM2610 interpolation history".into());
        }
        self.music.resize(tail, [0; 2]);
        self.mono.resize(tail, 0);
        for (music, mono) in self.music.iter_mut().zip(&mut self.mono) {
            *music = r.read()?;
            *mono = r.read()?;
        }
        Ok(())
    }
}

impl Stream {
    pub(super) fn new(rom: Vec<u8>) -> Self {
        Self {
            fm: Fm::new(),
            adpcm: Adpcm::new(rom),
            psg: Psg::new(),
            start: 0,
            phase: 0,
            music: vec![[0; 2]; HISTORY],
            mono: vec![0; HISTORY],
            pcm: vec![[0; 2]; FRAMES],
        }
    }

    // BurnYM2610Reset resets the chips, not the wrapper's history or phase.
    // Only a fresh machine starts a new output timeline.
    pub(super) fn reset(&mut self) {
        self.fm.reset();
        self.adpcm.reset();
        self.psg.reset();
    }

    // ZetTotalCycles is frame-relative, including any instruction overshoot.
    // Bound standalone timer probes to the wrapper's 4096-slot scratch buffer.
    fn position(&self, at: u64) -> usize {
        let cycles = at - self.start;
        HISTORY
            + (cycles.saturating_mul(INTERNAL as u64) / 4_000_000).min(4096 - HISTORY as u64)
                as usize
    }

    pub(super) fn flush_music(&mut self, at: u64) {
        self.music_to(self.position(at));
    }

    pub(super) fn flush_psg(&mut self, at: u64) {
        self.psg_to(self.position(at));
    }

    fn music_to(&mut self, end: usize) {
        #[cfg(feature = "profile")]
        crate::profile::sound(|w| w.music += end.saturating_sub(self.music.len()) as u64);
        let mut block = [[0; 2]; 128];
        while self.music.len() < end {
            let n = (end - self.music.len()).min(block.len());
            self.fm.render(&mut block[..n]);
            for fm in &block[..n] {
                let adpcm = self.adpcm.sample();
                self.music
                    .push(std::array::from_fn(|i| floor_pcm::<0>(fm[i] + adpcm[i])));
            }
        }
    }

    fn psg_to(&mut self, end: usize) {
        let first = self.mono.len();
        if first < end {
            self.mono.resize(end, 0);
            #[cfg(feature = "profile")]
            crate::profile::sound(|w| w.psg += (end - first) as u64);
            self.psg.render(&mut self.mono[first..]);
        }
    }

    pub(super) fn finish(&mut self, next: u64) {
        let end = (HISTORY + FILL).max(self.music.len()).max(self.mono.len());
        self.music_to(end);
        self.psg_to(end);
        for sample in &mut self.pcm {
            let base = HISTORY + (self.phase >> 16) - 3;
            let mixed = interpolate((self.phase >> 4) & 4095, |i| {
                // PSG gain 0.20 on both routes. Truncate before interpolation.
                let common = i32::from(self.mono[base + i]) / 5;
                self.music[base + i].map(|side| i32::from(side) + common)
            });
            *sample = mixed.map(floor_pcm::<0>);
            self.phase += STEP;
        }
        // Preserve both the interpolation history and already-generated data.
        let consumed = self.phase >> 16;
        self.music.drain(..consumed);
        self.mono.drain(..consumed);
        self.phase &= 0xffff;
        self.start = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_reset_silences_fm_but_does_not_release_held_keys() {
        let mut stream = Stream::new(Vec::new());
        stream.fm.write(false, 0x28, 0x81);
        stream.reset();
        stream.fm.write(false, 0x5d, 31);
        stream.fm.write(false, 0x28, 0x81);
        for _ in 0..6 {
            assert_eq!(stream.fm.sample(), [0; 2]);
        }
        stream.fm.write(false, 0x28, 1);
        stream.fm.write(false, 0x28, 0x81);
        for _ in 0..2 {
            stream.fm.sample();
        }
        assert_eq!(stream.fm.sample(), [12; 2]);
    }

    #[test]
    fn warm_reset_preserves_lfo_clock_and_phase() {
        let mut stream = Stream::new(Vec::new());
        stream.fm.write(false, 0x22, 15);
        for _ in 0..157 {
            stream.fm.sample();
        }
        stream.reset();
        for (addr, value) in [(0x5d, 31), (0x6d, 0x80), (0xb5, 0xf0), (0x28, 0x81)] {
            stream.fm.write(false, addr, value);
        }
        // First EG tick after reset coincides with triangle step 32.
        for _ in 0..2 {
            stream.fm.sample();
        }
        assert_eq!(stream.fm.sample(), [6; 2]);
    }

    #[test]
    fn two_frame_carry_retains_history_and_fractional_phase() {
        let mut stream = Stream::new(vec![0; 256]);
        stream.finish(67584);
        assert_eq!(stream.pcm.len(), 811);
        assert_eq!(stream.music.len(), HISTORY + 1);
        assert_eq!(stream.mono.len(), HISTORY + 1);
        stream.finish(135168);
        assert_eq!(stream.music.len(), HISTORY);
        assert_eq!(stream.mono.len(), HISTORY);
        assert_eq!(stream.phase, (2 * 811 * 75851) & 65535);
    }
}
