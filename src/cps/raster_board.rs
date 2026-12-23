//! CPS-2 hardware diagnostic for ordinary, linear 68000 test programs.
//! This is not a parent-game loader. See docs/reference.md for provenance.

use super::{
    CPS2_MAIN_CYCLES as CYCLES,
    cps2::{Controller, Display, Event, Graphics, Ports, graphics},
    eeprom::Eeprom,
    qsound::{self, SoundBoard, SoundRoms, roms},
};
use crate::{
    m68k::{Bus, M68k},
    media::Archive,
};

#[cfg(test)]
mod tests;

/// Immutable graphics and sound devices for a generated diagnostic program.
/// The layout ID identifies only these regions, not a game revision.
pub struct Media {
    graphics: Graphics,
    sound: SoundRoms,
}

impl Media {
    /// Read graphics, Z80 and sample chips from one ZIP. Other members are ignored.
    ///
    /// # Errors
    /// Rejects unknown, incomplete, ambiguous, corrupt or mismatched device regions.
    pub fn load(parent: &[u8]) -> Result<Self, String> {
        Self::load_from(parent, graphics::LAYOUTS, roms::AUDIO)
    }

    fn load_from(
        parent: &[u8],
        video: &[graphics::Layout],
        audio: &[roms::Layout],
    ) -> Result<Self, String> {
        let mut archive = Archive::open(parent)?;
        let sound = SoundRoms::load_from(&mut archive, audio)?;
        let graphics = Graphics::load_from(&mut archive, video)?;
        if graphics.id() != sound.id() {
            return Err("mismatched CPS-2 graphics and sound layouts".into());
        }
        Ok(Self { graphics, sound })
    }

    /// Short name common to both device layouts.
    pub fn id(&self) -> &'static str {
        self.graphics.id()
    }

    /// Attach a generated diagnostic program in native words and a raw EEPROM.
    /// Each board shares only the immutable media and program.
    ///
    /// # Errors
    /// Returns the same startup errors as [`Board::new`].
    pub fn power_on<'a>(
        &'a self,
        program: &'a [u16],
        image: [u8; 128],
    ) -> Result<Board<'a>, &'static str> {
        Board::with_sound(program, self.graphics.pens(), self.sound.power_on()?, image)
    }
}

/// Active-high cabinet lines sampled once per interval, after direction filtering.
#[derive(Clone, Copy, Default)]
pub struct Cabinet {
    /// Right, left, down, up and fire 1–3 (low bit first).
    pub players: [u8; 2],
    /// Additional player or kick harness, wired to port 0x11.
    pub auxiliary: u8,
    /// Starts on bits 0–2, credits on bits 4–6. On a six-button
    /// harness bit 6 is the second player's strong kick instead.
    pub system: u8,
    /// Diagnostic and service on bits 1 and 2.
    pub service: u8,
}

/// Observations after a complete display interval.
pub struct Output<'a> {
    /// Next main CPU program counter.
    pub pc: u32,
    /// Main CPU frame cycles including carry.
    pub cycles: u32,
    /// Current CPU-facing object RAM bank.
    pub object_bank: usize,
    /// 384 by 224 XRGB8888 pixels.
    pub screen: &'a [u32],
    /// Interleaved left and right samples at 48 kHz.
    pub stereo: &'a [[i16; 2]; qsound::PAIRS],
}

/// Independent diagnostic board. The test ROMs are immutable; all writable
/// state and the two processor clocks belong to this instance.
pub struct Board<'a> {
    cpu: M68k,
    video: Controller,
    display: Display,
    pens: &'a [u8],
    main: Main<'a>,
}

struct Main<'a> {
    program: &'a [u16],
    work: Vec<u8>,
    extra: Vec<u8>,
    latch: u8,
    irq: u8,
    input: Cabinet,
    eeprom: Eeprom,
    sound: SoundBoard<'a>,
    start: u64,
}

impl<'a> Board<'a> {
    /// Power on from a generated program in native words, decoded pen
    /// numbers, linear Z80 bytes, device-order samples and raw EEPROM.
    ///
    /// # Errors
    /// Requires reset vectors, an even in-ROM entry, complete 16x16
    /// graphics tiles, and the fixed Z80 bank.
    pub fn new(
        program: &'a [u16],
        pens: &'a [u8],
        z80: &'a [u8],
        samples: &'a [u8],
        image: [u8; 128],
    ) -> Result<Self, &'static str> {
        Self::with_sound(program, pens, SoundBoard::new(z80, samples)?, image)
    }

    fn with_sound(
        program: &'a [u16],
        pens: &'a [u8],
        sound: SoundBoard<'a>,
        image: [u8; 128],
    ) -> Result<Self, &'static str> {
        if !(4..=0x200000).contains(&program.len()) {
            return Err("invalid CPS-2 diagnostic program length");
        }
        let pc = (usize::from(program[2]) << 16) | usize::from(program[3]);
        if pc & 1 != 0 || pc >= program.len() * 2 {
            return Err("invalid CPS-2 diagnostic reset vector");
        }
        if pens.is_empty()
            || !pens.len().is_multiple_of(256)
            || pens.len() > 0x4000000
            || pens.iter().any(|&p| p > 15)
        {
            return Err("invalid CPS-2 graphics region");
        }
        let main = Main {
            program,
            work: vec![0; 65536],
            extra: vec![0; 0x4000],
            latch: 0,
            irq: 0,
            input: Cabinet::default(),
            eeprom: Eeprom::power_on(image),
            sound,
            start: 0,
        };
        let mut board = Self {
            cpu: M68k::default(),
            video: Controller::default(),
            display: Display::default(),
            pens,
            main,
        };
        board.reset();
        Ok(board)
    }

    /// Reset before the next interval. Memory, object latch and DSP survive.
    pub fn reset(&mut self) {
        self.video.reset();
        self.main.irq = 0;
        self.main.eeprom.reset();
        self.main.sound.reset();
        self.cpu.ticks = self.main.start;
        self.cpu.reset(&mut MainBus {
            main: &mut self.main,
            video: self.video.ports(),
        });
    }

    /// Main work RAM in oracle byte order.
    pub fn system_ram(&self) -> &[u8] {
        &self.main.work
    }

    /// Configuration store, distinct from work RAM.
    pub fn configuration(&self) -> &[u8; 128] {
        self.main.eeprom.image()
    }

    /// Sound-side checkpoints and mailbox contents.
    pub fn sound(&self) -> &SoundBoard<'a> {
        &self.main.sound
    }

    /// Run from blank through the visible raster and finish both outputs.
    /// No host input polling or reference execution occurs here.
    ///
    /// # Errors
    /// Rejects clock exhaustion, stalled CPU dispatch or an invalid raster.
    pub fn advance(&mut self, input: Cabinet) -> Result<Output<'_>, &'static str> {
        let cpu = &mut self.cpu;
        let main = &mut self.main;
        let start = main.start;
        if start > i64::MAX as u64 {
            return Err("CPS-2 diagnostic clock exhausted");
        }
        main.input = input;
        let mut stalled = false;
        let frame = self.video.run_frame(|event, video| {
            if stalled {
                return;
            }
            match event {
                Event::Interrupt(level) => main.irq = level,
                Event::RunTo(end) => {
                    let end = start + u64::from(end);
                    let mut bus = MainBus { main, video };
                    while cpu.ticks < end {
                        let before = cpu.ticks;
                        cpu.step_in_slice(&mut bus, end);
                        if cpu.ticks == before {
                            stalled = true;
                            break;
                        }
                    }
                }
            }
        });
        if stalled {
            return Err("CPS-2 CPU stalled");
        }
        let screen = self.display.compose(self.pens, &frame)?;
        main.start += u64::from(CYCLES);
        // Initial 2× routes are replaced by the default volume on frame five.
        let stereo = main.sound.finish_mix(start < 4 * u64::from(CYCLES));
        Ok(Output {
            pc: cpu.pc(),
            cycles: (cpu.ticks - start) as u32,
            object_bank: self.video.object_bank(),
            screen,
            stereo,
        })
    }
}

struct MainBus<'b, 'a> {
    main: &'b mut Main<'a>,
    video: &'b mut Ports,
}

impl Bus for MainBus<'_, '_> {
    fn irq(&self) -> u8 {
        self.main.irq
    }
    fn acknowledge(&mut self, _level: u8) {
        self.main.irq = 0;
    }

    fn read8(&mut self, at: u64, addr: u32) -> u8 {
        let a = addr & 0xffffff;
        let i = a as usize;
        let m = &mut self.main;
        let now = (at - m.start) as u32;
        match a {
            0..=0x3fffff => m
                .program
                .get(i / 2)
                .map_or(0, |word| word.to_be_bytes()[i & 1]),
            0x618000..=0x619fff => m.sound.read(now, a),
            0x660000..=0x663fff => m.extra[(i & 0x3fff) ^ 1],
            0x664001 => m.latch,
            0xff0000..=0xffffff => m.work[(i & 0xffff) ^ 1],
            _ => self.video.read(a, now).unwrap_or_else(|| {
                if !(0x800000..=0x807fff).contains(&a) {
                    return 0;
                }
                match i & 511 {
                    0 | 1 => !(m.input.players[(i & 1) ^ 1] & 0x7f),
                    0x11 => !m.input.auxiliary,
                    0x20 => !m.input.system,
                    0x21 => (!m.input.service & 0xfe) | m.eeprom.read(),
                    // Default digital volume (39), without service adjustments.
                    0x30 => 0xe0,
                    0x31 => 0x21,
                    _ => 0xff,
                }
            }),
        }
    }

    fn read16(&mut self, at: u64, addr: u32) -> u16 {
        let a = addr & 0xffffff;
        if a & 1 == 0
            && let Some(&word) = self.main.program.get(a as usize / 2)
        {
            return word;
        }
        u16::from_be_bytes([self.read8(at, a), self.read8(at, a + 1)])
    }

    fn write8(&mut self, at: u64, addr: u32, value: u8) {
        let a = addr & 0xffffff;
        let i = a as usize;
        let m = &mut self.main;
        match a {
            0x618000..=0x619fff => m.sound.write((at - m.start) as u32, a, value),
            0x660000..=0x663fff => m.extra[(i & 0x3fff) ^ 1] = value,
            0x664001 => m.latch = value,
            0xff0000..=0xffffff => m.work[(i & 0xffff) ^ 1] = value,
            0x800000..=0x807fff if i & 511 == 0x40 => m.eeprom.write(value),
            _ => {
                self.video.write(a, value);
            }
        }
    }

    fn write16(&mut self, at: u64, addr: u32, value: u16) {
        let a = addr & 0xffffff;
        if a == 0x804040 && value & 8 == 0 {
            self.main.sound.reset_cpu();
        }
        let [high, low] = value.to_be_bytes();
        self.write8(at, a, high);
        self.write8(at, a + 1, low);
    }
}
