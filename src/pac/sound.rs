//! Three-voice WSG, after FBNeo namco_snd.cpp (Nicola Salmoria and Aaron
//! Giles). See pac.rs for revision and license.
use retroflux_state::{Reader, Writer};

#[derive(Default)]
pub(super) struct Voices {
    regs: [u8; 32],
    phase: [u32; 3],
    // NamcoSoundReset clears voice parameters, not register RAM. A latch
    // takes effect again only when a constituent register changes.
    active: [u8; 3],
}

impl Voices {
    registers!(regs, phase, active);
}

pub(super) struct Sound {
    prom: Vec<u8>,
    pub enabled: bool,
    pub voices: Voices,
    pub output: Vec<[i16; 2]>,
    start: u64,
    cursor: usize,
}

impl Sound {
    pub fn new(prom: Vec<u8>) -> Self {
        Self {
            prom,
            enabled: true,
            voices: Voices::default(),
            output: vec![[0; 2]; 800],
            start: 0,
            cursor: 0,
        }
    }
    pub fn reset(&mut self) {
        self.voices.phase = [0; 3];
        self.voices.active = [0; 3];
    }
    pub fn begin(&mut self, at: u64) {
        self.start = at;
        self.cursor = 0;
        self.output.fill([0; 2]);
    }
    pub fn finish(&mut self) {
        self.mix(self.output.len());
    }

    pub fn write(&mut self, at: u64, reg: usize, value: u8) {
        let data = value & 15;
        if self.voices.regs[reg] == data {
            return;
        }
        // SyncInternal uses nominal 60 Hz, 51,200 clocks / 800 samples.
        // Neither unchanged writes nor the master enable synchronize audio.
        self.mix(((at - self.start) / 64).min(800) as usize);
        self.voices.regs[reg] = data;
        match reg {
            5 | 10 | 15 => self.voices.active[reg / 5 - 1] |= 1,
            0x15 | 0x1a | 0x1f => self.voices.active[(reg - 0x15) / 5] |= 2,
            0x10..=0x1e => self.voices.active[reg.saturating_sub(0x11) / 5] |= 4,
            _ => (),
        }
    }

    fn mix(&mut self, end: usize) {
        if end <= self.cursor {
            return;
        }
        let samples = &mut self.output[self.cursor..end];
        self.cursor = end;
        if !self.enabled {
            return;
        }
        let regs = &self.voices.regs;
        for ch in 0..3 {
            let active = self.voices.active[ch];
            if active & 6 != 6 {
                continue;
            }
            let base = ch * 5;
            let mut freq = if ch == 0 { u32::from(regs[16]) } else { 0 };
            for digit in 1..=4 {
                freq |= u32::from(regs[16 + base + digit]) << (4 * digit);
            }
            let volume = i16::from(regs[21 + base]);
            if freq == 0 || volume == 0 {
                continue;
            }
            let wave = if active & 1 != 0 {
                usize::from(regs[5 + base] & 7) * 32
            } else {
                0
            };
            let phase = &mut self.voices.phase[ch];
            for pair in &mut *samples {
                let data = self.prom[wave + ((*phase >> 16) & 31) as usize] & 15;
                let sample = (i16::from(data) - 8) * volume * 256 / 3;
                *pair = [pair[0] + sample; 2];
                *phase = phase.wrapping_add(freq * 4); // 192 kHz internal / 48 kHz
            }
        }
    }

    pub fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&self.enabled)?;
        self.voices.save_registers(w)
    }
    pub fn decode(r: &mut Reader<'_>) -> Result<(bool, Voices), retroflux_sdk::CoreError> {
        let enabled = r.read()?;
        let mut voices = Voices::default();
        voices.load_registers(r)?;
        if voices.regs.iter().any(|&n| n > 15)
            || voices.active.iter().any(|&n| n > 7)
            // All voices advance by 4 * frequency. Only voice zero has
            // the extra low frequency nibble.
            || voices.phase[0] & 3 != 0
            || voices.phase[1..].iter().any(|&n| n & 63 != 0)
        {
            return Err("invalid Namco WSG state".into());
        }
        Ok((enabled, voices))
    }
}
