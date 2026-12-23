//! Frame-boundary synthesis state. The delivered PCM block is not history.
use super::{Channel, Chip, HISTORY, Stream};
use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

impl Chip {
    registers!(tick, divider, csm);
}

impl Channel {
    registers!(control, code, fraction, sensitivity, history, delay);
}

impl Stream {
    pub fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&(self.phase as u16))?;
        w.write(&(self.samples.len() as u16))?;
        for pair in &self.samples {
            w.write(pair)?;
        }
        self.chip.save_registers(w)?;
        self.chip.modulation.save(w)?;
        for ch in &self.chip.channels {
            ch.save_registers(w)?;
            for op in &ch.ops {
                op.save(w)?;
            }
        }
        Ok(())
    }

    pub fn load(&mut self, r: &mut Reader<'_>, start: u64) -> Result<(), CoreError> {
        self.start = start;
        self.phase = usize::from(r.read::<u16>()?);
        let count = usize::from(r.read::<u16>()?);
        // Include enough lookahead for a Z80 dispatch with repeated prefixes.
        if !(HISTORY..=4096).contains(&count) {
            return Err("invalid OPM interpolation history".into());
        }
        self.samples.resize(count, [0; 2]);
        for pair in &mut self.samples {
            *pair = r.read()?;
        }
        self.chip.load_registers(r)?;
        if self.chip.divider >= 3 || self.chip.csm > 2 {
            return Err("invalid OPM envelope clock".into());
        }
        self.chip.modulation.load(r)?;
        for ch in &mut self.chip.channels {
            ch.load_registers(r)?;
            if ch.code > 127
                || ch.fraction > 63
                || ch.delay.unsigned_abs() > 16384
                || ch.history.iter().any(|v| v.unsigned_abs() > 8192)
            {
                return Err("invalid OPM channel".into());
            }
            for op in &mut ch.ops {
                op.load(r)?;
            }
            ch.tune();
        }
        Ok(())
    }
}
