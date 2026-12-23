//! Standard CPS-2 sound board: 8 MHz Z80, shared RAM and the QSound
//! processor. The Z80, timer and DSP each retain their own overshoot.

use super::{CYCLES, PAIRS, QSound};
use crate::z80::{Bus, Z80};

pub use crate::cps::CPS2_MAIN_CYCLES as MAIN_CYCLES;
const TICKS: u64 = 256; // 2.048 GHz BurnTimer ticks per 8 MHz T-state
const PERIOD: u64 = 2_048_000_000 / 252;

/// Sound side only. Both ROMs must already be in device address order.
pub struct SoundBoard<'a> {
    cpu: Z80,
    ports: Ports<'a>,
    next: u64,
    last_frame: u64,
}

impl<'a> SoundBoard<'a> {
    /// Start from the Z80 reset vector, with bank zero selected.
    ///
    /// # Errors
    /// The fixed 32 KiB program must be present.
    pub fn new(program: &'a [u8], samples: &'a [u8]) -> Result<Self, &'static str> {
        if program.len() < 0x8000 {
            return Err("missing fixed CPS-2 sound program");
        }
        let mut ports = Ports {
            rom: program,
            shared: [0; 4096],
            work: [0; 4096],
            command: [0; 2],
            bank: 0,
            dsp: QSound::new(samples),
            irq: false,
            origin: 0,
        };
        ports.select(0);
        Ok(Self {
            cpu: Z80::default(),
            ports,
            next: PERIOD,
            last_frame: 0,
        })
    }

    /// Reset between frames. QsndReset arms the retrigger timer while
    /// the previous frame's ZetTotalCycles is still visible, before
    /// ZetNewFrame clears the CPU count. DSP, bank, latches and RAM survive.
    pub fn reset(&mut self) {
        self.reset_cpu();
        self.ports.origin = self.cpu.ticks;
        self.next = self.cpu.ticks * TICKS + self.last_frame * TICKS + PERIOD;
    }

    /// A word write to the board reset port only pulses the CPU.
    pub(in crate::cps) fn reset_cpu(&mut self) {
        self.cpu.reset();
        self.ports.irq = false;
    }

    /// Active program counter.
    pub fn pc(&self) -> u16 {
        self.cpu.pc()
    }

    /// T-states executed in the current interval, including carried cycles.
    pub fn cycles(&self) -> u32 {
        (self.cpu.ticks - self.ports.origin) as u32
    }

    /// Mailbox and shared RAM, without running the CPU.
    pub fn shared(&self) -> &[u8; 4096] {
        &self.ports.shared
    }

    /// Private Z80 work RAM.
    pub fn work(&self) -> &[u8; 4096] {
        &self.ports.work
    }

    /// Main CPU shared RAM read; only the low data lane is wired.
    pub fn read(&mut self, main: u32, address: u32) -> u8 {
        if !(0x618000..=0x619fff).contains(&address) || address & 1 == 0 {
            return 0xff;
        }
        self.sync(main);
        self.ports.shared[(address as usize & 0x1fff) / 2]
    }

    /// The pinned build synchronizes writes on the trigger byte only.
    pub fn write(&mut self, main: u32, address: u32, value: u8) {
        if !(0x618000..=0x619fff).contains(&address) || address & 1 == 0 {
            return;
        }
        if address == 0x61801f {
            self.sync(main);
        }
        self.ports.shared[(address as usize & 0x1fff) / 2] = value;
    }

    /// Run to a frame-local 68000 timestamp, retiring whole instructions.
    /// Include instruction overshoot if the main access straddles frame end.
    pub fn sync(&mut self, main: u32) {
        let target =
            self.ports.origin + u64::from(main) * u64::from(CYCLES) / u64::from(MAIN_CYCLES);
        while self.cpu.ticks < target {
            let segment = target.min(self.next.div_ceil(TICKS));
            while self.cpu.ticks < segment {
                self.cpu.step(&mut self.ports);
            }
            if (self.cpu.ticks + 1) * TICKS > self.next {
                self.ports.irq = true;
                self.next += PERIOD;
            }
        }
    }

    /// Finish the sound interval and carry any excess cycles into the next.
    pub fn finish(&mut self) -> &[[i16; 2]; PAIRS] {
        self.finish_mix(false)
    }

    pub(in crate::cps) fn finish_mix(&mut self, boost: bool) -> &[[i16; 2]; PAIRS] {
        self.sync(MAIN_CYCLES);
        self.last_frame = u64::from(self.cycles());
        self.ports.origin += u64::from(CYCLES);
        let dsp = &mut self.ports.dsp;
        dsp.finish();
        if boost {
            for sample in dsp.output.iter_mut().flatten() {
                *sample = sample.saturating_mul(2);
            }
        }
        &dsp.output
    }
}

struct Ports<'a> {
    rom: &'a [u8],
    shared: [u8; 4096],
    work: [u8; 4096],
    command: [u8; 2],
    bank: usize,
    dsp: QSound<'a>,
    irq: bool,
    origin: u64,
}

impl Ports<'_> {
    fn select(&mut self, value: u8) {
        let offset = 0x8000 + usize::from(value & 15) * 0x4000;
        self.bank = if offset + 0x4000 <= self.rom.len() {
            offset
        } else {
            0
        };
    }
}

impl Bus for Ports<'_> {
    fn acknowledge_irq(&mut self) {
        self.irq = false;
    }

    fn fetch(&mut self, at: u64, address: u16) -> u8 {
        match address {
            0xd000..=0xefff => self.rom[usize::from(address - 0xd000)],
            _ => self.read(at, address),
        }
    }

    fn read(&mut self, at: u64, address: u16) -> u8 {
        let i = usize::from(address);
        match address {
            0..=0x7fff => self.rom[i],
            0x8000..=0xbfff => self.rom[self.bank + i - 0x8000],
            0xc000..=0xcfff => self.shared[i - 0xc000],
            0xd007 => self.dsp.status((at - self.origin) as u32),
            0xf000..=0xffff => self.work[i - 0xf000],
            _ => 0,
        }
    }

    fn write(&mut self, at: u64, address: u16, value: u8) {
        let i = usize::from(address);
        match address {
            0xc000..=0xcfff => self.shared[i - 0xc000] = value,
            0xd000..=0xd001 => self.command[i - 0xd000] = value,
            0xd002 => self.dsp.write(
                (at - self.origin) as u32,
                value,
                u16::from_be_bytes(self.command),
            ),
            0xd003 => self.select(value),
            0xf000..=0xffff => self.work[i - 0xf000] = value,
            _ => (),
        }
    }

    fn irq(&self) -> bool {
        self.irq
    }
    fn input(&mut self, _: u64, _: u16) -> u8 {
        0
    }
    fn output(&mut self, _: u64, _: u16, _: u8) {}
}

#[cfg(test)]
pub(in crate::cps) use tests::program as test_program;
#[cfg(test)]
mod tests;
