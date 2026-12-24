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
mod operator;
mod pitch;
#[cfg(test)]
mod tests;

use envelope::Envelope;
use operator::Wave;
use pitch::{Lfo, Pitch};

#[derive(Clone)]
pub(super) struct Fm {
    channels: [Channel; 4],
    wave: std::sync::Arc<Wave>,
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
            channel.modulation = None;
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
            wave: std::sync::Arc::new(Wave::new()),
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

    pub(super) fn reset(&mut self) {
        // YM2610ResetChip resets the EG and rewrites operator registers,
        // not key latches, phase, feedback/MEM, chip type or LFO state.
        self.mode = 0;
        self.divider = 0;
        self.tick = 0;
        for ch in &mut self.channels {
            for op in &mut ch.ops {
                op.env.reset();
            }
        }
        // Descending order clears the shared high latches before low writes.
        for addr in (0x30..=0xb6).rev() {
            let value = if addr >= 0xb4 { 0xc0 } else { 0 };
            self.write(false, addr, value);
            self.write(true, addr, value);
        }
    }

    /// Data-port writes after the caller checks the address bank latch.
    pub(super) fn write(&mut self, upper: bool, addr: u8, value: u8) {
        if addr < 0x30 {
            if !upper {
                match addr {
                    0x22 => self.lfo.write(value),
                    // Split mode changes vibrato pitches immediately but leaves
                    // the unmodulated increments and key scaling latched.
                    0x27 => {
                        self.mode = value;
                        self.channels[1].modulation = None;
                    }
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
    // Between register writes channels are independent unless SSG release
    // can change the shared envelope variant. Keep modulated runs scalar.
    pub(super) fn render(&mut self, out: &mut [[i32; 2]]) {
        if out.len() < 12
            || self.lfo.running()
            || self
                .channels
                .iter()
                .any(|ch| ch.ops.iter().any(|op| op.env.ssg()))
        {
            for s in out {
                *s = self.sample();
            }
            return;
        }
        out.fill([0; 2]);
        for (i, ch) in self.channels.iter_mut().enumerate() {
            if ch.dirty || ch.modulation != Some(0) {
                let split = i == 1 && self.mode & 0xc0 != 0;
                ch.update_steps(0, split.then_some(self.split), self.eg_2612);
            }
            let mut tick = self.tick;
            if ch.history == [0; 2] && ch.delay == 0 && ch.ops.iter().all(|op| op.env.dormant()) {
                // TL still latches on the first envelope clock in this run.
                for (op, step) in ch.ops.iter_mut().zip(ch.steps) {
                    op.env
                        .advance(tick.wrapping_add(1), &mut op.phase, &mut self.eg_2612);
                    op.phase = op.phase.wrapping_add(step.wrapping_mul(out.len() as u32));
                }
                continue;
            }
            let mut divider = self.divider;
            for s in &mut *out {
                divider += 1;
                if divider == 3 {
                    divider = 0;
                    tick = tick.wrapping_add(1);
                    for op in &mut ch.ops {
                        op.env.advance(tick, &mut op.phase, &mut self.eg_2612);
                    }
                }
                let sample = ch.render(&self.wave, 0) >> 1;
                if ch.pan & 0x80 != 0 {
                    s[0] += sample;
                }
                if ch.pan & 0x40 != 0 {
                    s[1] += sample;
                }
                for (op, step) in ch.ops.iter_mut().zip(ch.steps) {
                    op.phase = op.phase.wrapping_add(step);
                }
            }
        }
        let clocks = usize::from(self.divider) + out.len();
        self.tick = self.tick.wrapping_add((clocks / 3) as u32);
        self.divider = (clocks % 3) as u8;
    }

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
            let pm = if ch.pan & 7 == 0 { 0 } else { pm };
            if ch.dirty || ch.modulation != Some(pm) {
                let split = i == 1 && self.mode & 0xc0 != 0;
                ch.update_steps(pm, split.then_some(self.split), variant);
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
            for (op, step) in ch.ops.iter_mut().zip(ch.steps) {
                op.phase = op.phase.wrapping_add(step);
            }
        }
        mix
    }
}

#[derive(Clone)]
struct Channel {
    // Physical register order: operators 1, 3, 2, 4. Also the EG clock order.
    ops: [Operator; 4],
    pitch: Pitch,
    // Derived only. The serialized op.step is the unmodulated increment,
    // which can outlive a split-mode change until the next dirty refresh.
    modulation: Option<u8>,
    steps: [u32; 4],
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
            modulation: None,
            steps: [0; 4],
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
            0xb4..=0xb6 => {
                self.pan = value;
                self.modulation = None;
            }
            _ => {}
        }
    }

    fn key(&mut self, mask: u8, variant: bool) {
        for (op, bit) in self.ops.iter_mut().zip([4, 6, 5, 7]) {
            op.key(mask & (1 << bit) != 0, variant);
        }
    }

    fn update_steps(&mut self, pm: u8, split: Option<[Pitch; 3]>, variant: bool) {
        let pitches = match split {
            Some([a, b, c]) => [b, a, c, self.pitch],
            None => [self.pitch; 4],
        };
        for ((op, step), pitch) in self.ops.iter_mut().zip(&mut self.steps).zip(pitches) {
            if self.dirty {
                let (base, code) = pitch.increment(op.tuning, 0);
                op.step = base;
                op.env.scale(code, variant);
            }
            let offset = pitch.modulation(self.pan & 7, pm);
            *step = if offset == 0 {
                op.step
            } else {
                pitch.increment(op.tuning, offset).0
            };
        }
        self.dirty = false;
        self.modulation = Some(pm);
    }

    fn render(&mut self, wave: &Wave, am: i32) -> i32 {
        let am = match self.pan >> 4 & 3 {
            0 => 0,
            1 => am >> 3,
            2 => am >> 1,
            _ => am,
        };
        operator::route(
            self.algorithm,
            self.feedback,
            &mut self.history,
            &mut self.delay,
            |slot, offset| self.ops[slot].output(wave, am, offset),
        )
    }
}

#[derive(Clone, Default)]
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
