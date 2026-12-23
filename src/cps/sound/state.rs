//! Decode into detached devices. Only transfer ROM ownership on commit.
use super::{Deadline, Sound, Timers, Z80};
use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

impl Timers {
    registers!(selected, a, b, control, status);

    fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        for d in self.deadlines.iter().flatten() {
            w.write(&d.cycle)?;
            w.write(&d.fractional)?;
        }
        Ok(())
    }

    fn load(&mut self, r: &mut Reader<'_>, now: u64) -> Result<(), CoreError> {
        self.load_registers(r)?;
        if self.a > 1023 || self.status > 3 {
            return Err("invalid YM2151 timer registers".into());
        }
        for (i, d) in self.deadlines.iter_mut().enumerate() {
            if self.control & (1 << i) == 0 {
                continue;
            }
            let cycle = r.read()?;
            // A period change does not shorten the currently running interval.
            let clocks = if i == 0 { 1024 * 64 } else { 256 * 1024 };
            let max = clocks * 4_000_000u64 / 3_579_540;
            if cycle <= now || cycle > now + max {
                return Err("invalid YM2151 deadline".into());
            }
            *d = Some(Deadline {
                cycle,
                fractional: r.read()?,
            });
        }
        Ok(())
    }
}

impl Sound {
    pub(in crate::cps) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&self.cpu)?;
        w.bytes(&self.bus.ram)?;
        w.write(&(self.bus.bank as u32))?;
        w.write(&self.bus.fade)?;
        w.write(&self.bus.command.is_some())?;
        if let Some((at, code)) = self.bus.command {
            w.write(&at)?;
            w.write(&code)?;
        }
        self.bus.timers.save(w)?;
        self.bus.oki.save(w)?;
        self.bus.fm.save(w)
    }

    pub(in crate::cps) fn decode(
        &self,
        r: &mut Reader<'_>,
        start: u64,
        main: u64,
    ) -> Result<Self, CoreError> {
        let cpu = r.read::<Z80>()?;
        let sound_start = start * 2 / 5;
        if !(main * 2 / 5..=sound_start + 4 * 65536 + 512).contains(&cpu.ticks)
            || (start == 0 && cpu.ticks != 0)
        {
            return Err("invalid CPS-1 sound clock".into());
        }
        let mut next = Self::new(Default::default());
        next.cpu = cpu;
        let bus = &mut next.bus;
        r.bytes_into(&mut bus.ram)?;
        bus.bank = r.read::<u32>()? as usize;
        if bus.bank != 0
            && (bus.bank < 0x8000
                || !bus.bank.is_multiple_of(0x4000)
                || bus.bank > 0x44000
                || bus.bank + 0x4000 > self.bus.rom.len().max(0xc000))
        {
            return Err("invalid CPS-1 sound bank".into());
        }
        bus.fade = r.read()?;
        if r.read::<bool>()? {
            let at = r.read()?;
            if at > main {
                return Err("invalid CPS-1 command time".into());
            }
            bus.command = Some((at, r.read()?));
        }
        bus.timers.load(r, next.cpu.ticks)?;
        bus.oki.load(r, &self.bus.oki)?;
        bus.fm.load(r, sound_start)?;
        Ok(next)
    }

    pub(in crate::cps) fn install(&mut self, mut next: Self) {
        std::mem::swap(&mut self.bus.rom, &mut next.bus.rom);
        self.bus.oki.swap_rom(&mut next.bus.oki);
        *self = next;
    }
}
