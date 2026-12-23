//! CPS-1 non-raster main board. See docs/reference.md for the FBNeo sources.

use super::{ProgramBus, catalog::Harness, sound::Sound, video::Video};
use crate::m68k::{Bus, M68k};

// CpsInit truncates once per frame rather than accumulating fractional cycles.
const FRAME: u64 = 10_000_000 * 100 / 5963;

/// Active-high cabinet lines after opposing-direction filtering.
#[derive(Default, Clone, Copy)]
pub struct Inputs {
    /// Right, left, down, up, fire 1–3 (low bit first) for P1 and P2.
    pub players: [u8; 2],
    /// Fire 4–6 for P1 and P2, if the extra harness is present.
    pub kicks: [u8; 2],
    /// P1 and P2 coin in bits 0 and 1, starts in bits 4 and 5.
    pub buttons: u8,
}

/// Observations after the final processor slice, before the next vblank.
#[derive(Debug, PartialEq, Eq)]
pub struct Boundary {
    /// Absolute main CPU clock, including instruction overshoot.
    pub cycles: u64,
    /// Next program counter.
    pub pc: u32,
    /// Most recent sound code and its dispatch clock, if any.
    pub command: Option<(u64, u8)>,
    /// Absolute Z80 clock, with instruction carry.
    pub sound_cycles: u64,
    /// Next Z80 program counter.
    pub sound_pc: u16,
    /// Active ADPCM channels at the end of this frame.
    pub sample_status: u8,
}

/// Cold boot of the standard 10 MHz CPS-1 main board.
pub struct Boot {
    cpu: M68k,
    bus: MainBus,
    start: u64,
    last_axis: [u8; 2],
}

impl Boot {
    /// Fetch reset vectors from the assembled parent program.
    pub fn new(mut program: ProgramBus) -> Self {
        let mut bus = MainBus {
            sound: Sound::new(std::mem::take(&mut program.audio)),
            program,
            ram: vec![0; 0x10000],
            video: Video::default(),
            input: Inputs::default(),
            vblank: false,
        };
        let mut cpu = M68k::default();
        cpu.reset(&mut bus);
        Self {
            cpu,
            bus,
            start: 0,
            last_axis: [0; 2],
        }
    }

    /// True for a portrait monitor. The screen buffer itself is unrotated.
    pub fn is_vertical(&self) -> bool {
        self.bus.program.wiring.vertical
    }

    pub(crate) fn set(&self) -> &'static str {
        self.bus.program.set
    }

    pub(crate) fn save(
        &self,
        w: &mut retroflux_state::Writer<'_>,
    ) -> Result<(), retroflux_sdk::CoreError> {
        w.write(&self.start)?;
        w.write(&self.cpu)?;
        w.bytes(&self.bus.ram)?;
        self.bus.video.save(w)?;
        self.bus.sound.save(w)?;
        if matches!(self.bus.program.wiring.harness, Harness::TwoFourWay) {
            w.write(&self.last_axis)?;
        }
        Ok(())
    }

    pub(crate) fn restore(
        &mut self,
        mut r: retroflux_state::Reader<'_>,
        size: usize,
        already_presenting: bool,
    ) -> Result<(), retroflux_sdk::CoreError> {
        let start = r.read::<u64>()?;
        let cpu = r.read::<M68k>()?;
        if !start.is_multiple_of(FRAME)
            || start > i64::MAX as u64 - FRAME
            || !(start..=start + 512).contains(&cpu.ticks)
            || (start == 0 && (already_presenting || cpu.ticks != 0))
        {
            return Err("invalid CPS-1 frame boundary".into());
        }
        let ram = r.bytes(self.bus.ram.len())?;
        let video = Video::load(&mut r)?;
        let sound = self.bus.sound.decode(&mut r, start, cpu.ticks)?;
        let mut last_axis = [0; 2];
        if matches!(self.bus.program.wiring.harness, Harness::TwoFourWay) {
            last_axis = r.read::<[u8; 2]>()?;
            // Direct board callers can drive both contacts on one axis.
            if last_axis.iter().any(|&d| !matches!(d, 0..=3 | 4 | 8 | 12)) {
                return Err("invalid CPS-1 stick history".into());
            }
        }
        if r.bytes(size - r.position())?.iter().any(|&v| v != 0) {
            return Err("nonzero CPS-1 snapshot padding".into());
        }
        r.finish()?;

        // All fallible operations precede installation. The next interval
        // supplies fresh input and asserts vblank before dispatch.
        self.start = start;
        self.last_axis = last_axis;
        self.cpu = cpu;
        self.bus.ram.copy_from_slice(ram);
        self.bus.video = video;
        self.bus.sound.install(sound);
        Ok(())
    }

    pub(crate) fn kick_harness(&self) -> bool {
        matches!(self.bus.program.wiring.harness, Harness::Six(_))
    }

    /// CPS-1 driver reset, not another power-on. Keep work RAM, sound
    /// devices and sound CPU overshoot. Only the main CPU loses its carry.
    ///
    /// # Errors
    /// Returns the same errors as [Self::advance] for the hidden interval.
    pub fn reset(&mut self) -> Result<(), String> {
        self.cpu.ticks = self.start;
        self.cpu.reset(&mut self.bus);
        self.bus.sound.reset_cpu();
        self.advance(Inputs::default())?;
        Ok(())
    }

    /// CpsRamFF in the same low-byte-first order exposed by the oracle.
    pub fn system_ram(&self) -> &[u8] {
        &self.bus.ram
    }

    /// Current 384 × 224 RGB display in XRGB8888 order.
    pub fn screen(&self) -> &[u32] {
        &self.bus.video.screen
    }

    /// Final stereo mix, 805 signed sample pairs per display period.
    pub fn audio(&self) -> &[[i16; 2]] {
        &self.bus.sound.stereo
    }

    /// Mono OKI contribution, before the stereo FM mix.
    pub fn adpcm(&self) -> &[i16] {
        self.bus.sound.samples()
    }

    /// Assert the level-2 vblank line and run one display period.
    ///
    /// # Errors
    /// Returns an error on clock exhaustion or a stalled processor.
    pub fn advance(&mut self, mut input: Inputs) -> Result<Boundary, String> {
        if self.start > i64::MAX as u64 {
            return Err("CPS-1 clock exhausted".into());
        }
        // Default four-way gate: remove the last single axis from diagonals
        // without updating history until a non-diagonal input arrives.
        if matches!(self.bus.program.wiring.harness, Harness::TwoFourWay) {
            for (player, last) in input.players.iter_mut().zip(&mut self.last_axis) {
                if *player & 3 != 0 && *player & 12 != 0 {
                    *player ^= *last;
                } else {
                    *last = *player & 15;
                }
            }
        }
        self.bus.input = input;
        self.bus.vblank = true;
        for quarter in 1..=4 {
            let end = self.start + FRAME * quarter / 4;
            while self.cpu.ticks < end {
                let before = self.cpu.ticks;
                self.cpu.step_in_slice(&mut self.bus, end);
                if self.cpu.ticks == before {
                    return Err(format!("CPS-1 CPU stalled at {:06x}", self.cpu.pc()));
                }
            }
        }
        self.bus
            .video
            .draw(&self.bus.program, self.start / FRAME + 1);
        self.start += FRAME;
        self.bus.sound.finish(self.cpu.ticks, self.start);
        Ok(Boundary {
            cycles: self.cpu.ticks,
            pc: self.cpu.pc(),
            command: self.bus.sound.command(),
            sound_cycles: self.bus.sound.cycles(),
            sound_pc: self.bus.sound.pc(),
            sample_status: self.bus.sound.status(),
        })
    }
}

struct MainBus {
    program: ProgramBus,
    ram: Vec<u8>,
    video: Video,
    input: Inputs,
    sound: Sound,
    vblank: bool,
}

impl MainBus {
    fn port(&self, port: u16) -> u8 {
        let wiring = self.program.wiring;
        let input = self.input;
        match port {
            0 | 1 => {
                let mask = match wiring.harness {
                    Harness::Two | Harness::TwoFourWay => 0x3f,
                    Harness::Three | Harness::Six(_) => 0x7f,
                };
                !(input.players[(port ^ 1) as usize] & mask)
            }
            0x018 => !(input.buttons & 0x33),
            0x01c => !wiring.dip_b,
            0x01e => !wiring.dip_c,
            p if matches!(wiring.harness, Harness::Six(addr) if p == addr) => {
                !(input.kicks[0] & 7 | (input.kicks[1] & 7) << 4)
            }
            p if p & !1 == wiring.chip.id_port => {
                wiring.chip.board_id.to_be_bytes()[p as usize & 1]
            }
            _ => 0xff,
        }
    }
}

impl Bus for MainBus {
    fn irq(&self) -> u8 {
        if self.vblank { 2 } else { 0 }
    }

    fn acknowledge(&mut self, _level: u8) {
        self.vblank = false;
    }

    fn read8(&mut self, _at: u64, addr: u32) -> u8 {
        let a = addr & 0xffffff;
        match a {
            0x800000..=0x807fff => self.port((a & 0x1ff) as u16),
            0x900000..=0x92ffff => self.video.ram[(a - 0x900000) as usize ^ 1],
            0xf1c000..=0xf1c006 => 0xff,
            0xff0000..=0xffffff => self.ram[(a & 0xffff) as usize ^ 1],
            _ => self.program.read_byte(a).unwrap_or(0),
        }
    }

    fn read16(&mut self, at: u64, addr: u32) -> u16 {
        let a = addr & 0xffffff;
        if let Some(value) = self.program.read_word(a) {
            return value;
        }
        u16::from_be_bytes([self.read8(at, a), self.read8(at, a + 1)])
    }

    fn write8(&mut self, at: u64, addr: u32, value: u8) {
        let a = addr & 0xffffff;
        match a {
            0x800000..=0x807fff => match a & 0x1ff {
                0x181 => self.sound.latch(at, value),
                0x189 => self.sound.set_fade(at, value),
                0x100..=0x1ff => {
                    self.video
                        .write(self.program.wiring.chip, (a & 0xff) as usize, value)
                }
                _ => {}
            },
            0x900000..=0x92ffff => self.video.ram[(a - 0x900000) as usize ^ 1] = value,
            0xff0000..=0xffffff => self.ram[(a & 0xffff) as usize ^ 1] = value,
            _ => {}
        }
    }

    fn write16(&mut self, at: u64, addr: u32, value: u16) {
        let [high, low] = value.to_be_bytes();
        self.write8(at, addr, high);
        self.write8(at, addr.wrapping_add(1), low);
    }
}

#[cfg(test)]
pub(crate) use tests::machine as test_board;
#[cfg(test)]
mod tests;
