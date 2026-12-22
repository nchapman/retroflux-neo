//! Four-channel YM2610 FM, for the MVS 8 MHz clock with FM interpolation on.
//! Source-guided Rust port: libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab,
//! src/burn/{snd/{fm.c,fm.h,burn_ym2610.cpp},drv/neogeo/neo_run.cpp}.
//! fm.c: Copyright (C) 2001, 2002, 2003 Jarek Burczynski (bujar at mame dot net)
//! Copyright (C) 1998 Tatsuyuki Satoh , MultiArcadeMachineEmulator development
//! Local noncommercial diagnostic. See LICENSE-FBNeo for full terms and notices
//! (Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors),
//! including source and redistribution conditions. See docs/reference.md.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

mod envelope;
mod pitch;
#[cfg(test)]
mod tests;

use envelope::Envelope;
use pitch::{Lfo, Pitch};

pub(super) struct Fm {
    channels: [Channel; 4],
    wave: Wave,
    lfo: Lfo,
    high: u16,
    split_high: u16,
    split: [Pitch; 3],
    mode: u8,
    divider: u8,
    tick: u32,
    // The SSG-EG release path in fm.c assigns, rather than compares, the
    // chip type. This changes subsequent envelope processing chip-wide.
    eg_2612: bool,
}

impl Fm {
    registers!(high, split_high, mode, divider, tick, eg_2612);

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        self.lfo.save(w)?;
        w.write(&self.split.map(|p| p.0))?;
        for channel in &self.channels {
            channel.save_registers(w)?;
            w.write(&channel.pitch.0)?;
            for op in &channel.ops {
                op.save_registers(w)?;
                op.env.save(w)?;
            }
        }
        Ok(())
    }

    pub(super) fn load(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.load_registers(r)?;
        self.lfo.load(r)?;
        self.split = r.read::<[u16; 3]>()?.map(Pitch);
        if self.divider >= 3
            || (self.high | self.split_high) & !0x3f00 != 0
            || self.split.iter().any(|p| p.0 > 0x3fff)
        {
            return Err("invalid FM pitch latch or clock".into());
        }
        for channel in &mut self.channels {
            channel.load_registers(r)?;
            channel.pitch = Pitch(r.read()?);
            if channel.pitch.0 > 0x3fff
                || channel.feedback > 7
                || channel.algorithm > 7
                || channel.history.iter().any(|n| n.unsigned_abs() > 8192)
                || channel.delay.unsigned_abs() > 16384
            {
                return Err("invalid FM channel".into());
            }
            for op in &mut channel.ops {
                op.load_registers(r)?;
                op.env.load(r)?;
            }
        }
        Ok(())
    }
}

impl Channel {
    registers!(dirty, pan, algorithm, feedback, history, delay);
}

impl Operator {
    registers!(phase, step, tuning);
}

impl Fm {
    pub(super) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::new()),
            wave: Wave::new(),
            lfo: Lfo::default(),
            high: 0,
            split_high: 0,
            split: [Pitch(0); 3],
            mode: 0,
            divider: 0,
            tick: 0,
            eg_2612: false,
        }
    }

    /// Data-port writes after the caller checks the address bank latch.
    pub(super) fn write(&mut self, upper: bool, addr: u8, value: u8) {
        if addr < 0x30 {
            if !upper {
                match addr {
                    0x22 => self.lfo.write(value),
                    // Changing mode alone doesn't invalidate cached increments.
                    0x27 => self.mode = value,
                    0x28 => {
                        let variant = self.eg_2612;
                        if let Some(ch) = self.channel(value & 4 != 0, value) {
                            ch.key(value, variant);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        // Both banks (including the missing voices) share one high latch.
        match addr {
            0xa4..=0xa6 => self.high = u16::from(value & 63) << 8,
            0xac..=0xae if !upper => self.split_high = u16::from(value & 63) << 8,
            0xa8..=0xaa if !upper => {
                self.split[usize::from(addr - 0xa8)] = Pitch(self.split_high | u16::from(value));
                self.channels[1].dirty = true;
            }
            _ => {
                let high = self.high;
                let variant = self.eg_2612;
                if let Some(ch) = self.channel(upper, addr) {
                    ch.write(addr, value, high, variant);
                }
            }
        }
    }

    fn channel(&mut self, upper: bool, selector: u8) -> Option<&mut Channel> {
        let n = usize::from(selector & 3);
        match n {
            1 | 2 => Some(&mut self.channels[2 * usize::from(upper) + n - 1]),
            _ => None,
        }
    }

    /// Call after rendering up to a timer-A overflow, even with IRQ masked.
    pub(super) fn timer_a_over(&mut self) {
        if self.mode & 0x80 != 0 {
            for op in &mut self.channels[1].ops {
                if !op.env.keyed {
                    op.key(true, self.eg_2612);
                    op.key(false, self.eg_2612);
                }
            }
        }
    }

    /// One 55,555 Hz stereo frame. Each channel is arithmetically halved
    /// *before* summing. Add ADPCM-A and (Delta-T >> 9) per side, then clamp
    /// the combined result to i16 (16-bit FM output has no final shift).
    pub(super) fn sample(&mut self) -> [i32; 2] {
        let (am, pm) = self.lfo.advance();
        // floor(65536 * 8_000_000 / 55_555 / 144) == 65536.
        self.divider += 1;
        if self.divider == 3 {
            self.divider = 0;
            self.tick = self.tick.wrapping_add(1);
        }
        // All pitch/rate refreshes precede any SSG release on this tick.
        let variant = self.eg_2612;
        let mut mix = [0; 2];
        for (i, ch) in self.channels.iter_mut().enumerate() {
            let mut pitches = [ch.pitch; 4];
            if i == 1 && self.mode & 0xc0 != 0 {
                pitches[..3].copy_from_slice(&[self.split[1], self.split[0], self.split[2]]);
            }
            if ch.dirty {
                ch.refresh(pitches, variant);
            }
            if self.divider == 0 {
                for op in &mut ch.ops {
                    op.env.advance(self.tick, &mut op.phase, &mut self.eg_2612);
                }
            }
            let sample = ch.render(&self.wave, am) >> 1;
            if ch.pan & 0x80 != 0 {
                mix[0] += sample;
            }
            if ch.pan & 0x40 != 0 {
                mix[1] += sample;
            }
            ch.advance(pitches, pm);
        }
        mix
    }
}

struct Channel {
    // Physical register order: operators 1, 3, 2, 4. Also the EG clock order.
    ops: [Operator; 4],
    pitch: Pitch,
    dirty: bool,
    pan: u8,
    algorithm: u8,
    feedback: u8,
    history: [i32; 2],
    delay: i32,
}

impl Channel {
    fn new() -> Self {
        Self {
            ops: std::array::from_fn(|_| Operator::default()),
            pitch: Pitch(0),
            dirty: true,
            pan: 0xc0,
            algorithm: 0,
            feedback: 0,
            history: [0; 2],
            delay: 0,
        }
    }

    fn write(&mut self, addr: u8, value: u8, high: u16, variant: bool) {
        let op = &mut self.ops[usize::from(addr >> 2 & 3)];
        match addr {
            0x30..=0x3f => {
                op.tuning = value;
                self.dirty = true;
            }
            0x40..=0x9f => self.dirty |= op.env.write(addr >> 4, value, variant),
            0xa0..=0xa2 => {
                self.pitch = Pitch(high | u16::from(value));
                self.dirty = true;
            }
            0xb0..=0xb2 => {
                self.feedback = value >> 3 & 7;
                self.algorithm = value & 7;
            }
            0xb4..=0xb6 => self.pan = value,
            _ => {}
        }
    }

    fn key(&mut self, mask: u8, variant: bool) {
        for (op, bit) in self.ops.iter_mut().zip([4, 6, 5, 7]) {
            op.key(mask & (1 << bit) != 0, variant);
        }
    }

    fn refresh(&mut self, pitches: [Pitch; 4], variant: bool) {
        for (op, pitch) in self.ops.iter_mut().zip(pitches) {
            let (step, code) = pitch.increment(op.tuning, 0);
            op.step = step;
            op.env.scale(code, variant);
        }
        self.dirty = false;
    }

    fn advance(&mut self, pitches: [Pitch; 4], pm: u8) {
        for (op, pitch) in self.ops.iter_mut().zip(pitches) {
            let offset = pitch.modulation(self.pan & 7, pm);
            let step = if offset == 0 {
                op.step
            } else {
                pitch.increment(op.tuning, offset).0
            };
            op.phase = op.phase.wrapping_add(step);
        }
    }

    fn render(&mut self, wave: &Wave, am: i32) -> i32 {
        let am = match self.pan >> 4 & 3 {
            0 => 0,
            1 => am >> 3,
            2 => am >> 1,
            _ => am,
        };
        let [first, third, second, last] = &self.ops;
        let [older, a] = self.history;
        let feedback = if self.feedback == 0 {
            0
        } else {
            (older + a) >> (10 - self.feedback)
        };
        self.history = [a, first.output(wave, am, feedback)];
        // The first operator always arrives one sample late. A second delay
        // sits on different edges and retains its value when disconnected.
        let d = self.delay;
        let b = second.output(
            wave,
            am,
            match self.algorithm {
                1 | 2 | 7 => 0,
                _ => a >> 1,
            },
        );
        let c = third.output(
            wave,
            am,
            match self.algorithm {
                0..=2 | 5 => d >> 1,
                _ => 0,
            },
        );
        self.delay = match self.algorithm {
            0 | 2 | 3 => b,
            1 => a + b,
            5 => a,
            _ => d,
        };
        let (carriers, modulation) = match self.algorithm {
            0 | 1 => (0, c),
            2 => (0, a + c),
            3 => (0, d + c),
            4 => (b, c),
            5 => (b + c, a),
            6 => (b + c, 0),
            _ => (a + b + c, 0),
        };
        carriers + last.output(wave, am, modulation >> 1)
    }
}

#[derive(Default)]
struct Operator {
    phase: u32,
    step: u32,
    tuning: u8,
    env: Envelope,
}

impl Operator {
    fn key(&mut self, on: bool, variant: bool) {
        if on && !self.env.keyed {
            self.phase = 0;
        }
        self.env.key(on, variant);
    }

    fn output(&self, wave: &Wave, am: i32, offset: i32) -> i32 {
        let attenuation = self.env.attenuation(am);
        if !(0..envelope::QUIET).contains(&attenuation) {
            return 0;
        }
        let pos = ((self.phase >> 16) as i32 + offset) as usize;
        wave.sample(pos, attenuation)
    }
}

/// Quarter-wave log attenuation and one octave of linear amplitudes. Only
/// initialization uses floating point; sign and octave are applied separately.
struct Wave {
    log_sine: [i32; 256],
    linear: [i32; 256],
}

impl Wave {
    fn new() -> Self {
        Self {
            log_sine: std::array::from_fn(|i| {
                let angle = (i as f64 + 0.5) * std::f64::consts::TAU / 1024.0;
                (-256.0 * angle.sin().log2()).round() as i32
            }),
            linear: std::array::from_fn(|i| {
                let gain = (-(i as f64 + 1.0) / 256.0).exp2();
                (2048.0 * gain).round() as i32 * 4
            }),
        }
    }

    fn sample(&self, pos: usize, attenuation: i32) -> i32 {
        let index = if pos & 256 == 0 { pos } else { !pos } & 255;
        let level = self.log_sine[index] + 4 * attenuation;
        let magnitude = self.linear[level as usize & 255] >> (level >> 8);
        if pos & 512 == 0 {
            magnitude
        } else {
            -magnitude
        }
    }
}
