//! Original unbanked Namco maze board, unrotated 288 × 224 raster.
//!
//! Source-guided Rust port of libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab
//! `src/burn/drv/pre90s/d_pacman.cpp` (based on MAME by Nicola Salmoria
//! and many others), `devices/joyprocess.cpp` (© 2016–2021 dink & iq_132),
//! `snd/namco_snd.cpp` (Nicola Salmoria, Aaron Giles) and `tiles_generic.cpp`.
//! See LICENSE-FBNeo and docs/reference.md; Z80 terms in src/z80.rs.
//! StandardMap, WoodpekMap and the fixed-ROM MspacmanbMap only.
//! All use PACMAN mode, default DIPs and unmodified ROM wiring.

mod rom;
mod sets;
mod sound;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod trace;
mod video;

use crate::z80::{Bus, Z80};
use sound::Sound;
use video::Video;

// DrvFrame truncates 3,072,000 / 60.606061, independently of the host's 60 Hz.
const FRAME: u64 = 50_687;
// Preserve the driver's entire "All Ram" scan area, including its holes.
const POS: usize = 0x1000;
const COLOR: usize = 0x1010;
const TILE: usize = 0x1410;
const FLIP: usize = 0x1814;

#[derive(Clone, Copy)]
enum Map {
    Standard,
    Extended,
    Daughter,
}

impl Map {
    // The upper socket starts at logical 8000, not directly after 3fff.
    // Store only the ROM windows, with no hole for RAM and peripherals.
    fn program_len(self) -> usize {
        match self {
            Self::Standard => 0x4000,
            Self::Extended | Self::Daughter => 0x8000,
        }
    }
}

#[derive(Clone, Copy)]
enum Panel {
    Maze,
    Fire,
}

#[derive(Clone, Copy)]
struct Wiring {
    map: Map,
    panel: Panel,
    dips: [u8; 4],
}

impl Wiring {
    const STANDARD: Self = Self {
        map: Map::Standard,
        panel: Panel::Maze,
        dips: [0xff, 0xff, 0xc9, 0],
    };
}

/// Active-high raw cabinet contacts. The board applies its own four-way gate.
#[derive(Default, Clone, Copy)]
pub struct Inputs {
    /// Bits 0–5: up, down, left, right, coin, start. P1 bit 6: service mode.
    /// On the fire panel bit 7 fires, and P2 bit 6 drives tilt.
    pub players: [u8; 2],
}

#[derive(Default)]
struct Cabinet {
    previous: [u8; 2],
    lines: [u8; 2],
}

impl Cabinet {
    fn sample(&mut self, panel: Panel, input: Inputs) {
        let [p1, p2] = input.players;
        let directions = |p: u8| (p & 1) | ((p & 2) << 2) | ((p & 12) >> 1);
        let mut raw = [
            directions(p1) | ((p1 & 16) << 1),
            directions(p2) | (p1 & 32) | ((p2 & 32) << 1),
        ];
        match panel {
            Panel::Maze => raw[0] |= ((p1 & 64) << 1) | ((p2 & 16) << 2),
            Panel::Fire => {
                raw[0] |= ((p1 & 64) >> 2) | (p2 & 64) | ((p2 & 16) << 3);
                raw[1] |= ((p1 & 128) >> 3) | (p2 & 128);
            }
        }
        for (i, value) in raw.into_iter().enumerate() {
            if self.previous[i] == value {
                continue;
            }
            let diagonal = |d: u8| d & 9 != 0 && d & 6 != 0;
            let mut d = value & 15;
            if diagonal(d) {
                d &= !self.previous[i];
                if diagonal(d) {
                    d &= 9;
                }
            }
            if d == 9 || d == 6 {
                d = 0;
            }
            self.previous[i] = value;
            self.lines[i] = (value & 0xf0) | d;
        }
    }
}

/// One powered board with no persistent storage.
pub struct Boot {
    cpu: Z80,
    board: Board,
    start: u64,
    just_reset: bool,
    video: Video,
    set: &'static str,
}

struct Board {
    wiring: Wiring,
    program: Vec<u8>,
    ram: Vec<u8>,
    cabinet: Cabinet,
    sound: Sound,
    watchdog: u8,
    irq_enabled: bool,
    held: bool,
    vector: u8,
}

impl Boot {
    /// Identify and verify a self-contained set by socket sizes and CRCs.
    ///
    /// # Errors
    /// Rejects malformed, ambiguous, incomplete or unsupported archives.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        Self::try_load(&mut crate::media::Archive::open(bytes)?)?
            .ok_or_else(|| "unsupported or incomplete Namco board ZIP".into())
    }

    fn new(
        set: &'static str,
        wiring: Wiring,
        program: Vec<u8>,
        video: Video,
        sound: Sound,
    ) -> Self {
        Self {
            set,
            cpu: Z80::default(),
            start: 0,
            just_reset: false,
            video,
            board: Board {
                wiring,
                program,
                sound,
                ram: vec![0; FLIP + 1],
                cabinet: Cabinet::default(),
                watchdog: 0,
                irq_enabled: false,
                held: false,
                vector: 0,
            },
        }
    }

    /// Matched FBNeo driver short name.
    pub fn set(&self) -> &'static str {
        self.set
    }
    /// Unrotated XRGB8888; monitor aspect 3:4, libretro rotation 3.
    pub fn screen(&self) -> &[u32] {
        &self.video.screen
    }
    /// 800 dual-mono pairs at 48 kHz.
    pub fn audio(&self) -> &[[i16; 2]] {
        &self.board.sound.output
    }
    /// FBNeo's All Ram block; work RAM starts at offset 0x400.
    pub fn system_ram(&self) -> &[u8] {
        &self.board.ram
    }

    fn reset_devices(&mut self) {
        self.cpu.reset();
        self.cpu.ticks = self.start;
        self.board.watchdog = 0;
        self.board.irq_enabled = false;
        self.board.held = false;
        self.board.vector = 0;
        self.board.sound.reset();
    }

    /// Clear RAM and reset devices. The host supplies the hidden neutral interval.
    pub fn reset(&mut self) {
        self.start = 0;
        self.board.ram.fill(0);
        self.reset_devices();
        self.just_reset = true;
        self.board.cabinet = Cabinet::default();
        self.video.screen.fill(0);
        self.board.sound.begin(0);
    }

    /// Execute one display interval including the vblank interrupt.
    ///
    /// # Errors
    /// Rejects exhaustion of the absolute clock.
    pub fn advance(&mut self, input: Inputs) -> Result<(), String> {
        if self.start > i64::MAX as u64 - FRAME {
            return Err("Namco board clock exhausted".into());
        }
        // DrvFrame increments the watchdog before processing a manual reset.
        if !std::mem::take(&mut self.just_reset) {
            self.board.watchdog += 1;
        }
        if self.board.watchdog == 60 {
            self.reset_devices();
        }
        self.interval(input);
        Ok(())
    }

    fn interval(&mut self, input: Inputs) {
        self.board.cabinet.sample(self.board.wiring.panel, input);
        self.board.sound.begin(self.cpu.ticks);
        // No partial rendering or other events between these interleave points.
        for line in [224, 264] {
            let end = self.start + FRAME * line / 264;
            while self.cpu.ticks < end {
                self.cpu.step(&mut self.board);
            }
            if line == 224 && self.board.irq_enabled {
                self.board.held = true;
            }
        }
        self.start += FRAME;
        self.board.sound.finish();
        self.video.render(&self.board.ram);
    }
}

impl Bus for Board {
    fn irq(&self) -> bool {
        self.held
    }
    fn acknowledge_irq(&mut self) {
        self.held = false;
    }
    fn irq_vector(&self) -> u8 {
        self.vector
    }
    fn read(&mut self, _: u64, addr: u16) -> u8 {
        if addr & 0x4000 == 0 {
            let bank = if matches!(self.wiring.map, Map::Standard) {
                0
            } else {
                (addr & 0x8000) >> 1
            };
            return self.program[usize::from(bank | (addr & 0x3fff))];
        }
        let offset = usize::from(addr & 0x3ff);
        match addr & 0x5c00 {
            0x4000 => self.ram[TILE + offset],
            0x4400 => self.ram[COLOR + offset],
            0x4c00 => self.ram[0x400 + offset],
            _ => match addr {
                0x4800..=0x4bff => 0xbf,
                0x5000..=0x503f => self.wiring.dips[0] ^ self.cabinet.lines[0],
                0x5040..=0x507f => self.wiring.dips[1] ^ self.cabinet.lines[1],
                0x5080..=0x50bf => self.wiring.dips[2],
                0x50c0..=0x50ff => self.wiring.dips[3],
                _ => 0,
            },
        }
    }
    fn write(&mut self, at: u64, addr: u16, value: u8) {
        let offset = usize::from(addr & 0x3ff);
        match addr & 0x5c00 {
            0x4000 => self.ram[TILE + offset] = value,
            0x4400 => self.ram[COLOR + offset] = value,
            0x4c00 => self.ram[0x400 + offset] = value,
            _ => match addr {
                0x5000 => self.irq_enabled = value & 1 != 0,
                // mspacman_write leaves the WSG enable line disconnected.
                0x5001 if !matches!(self.wiring.map, Map::Daughter) => {
                    self.sound.enabled = value & 1 != 0;
                }
                0x5003 => self.ram[FLIP] = value & 1,
                0x5040..=0x505f => self.sound.write(at, offset & 31, value),
                0x5060..=0x506f => self.ram[POS + (offset & 15)] = value,
                0x50c0 => self.watchdog = 0,
                _ => (),
            },
        }
    }
    fn input(&mut self, _: u64, _: u16) -> u8 {
        0
    }
    fn output(&mut self, _: u64, port: u16, value: u8) {
        if port as u8 == 0 {
            self.vector = value;
            self.held = false;
        }
    }
}
