//! Non-QSound CPS-1 bus. Behavioral reference: FBNeo 88e7f4a5,
//! capcom/ps*.cpp, cps_rw.cpp, timer.cpp and Jarek Burczynski's ym2151.c.

use crate::z80::{Bus, Z80};
mod oki;
mod opm;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Roms {
    pub program: Vec<u8>,
    pub samples: Vec<u8>,
}

pub(super) struct Sound {
    cpu: Z80,
    bus: Ports,
    samples: [i16; 805],
    pub(super) stereo: [[i16; 2]; 805],
}

struct Ports {
    rom: Vec<u8>,
    ram: [u8; 0x800],
    bank: usize,
    command: Option<(u64, u8)>,
    fade: u8,
    timers: Timers,
    oki: oki::Oki,
    fm: opm::Stream,
}

impl Sound {
    pub fn new(roms: Roms) -> Self {
        let mut cpu = Z80::default();
        cpu.reset();
        Self {
            cpu,
            bus: Ports {
                rom: roms.program,
                ram: [0; 0x800],
                bank: 0x8000,
                command: None,
                fade: 0,
                timers: Timers::default(),
                oki: oki::Oki::new(roms.samples),
                fm: opm::Stream::new(),
            },
            samples: [0; 805],
            stereo: [[0; 2]; 805],
        }
    }

    pub fn command(&self) -> Option<(u64, u8)> {
        self.bus.command
    }
    #[cfg(test)]
    pub fn fade(&self) -> u8 {
        self.bus.fade
    }
    pub fn pc(&self) -> u16 {
        self.cpu.pc()
    }
    pub fn cycles(&self) -> u64 {
        self.cpu.ticks
    }
    pub fn status(&self) -> u8 {
        self.bus.oki.status()
    }
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    pub fn latch(&mut self, at: u64, value: u8) {
        self.sync(at);
        self.bus.command = Some((at, value));
    }

    pub fn set_fade(&mut self, at: u64, value: u8) {
        self.sync(at);
        self.bus.fade = value;
    }

    fn sync(&mut self, main: u64) {
        // 67,080 sound cycles per 167,700 main cycles. Carry overshoot
        // across latches and frame boundaries; deliver timers after dispatch.
        while self.cpu.ticks < main * 2 / 5 {
            self.cpu.step(&mut self.bus);
            if self.bus.timers.advance(self.cpu.ticks) {
                self.bus.fm.timer_a();
            }
        }
    }

    pub fn finish(&mut self, main: u64, frame_end: u64) {
        self.sync(main.max(frame_end));
        for out in &mut self.samples {
            *out = self.bus.oki.next();
        }
        self.bus.fm.mix(&self.samples, &mut self.stereo);
    }
}

impl Bus for Ports {
    fn read(&mut self, _at: u64, addr: u16) -> u8 {
        let a = usize::from(addr);
        match addr {
            0..=0x7fff => self.rom.get(a).copied().unwrap_or(0),
            0x8000..=0xbfff => self.rom.get(self.bank + a - 0x8000).copied().unwrap_or(0),
            0xd000..=0xd7ff => self.ram[a - 0xd000],
            0xf001 => self.timers.status,
            0xf002 => self.oki.status(),
            0xf008 => self.command.map_or(0, |(_, v)| v),
            0xf00a => self.fade,
            _ => 0,
        }
    }

    fn write(&mut self, at: u64, addr: u16, value: u8) {
        match addr {
            0xd000..=0xd7ff => self.ram[usize::from(addr) - 0xd000] = value,
            0xf000 => self.timers.selected = value,
            0xf001 => {
                self.fm.write(at, self.timers.selected, value);
                self.timers.write(at, value);
            }
            0xf002 => self.oki.write(value),
            0xf004 => {
                let bank = 0x8000 + usize::from(value & 15) * 0x4000;
                self.bank = if bank + 0x4000 <= self.rom.len() {
                    bank
                } else {
                    0
                };
            }
            _ => {}
        }
    }

    fn input(&mut self, _at: u64, _port: u16) -> u8 {
        0
    }
    fn output(&mut self, _at: u64, _port: u16, _value: u8) {}
    fn irq(&self) -> bool {
        self.timers.status != 0
    }
}

#[derive(Default)]
struct Timers {
    selected: u8,
    a: u16,
    b: u8,
    control: u8,
    status: u8,
    deadlines: [Option<u64>; 2],
}

impl Timers {
    fn write(&mut self, at: u64, value: u8) {
        match self.selected {
            0x10 => self.a = (u16::from(value) << 2) | (self.a & 3),
            0x11 => self.a = (self.a & !3) | u16::from(value & 3),
            0x12 => self.b = value,
            0x14 => {
                self.control = value;
                self.status &= !(value >> 4);
                for i in 0..2 {
                    if value & (1 << i) == 0 {
                        self.deadlines[i] = None;
                    } else if self.deadlines[i].is_none() {
                        self.deadlines[i] = Some(at + self.period(i));
                    }
                }
            }
            _ => {}
        }
    }

    fn period(&self, i: usize) -> u64 {
        let clocks = if i == 0 {
            (1024 - u64::from(self.a)) * 64
        } else {
            (256 - u64::from(self.b)) * 1024
        };
        // BurnTimer first truncates to 2.048 GHz ticks, then rounds up to
        // the Z80 cycle containing the event (512 ticks per T-state).
        (clocks * 2_048_000_000 / 3_579_540).div_ceil(512)
    }

    // A CSM pulse is independent of the IRQ enable bits.
    fn advance(&mut self, at: u64) -> bool {
        let mut csm = false;
        for i in 0..2 {
            if self.deadlines[i].is_some_and(|end| end <= at) {
                self.deadlines[i] = Some(at + self.period(i));
                self.status |= (self.control >> 2) & (1 << i);
                csm |= i == 0 && self.control & 128 != 0;
            }
        }
        csm
    }
}
