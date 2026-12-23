//! Frame boundaries only. Outputs and decoded PROMs are not volatile state.
use super::{Boot, Cabinet, FLIP, FRAME, Sound, TILE, Z80};
use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

impl Boot {
    /// Save the board payload after the host's set and version header.
    ///
    /// # Errors
    /// Returns a state error if the destination is too short.
    pub fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        let b = &self.board;
        w.write(&self.start)?;
        w.write(&self.cpu)?;
        w.write(&[self.just_reset, b.irq_enabled, b.held])?;
        w.write(&[b.watchdog, b.vector])?;
        w.write(&b.cabinet.previous)?;
        w.write(&b.cabinet.lines)?;
        w.bytes(&b.ram)?;
        b.sound.save(w)
    }

    /// Restore atomically, including verification of the host buffer tail.
    ///
    /// # Errors
    /// Rejects invalid device values, timing, lengths or nonzero padding.
    pub fn restore(
        &mut self,
        mut r: Reader<'_>,
        size: usize,
        already_presenting: bool,
    ) -> Result<(), CoreError> {
        let start = r.read::<u64>()?;
        let cpu = r.read::<Z80>()?;
        let [just_reset, irq_enabled, held] = r.read()?;
        let [watchdog, vector] = r.read()?;
        if !start.is_multiple_of(FRAME)
            || start > i64::MAX as u64 - FRAME
            || !(start..=start + 512).contains(&cpu.ticks)
            || (start == 0 && (already_presenting || cpu != Z80::default()))
            || (just_reset && start != 0)
            || watchdog >= 60
        {
            return Err("invalid Namco frame boundary".into());
        }
        let cabinet = Cabinet {
            previous: r.read()?,
            lines: r.read()?,
        };
        let unused = match self.board.wiring.panel {
            super::Panel::Maze => [0x10, 0x90],
            super::Panel::Fire => [0, 0],
        };
        for (i, mask) in unused.into_iter().enumerate() {
            let raw = cabinet.previous[i];
            let lines = cabinet.lines[i];
            // A single axis has no history dependence; opposite contacts
            // cancel. A diagonal may select either contact or neither.
            let valid_direction = match raw & 15 {
                6 | 9 => lines & 15 == 0,
                0 | 1 | 2 | 4 | 8 => lines == raw,
                _ => (lines & 15).count_ones() <= 1,
            };
            if raw & mask != 0 || lines & !raw != 0 || (raw ^ lines) & 0xf0 != 0 || !valid_direction
            {
                return Err("invalid Namco cabinet history".into());
            }
        }
        let ram = r.bytes(self.board.ram.len())?;
        if ram[FLIP] > 1
            || ram[..0x400]
                .iter()
                .chain(&ram[0x800..0x1000])
                .chain(&ram[TILE + 0x400..FLIP])
                .any(|&n| n != 0)
        {
            return Err("invalid Namco RAM layout".into());
        }
        let (enabled, voices) = Sound::decode(&mut r)?;
        if matches!(self.board.wiring.map, super::Map::Daughter) && !enabled {
            return Err("disconnected Namco sound gate cannot mute".into());
        }
        let remaining = size.checked_sub(r.position()).ok_or("short Namco state")?;
        if r.bytes(remaining)?.iter().any(|&n| n != 0) {
            return Err("nonzero Namco snapshot padding".into());
        }
        r.finish()?;
        self.just_reset = just_reset;
        self.start = start;
        self.cpu = cpu;
        let b = &mut self.board;
        b.irq_enabled = irq_enabled;
        b.held = held;
        b.watchdog = watchdog;
        b.vector = vector;
        b.cabinet = cabinet;
        b.ram.copy_from_slice(ram);
        b.sound.enabled = enabled;
        b.sound.voices = voices;
        b.sound.begin(self.cpu.ticks);
        if start == 0 {
            self.video.screen.fill(0);
        } else {
            self.video.render(ram);
        }
        Ok(())
    }
}
