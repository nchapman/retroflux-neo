//! Four-voice OKI MSM6295. Behavioral reference: Jan Klaassen's FBNeo
//! msm6295.cpp at 88e7f4a5, linear interpolation and the CPS-1 mix.

#[derive(Default)]
struct Voice {
    position: usize,
    end: usize,
    level: i32,
    volume: i32,
    index: usize,
}

pub(super) struct Oki {
    rom: Vec<u8>,
    voices: [Voice; 4],
    pending: Option<usize>,
    status: u8,
    phase: i32,
    previous: i32,
    current: i32,
    steps: [i32; 49],
}

impl Oki {
    pub fn new(rom: Vec<u8>) -> Self {
        Self {
            rom,
            voices: Default::default(),
            pending: None,
            status: 0,
            phase: 0,
            previous: 0,
            current: 0,
            steps: std::array::from_fn(|i| (16.0 * 1.1_f64.powi(i as i32)) as i32),
        }
    }

    registers!(status, phase, previous, current);
    pub fn save(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        w.write(&(self.pending.unwrap_or(1024) as u16))?;
        for v in &self.voices {
            w.write(&[v.position as u32, v.end as u32])?;
            w.write(&[v.level, v.volume])?;
            w.write(&(v.index as u8))?;
        }
        Ok(())
    }

    pub fn load(
        &mut self,
        r: &mut retroflux_state::Reader<'_>,
        mounted: &Self,
    ) -> Result<(), retroflux_sdk::CoreError> {
        self.load_registers(r)?;
        let pending = usize::from(r.read::<u16>()?);
        // The detached decoder has no ROM until commit. Never allow state
        // to start a voice (or inject an interpolation tail) on FM-only boards.
        if mounted.rom.is_empty()
            && (self.status != 0 || self.previous != 0 || self.current != 0 || pending != 1024)
        {
            return Err("OKI state requires sample ROM".into());
        }
        if pending > 1024
            || !pending.is_multiple_of(8)
            || self.status > 15
            || !(0..4096 + (7576 << 12) / 48000).contains(&self.phase)
            || self.previous.unsigned_abs() > 131072
            || self.current.unsigned_abs() > 131072
        {
            return Err("invalid OKI mixer".into());
        }
        self.pending = (pending != 1024).then_some(pending);
        for v in &mut self.voices {
            [v.position, v.end] = r.read::<[u32; 2]>()?.map(|x| x as usize);
            [v.level, v.volume] = r.read()?;
            v.index = usize::from(r.read::<u8>()?);
            if v.position > 0x1fffffe
                || v.end > 0x1fffffe
                || !(-2048..=2047).contains(&v.level)
                || !(0..=256).contains(&v.volume)
                || v.index >= 49
            {
                return Err("invalid OKI voice".into());
            }
        }
        Ok(())
    }

    pub fn swap_rom(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.rom, &mut other.rom);
    }

    pub fn status(&self) -> u8 {
        self.status
    }

    pub fn write(&mut self, value: u8) {
        if self.rom.is_empty() {
            return;
        }
        if let Some(mut offset) = self.pending.take() {
            let channels = value >> 4;
            for (i, voice) in self.voices.iter_mut().enumerate() {
                let bit = 1 << i;
                if channels & bit == 0 || self.status & bit != 0 {
                    continue;
                }
                let Some(entry) = self.rom.get(offset..offset + 6) else {
                    continue;
                };
                let position = address(&entry[..3]);
                let end = address(&entry[3..]);
                // The chip wrapper retains just the low byte of the table
                // pointer for additional voices in a multi-channel write.
                offset &= 255;
                if end >= position + 0x80000 {
                    continue;
                }
                let volume = (256.0 / 1.412537545_f64.powi(i32::from(value & 15))).round() as i32;
                *voice = Voice {
                    position,
                    end,
                    level: -1,
                    volume,
                    index: 0,
                };
                self.status |= bit;
            }
        } else if value & 128 != 0 {
            self.pending = Some(usize::from(value & 127) * 8);
        } else {
            self.status &= !(value >> 3);
        }
    }

    pub fn next(&mut self) -> i16 {
        if self.phase >= 4096 {
            self.phase -= 4096;
            self.previous = self.current;
            self.current = 0;
            for (i, voice) in self.voices.iter_mut().enumerate() {
                if self.status & (1 << i) == 0 {
                    continue;
                }
                if voice.position >= voice.end {
                    self.status &= !(1 << i);
                    continue;
                }
                let byte = self.rom[(voice.position / 2) & 0x3ffff];
                let code = if voice.position & 1 == 0 {
                    byte >> 4
                } else {
                    byte & 15
                };
                self.current += voice.decode(code, self.steps[voice.index]);
            }
        }
        let output = self.previous + (((self.current - self.previous) * self.phase) >> 12);
        self.phase += (7576 << 12) / 48000;
        ((output * 77) >> 8).clamp(-32768, 32767) as i16
    }
}

fn address(raw: &[u8]) -> usize {
    raw.iter().fold(0, |n, &byte| (n << 8) | usize::from(byte)) * 2
}

impl Voice {
    fn decode(&mut self, code: u8, step: i32) -> i32 {
        let mut delta = step >> 3;
        for bit in 0..3 {
            if code & (1 << bit) != 0 {
                delta += step >> (2 - bit);
            }
        }
        if code & 8 != 0 {
            delta = -delta;
        }
        self.level = (self.level + delta).clamp(-2048, 2047);
        self.position += 1;
        let change = if code & 4 == 0 {
            -1
        } else {
            2 + 2 * i32::from(code & 3)
        };
        self.index = (self.index as i32 + change).clamp(0, 48) as usize;
        self.level * self.volume / 16
    }
}
