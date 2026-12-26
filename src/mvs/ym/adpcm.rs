//! YM2610 ROM playback for shared or separate MVS sample regions. Behavioral sources:
//! libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab, src/burn/snd/
//! fm.{c,h}, ymdeltat.{c,h}, burn_ym2610.cpp and drv/neogeo/neo_run.cpp.
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! Delta-T: Tatsuyuki Satoh, based on Hiromitsu Shioya's YM2610 emulator,
//! improved by Jarek Burczynski; interpolation by ElSemi, EOS by Acho A. Tang.
//! Retain LICENSE-FBNeo for full terms, notices and disclaimers (Team FB Neo
//! © 2004–2025, Final Burn © 2001 Dave, MAME and contributors).

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

// Default libretro FM interpolation: 8 MHz / 144 truncated to 55,555 Hz.
// The resulting frequency base is 100000/99999. In Q16 the A increment
// truncates to 21845 and every possible Delta-N still truncates to itself.
const A_INCREMENT: u16 = 21845;
const CENTER: u8 = 0xc0;

#[derive(Clone)]
pub(super) struct Adpcm {
    pub(super) rom: std::sync::Arc<Vec<u8>>,
    pub(super) delta_rom: Option<std::sync::Arc<Vec<u8>>>,
    voices: [Voice; 6],
    attenuation: u8,
    delta: Delta,
    ended: u8,
    masked: u8,
}

impl Pages {
    fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&self.bytes)?;
        w.write(&[self.start as u32, self.end as u32])
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.bytes = r.read()?;
        let [start, end] = r.read::<[u32; 2]>()?;
        if start > 0xffff00 || start & 255 != 0 || end > 0xffffff {
            return Err("invalid ADPCM page".into());
        }
        self.start = start as usize;
        self.end = end as usize;
        Ok(())
    }
}

impl Voice {
    registers!(playing, pan, attenuation, phase, predictor);
}

impl Delta {
    registers!(
        playing, repeat, pan, volume, rate_bytes, rate, phase, previous, predictor, step
    );
}

impl Adpcm {
    registers!(attenuation, ended, masked);

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        for v in &self.voices {
            v.save_registers(w)?;
            v.pages.save(w)?;
            w.write(&(v.cursor as u32))?;
            w.write(&(v.index as u8))?;
        }
        self.delta.save_registers(w)?;
        self.delta.pages.save(w)?;
        w.write(&(self.delta.cursor as u32))
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.load_registers(r)?;
        if self.ended & (0x40 | self.masked) != 0 {
            return Err("invalid ADPCM end flags".into());
        }
        if self.attenuation > 63 {
            return Err("invalid ADPCM master attenuation".into());
        }
        for v in &mut self.voices {
            v.load_registers(r)?;
            v.pages.load(r)?;
            v.cursor = r.read::<u32>()? as usize;
            v.index = usize::from(r.read::<u8>()?);
            if v.index >= Voice::STEPS.len()
                || v.cursor > 0x2000000
                || v.attenuation > 31
                || v.pan & !CENTER != 0
                || !(-4096..2048).contains(&v.predictor)
            {
                return Err("invalid ADPCM-A voice".into());
            }
        }
        let d = &mut self.delta;
        d.load_registers(r)?;
        d.pages.load(r)?;
        d.cursor = r.read::<u32>()? as usize;
        if d.cursor > 0x1ffffff
            || d.pan & !CENTER != 0
            || !(0..=255).contains(&d.volume)
            || i16::try_from(d.previous).is_err()
            || i16::try_from(d.predictor).is_err()
            || !((!d.playing && d.step == 0) || (127..=24576).contains(&d.step))
        {
            return Err("invalid Delta-T decoder".into());
        }
        Ok(())
    }
}

impl Adpcm {
    pub(super) fn new(rom: Vec<u8>) -> Self {
        let mut chip = Self {
            rom: rom.into(),
            delta_rom: None,
            voices: Default::default(),
            attenuation: 0,
            delta: Delta::default(),
            ended: 0,
            masked: 0,
        };
        chip.reset();
        chip
    }

    pub(super) fn reset(&mut self) {
        // YM2610ResetChip resets effective addresses, not the register bytes
        // used by subsequent partial writes. Instrument attenuation survives too.
        for voice in &mut self.voices {
            *voice = Voice {
                pages: voice.pages.reset(),
                attenuation: voice.attenuation,
                pan: CENTER,
                ..Voice::default()
            };
        }
        self.attenuation = 63;
        self.delta = Delta {
            pages: self.delta.pages.reset(),
            rate_bytes: self.delta.rate_bytes,
            pan: CENTER,
            ..Delta::default()
        };
        self.ended = 0;
        // Only Init, not ResetChip, initializes the Delta-T EOS enable.
        self.masked &= 0x80;
    }

    pub(super) fn status(&self) -> u8 {
        self.ended
    }

    pub(super) fn write(&mut self, upper: bool, addr: u8, value: u8) {
        if !upper {
            if addr == 0x1c {
                self.masked = value;
                self.ended &= !value;
            } else {
                let rom = self.delta_rom.as_ref().unwrap_or(&self.rom);
                self.delta.write(addr, value, rom.len());
            }
            return;
        }
        match addr {
            0 => {
                for (index, voice) in self.voices.iter_mut().enumerate() {
                    if value & (1 << index) != 0 {
                        voice.playing = value & 0x80 == 0 && voice.pages.start < self.rom.len();
                        if voice.playing {
                            voice.cursor = voice.pages.start * 2;
                            voice.phase = 0;
                            voice.predictor = 0;
                            voice.index = 0;
                        }
                    }
                }
            }
            1 => self.attenuation = !value & 63,
            0x08..=0x2f => {
                let Some(voice) = self.voices.get_mut(usize::from(addr & 7)) else {
                    return;
                };
                if addr < 0x10 {
                    voice.pan = value & CENTER;
                    voice.attenuation = !value & 31;
                } else {
                    voice.pages.write(usize::from((addr - 0x10) / 8), value);
                }
            }
            _ => {}
        }
    }

    /// Add internal stereo frames, before clipping, to the panned FM channels
    /// (each >> 1): A directly, Delta-T >> 9. Clamp only the sum to i16.
    /// Registers are fixed within a block and voices share nothing but the
    /// end flags, so each can run through the whole block on its own.
    pub(super) fn render(&mut self, out: &mut [[i32; 2]]) {
        if self.delta.playing {
            let rom = self.delta_rom.as_ref().unwrap_or(&self.rom);
            for mix in &mut *out {
                #[cfg(feature = "profile")]
                crate::profile::sound(|w| w.delta += 1);
                let Some(level) = self.delta.sample(rom) else {
                    self.delta.playing = false;
                    self.ended |= 0x80 & !self.masked;
                    break;
                };
                route(mix, self.delta.pan, level >> 9);
            }
        }
        for (index, voice) in self.voices.iter_mut().enumerate() {
            if !voice.playing {
                continue;
            }
            for mix in &mut *out {
                #[cfg(feature = "profile")]
                crate::profile::sound(|w| w.adpcm_voices += 1);
                let Some(level) = voice.sample(&self.rom, self.attenuation) else {
                    voice.playing = false;
                    self.ended |= (1 << index) & !self.masked;
                    break;
                };
                route(mix, voice.pan, level);
            }
        }
    }

    #[cfg(test)]
    fn sample(&mut self) -> [i32; 2] {
        let mut mix = [[0; 2]];
        self.render(&mut mix);
        mix[0]
    }
}

fn route(mix: &mut [i32; 2], pan: u8, level: i32) {
    if pan & 0x80 != 0 {
        mix[0] += level;
    }
    if pan & 0x40 != 0 {
        mix[1] += level;
    }
}

#[derive(Default, Clone, Copy)]
struct Pages {
    bytes: [u8; 4],
    start: usize,
    end: usize,
}

impl Pages {
    fn reset(self) -> Self {
        Self {
            bytes: self.bytes,
            ..Self::default()
        }
    }

    fn write(&mut self, index: usize, value: u8) {
        self.bytes[index] = value;
        let [a, b, c, d] = self.bytes;
        if index < 2 {
            self.start = usize::from(u16::from_le_bytes([a, b])) << 8;
        } else {
            // Both engines test equality *before* decoding this byte.
            self.end = (usize::from(u16::from_le_bytes([c, d])) << 8) | 255;
        }
    }
}

fn nibble(rom: &[u8], cursor: usize) -> Option<u8> {
    let byte = *rom.get(cursor / 2)?;
    Some(if cursor & 1 == 0 {
        byte >> 4
    } else {
        byte & 15
    })
}

fn difference(code: u8, step: i32) -> i32 {
    let magnitude = (2 * i32::from(code & 7) + 1) * step / 8;
    if code & 8 == 0 { magnitude } else { -magnitude }
}

#[derive(Clone, Default)]
struct Voice {
    pages: Pages,
    playing: bool,
    pan: u8,
    attenuation: u8,
    cursor: usize, // nibbles
    phase: u16,
    predictor: i32,
    index: usize,
}

impl Voice {
    const STEPS: [i32; 49] = {
        let mut table = [0; 49];
        let mut size = 16.0;
        let mut i = 0;
        while i < table.len() {
            table[i] = size as i32;
            size *= 1.1;
            i += 1;
        }
        table
    };

    fn sample(&mut self, rom: &[u8], total: u8) -> Option<i32> {
        let (phase, advance) = self.phase.overflowing_add(A_INCREMENT);
        self.phase = phase;
        if advance {
            // The comparator ignores the bank nibble. Don't clamp A end to ROM.
            if (self.cursor ^ (self.pages.end * 2)) & 0x1f_ffff == 0 {
                return None;
            }
            // Fail closed if a malformed range runs off ROM (unchecked in fm.c).
            let code = nibble(rom, self.cursor)?;
            self.cursor += 1;
            self.predictor += difference(code, Self::STEPS[self.index]);
            // FBNeo tests *all* bits above bit 10, not just bit 11. Large
            // negative excursions therefore differ from normal 12-bit wrap.
            if !(0..2048).contains(&self.predictor) {
                self.predictor |= !0xfff;
            }
            let change = [-1, -1, -1, -1, 2, 5, 7, 9][usize::from(code & 7)];
            self.index = self.index.saturating_add_signed(change).min(48);
        }
        let loss = total + self.attenuation;
        if loss >= 63 {
            return Some(0);
        }
        let gain = 15 - i32::from(loss & 7);
        Some(((self.predictor * gain) >> (1 + loss / 8)) & !3)
    }
}

#[derive(Clone, Default)]
struct Delta {
    pages: Pages,
    playing: bool,
    repeat: bool,
    pan: u8,
    volume: i32,
    rate_bytes: [u8; 2],
    rate: u16,
    phase: u16,
    cursor: usize,
    previous: i32,
    predictor: i32,
    step: i32,
}

impl Delta {
    fn write(&mut self, addr: u8, value: u8, size: usize) {
        match addr {
            0x10 => {
                // External ROM is forced; record and reset inhibit synthesis.
                self.playing = value & 0xc1 == 0x80 && self.pages.start < size;
                self.repeat = value & 0x10 != 0;
                self.pages.end = self.pages.end.min(size.saturating_sub(1));
                self.phase = 0;
                self.restart();
            }
            0x11 => self.pan = value & CENTER,
            0x12..=0x15 => self.pages.write(usize::from(addr - 0x12), value),
            0x19..=0x1a => {
                self.rate_bytes[usize::from(addr - 0x19)] = value;
                self.rate = u16::from_le_bytes(self.rate_bytes);
            }
            0x1b => self.volume = i32::from(value),
            _ => {}
        }
    }

    fn restart(&mut self) {
        self.cursor = self.pages.start * 2;
        self.previous = 0;
        self.predictor = 0;
        self.step = 127;
    }

    fn sample(&mut self, rom: &[u8]) -> Option<i32> {
        let (phase, advance) = self.phase.overflowing_add(self.rate);
        self.phase = phase;
        if advance {
            if self.cursor / 2 >= rom.len() {
                return None;
            }
            if self.cursor == self.pages.end * 2 {
                if !self.repeat {
                    return None;
                }
                self.restart(); // keep fractional phase, decode immediately
            }
            let code = nibble(rom, self.cursor)?;
            self.cursor = (self.cursor + 1) & 0x1ff_ffff;
            self.previous = self.predictor;
            self.predictor = (self.predictor + difference(code, self.step)).clamp(-32768, 32767);
            let factor = [57, 57, 57, 57, 77, 102, 128, 153][usize::from(code & 7)];
            self.step = (self.step * factor / 64).clamp(127, 24576);
        }
        let weight = i32::from(phase);
        let interpolated = self.previous * (65536 - weight) + self.predictor * weight;
        Some((interpolated >> 16) * self.volume)
    }
}

#[cfg(test)]
mod tests {
    use super::Adpcm;

    fn advance(chip: &mut Adpcm, count: usize) -> [i32; 2] {
        let mut last = [0; 2];
        for _ in 0..count {
            last = chip.sample();
        }
        last
    }

    fn delta(chip: &mut Adpcm, rate: u16, control: u8) {
        let [lo, hi] = rate.to_le_bytes();
        for (addr, value) in [
            (0x14, 0),
            (0x19, lo),
            (0x1a, hi),
            (0x1b, 255),
            (0x10, control),
        ] {
            chip.write(false, addr, value);
        }
    }

    #[test]
    fn reject_impossible_or_masked_end_flags_on_restore() {
        let mut chip = Adpcm::new(Vec::new());
        for (ended, masked) in [(0x40, 0), (1, 1), (0x80, 0x80)] {
            chip.ended = ended;
            chip.masked = masked;
            let mut bytes = [0; 512];
            chip.save(&mut super::Writer::new(&mut bytes)).unwrap();
            assert!(
                Adpcm::new(Vec::new())
                    .load(&mut super::Reader::new(&bytes))
                    .is_err()
            );
        }
    }

    #[test]
    fn restore_rejects_voices_outside_their_registers_and_decoder_range() {
        let restore = |chip: &Adpcm| {
            let mut bytes = [0; 512];
            chip.save(&mut super::Writer::new(&mut bytes)).unwrap();
            Adpcm::new(Vec::new())
                .load(&mut super::Reader::new(&bytes))
                .is_ok()
        };
        assert!(restore(&Adpcm::new(Vec::new())));
        let cases: [fn(&mut Adpcm); 15] = [
            |chip| chip.attenuation = 64,
            |chip| chip.voices[5].index = super::Voice::STEPS.len(),
            |chip| chip.voices[5].cursor = 0x2000001,
            |chip| chip.voices[5].attenuation = 32,
            |chip| chip.voices[5].pan = 1,
            |chip| chip.voices[5].predictor = 2048,
            |chip| chip.voices[5].predictor = -4097,
            |chip| chip.delta.cursor = 0x2000000,
            |chip| chip.delta.pan = 1,
            |chip| chip.delta.volume = 256,
            |chip| chip.delta.previous = 32768,
            |chip| chip.delta.predictor = -32769,
            |chip| chip.delta.step = 126,
            |chip| chip.delta.step = 24577,
            |chip| {
                chip.delta.playing = true;
                chip.delta.step = 0;
            },
        ];
        for (i, corrupt) in cases.into_iter().enumerate() {
            let mut chip = Adpcm::new(Vec::new());
            corrupt(&mut chip);
            assert!(!restore(&chip), "case {i}");
        }
    }

    #[test]
    fn a_predictor_excursions_hold_and_relevel() {
        let mut chip = Adpcm::new(vec![0x77; 256]);
        chip.write(true, 1, 63);
        chip.write(true, 0x20, 0);
        chip.write(true, 0, 1);
        assert_eq!(advance(&mut chip, 3), [0; 2]);
        assert_eq!(chip.sample(), [224; 2]);
        chip.write(true, 8, 0x97);
        assert_eq!(chip.sample(), [112, 0]);
        chip.write(true, 8, 0x5f);
        assert_eq!(chip.sample(), [0, 224]);
        for level in [740, 1980, 4912, 11856, -2468, -11364, 10460, -29156, -7328] {
            assert_eq!(chip.sample(), [0, level]);
            advance(&mut chip, 2);
        }
        chip.write(true, 0, 0x81);
        assert_eq!(advance(&mut chip, 1600), [0; 2]);
        assert_eq!(chip.status(), 0);
    }

    #[test]
    fn all_six_a_voices_mix_unclipped_and_compare_only_low_twenty_address_bits() {
        let mut chip = Adpcm::new(vec![0x77; 256]);
        chip.write(true, 1, 63);
        for channel in 0..6 {
            chip.write(true, 0x28 + channel, 0x10);
        }
        chip.write(true, 0, 0x3f);
        assert_eq!(advance(&mut chip, 16), [71136; 2]);
        advance(&mut chip, 1533 - 16);
        assert_eq!(chip.status(), 0);
        assert_eq!(chip.sample(), [0; 2]);
        assert_eq!(chip.status(), 0x3f);
        chip.write(true, 0, 0x3f);
        assert_eq!(chip.status(), 0x3f);
        chip.write(false, 0x1c, 0x25);
        assert_eq!(chip.status(), 0x1a);
        advance(&mut chip, 1534);
        chip.write(false, 0x1c, 0);
        assert_eq!(chip.status(), 0x1a);
    }

    #[test]
    fn delta_high_nibble_first_signed_interpolation_and_clamped_end() {
        let mut chip = Adpcm::new(vec![0x7f, 0x08, 0x5d, 0x2a, 0xff]);
        delta(&mut chip, 0x8000, 0x80);
        chip.write(false, 0x11, 0x40);
        for level in [
            0, 0, 59, 118, -23, -165, -142, -120, -140, -160, 36, 232, -81, -393, -167, 60,
        ] {
            assert_eq!(chip.sample(), [0, level]);
        }
        chip.sample();
        assert_eq!(chip.status(), 0);
        assert_eq!(chip.sample(), [0; 2]);
        assert_eq!(chip.status(), 0x80);
        chip.write(false, 0x10, 1);
        assert_eq!(chip.status(), 0x80);
    }

    #[test]
    fn blocks_match_single_frames_when_voices_end_or_repeat_inside_them() {
        // One page: the A voices end after 1,533 frames, a full-rate
        // Delta-T after 512 unless it repeats.
        let rom: Vec<u8> = (0..256).map(|i| ((i * 73) >> 2) as u8).collect();
        for (control, masked) in [(0x80, 0), (0x90, 0), (0x80, 0x82)] {
            let mut single = Adpcm::new(rom.clone());
            single.write(false, 0x1c, masked);
            single.write(true, 1, 63);
            for (channel, pan) in [(0, 0xdf), (1, 0x9f), (4, 0x5a)] {
                single.write(true, 8 + channel, pan);
                single.write(true, 0x20 + channel, 0);
            }
            single.write(true, 0, 0x13);
            delta(&mut single, 0xffff, control);
            let mut block = single.clone();
            for size in [1, 128, 7, 100].into_iter().cycle().take(40) {
                // FM is already in the block when ADPCM is added to it.
                let mut mix = vec![[5, -9]; size];
                block.render(&mut mix);
                for frame in mix {
                    let [left, right] = single.sample();
                    assert_eq!(frame, [left + 5, right - 9]);
                }
                assert_eq!(block.status(), single.status());
                let [a, b] = [&block, &single].map(|chip| {
                    let mut bytes = [0; 512];
                    chip.save(&mut super::Writer::new(&mut bytes)).unwrap();
                    bytes
                });
                assert_eq!(a, b);
            }
            let ended = if control == 0x90 { 0x13 } else { 0x93 };
            assert_eq!(single.status(), ended & !masked);
        }
    }

    #[test]
    fn delta_loop_restarts_predictor_without_discarding_phase() {
        let mut chip = Adpcm::new(vec![0x77; 256]);
        delta(&mut chip, 0xffff, 0x90);
        assert_eq!(advance(&mut chip, 511), [16319; 2]);
        assert_eq!(chip.sample(), [117; 2]);
        assert_eq!(chip.status(), 0);
        chip.write(false, 0x10, 0x81);
        assert_eq!(advance(&mut chip, 600), [0; 2]);
        assert_eq!(chip.status(), 0);
    }

    #[test]
    fn reset_restores_only_a_flags_and_preserves_partial_rate_writes() {
        let mut chip = Adpcm::new(vec![0x77; 256]);
        delta(&mut chip, 0x8000, 0x80);
        chip.write(false, 0x1c, 0xff);
        chip.reset();
        chip.write(true, 0, 0x3f);
        chip.write(false, 0x19, 0);
        chip.write(false, 0x10, 0x80);
        advance(&mut chip, 4);
        assert_eq!(chip.status(), 0x3f);
        chip.write(false, 0x1c, 0);
        chip.write(false, 0x10, 0x80);
        chip.sample();
        assert_eq!(chip.status(), 0x3f);
        chip.sample();
        assert_eq!(chip.status(), 0xbf);
        chip.reset();
        assert_eq!(chip.status(), 0);
    }

    #[test]
    fn reset_drops_effective_a_addresses_but_keeps_page_bytes_and_level() {
        let mut rom = vec![0; 512];
        rom[256] = 0x70;
        let mut chip = Adpcm::new(rom);
        chip.write(true, 8, 0x97);
        chip.write(true, 0x10, 1);
        chip.write(true, 0x20, 1);
        chip.reset();
        chip.write(true, 0, 1);
        advance(&mut chip, 4);
        assert_eq!(chip.status(), 1);
        chip.write(true, 1, 63);
        chip.write(true, 0x18, 0);
        chip.write(true, 0x28, 0);
        chip.write(true, 0, 1);
        assert_eq!(advance(&mut chip, 4), [112; 2]);
    }

    #[test]
    fn both_engines_read_the_same_page_and_ignore_unmapped_starts() {
        let mut rom = vec![0; 512];
        rom[256] = 0x7f;
        let mut chip = Adpcm::new(rom);
        chip.write(true, 1, 63);
        chip.write(true, 0x10, 1);
        chip.write(true, 0x20, 1);
        chip.write(true, 0, 1);
        chip.write(false, 0x12, 1);
        delta(&mut chip, 0x8000, 0xa0);
        chip.write(false, 0x14, 1);
        chip.write(false, 0x11, 0x80);
        assert_eq!(advance(&mut chip, 4), [342, 224]);
        chip.write(true, 0x10, 2);
        chip.write(true, 0, 1);
        chip.write(false, 0x12, 2);
        chip.write(false, 0x10, 0xa0);
        assert_eq!(advance(&mut chip, 1600), [0; 2]);
        assert_eq!(chip.status(), 0);
    }
}
