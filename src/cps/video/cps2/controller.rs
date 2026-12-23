//! CPS-2 raster clocks and video-only address decoding. The CPU owns
//! instruction overshoot; the controller supplies absolute frame deadlines.

use super::{Frame, HEIGHT, Palette, Raster, word};
use crate::cps::CPS2_MAIN_CYCLES as CYCLES;

#[cfg(test)]
mod tests;

const LINES: u32 = 262;
const FIRST: u32 = 16;
const VBLANK: u32 = FIRST + HEIGHT as u32;
const LINE_CYCLES: u32 = CYCLES / LINES;

/// Main CPU scheduling boundary, in chronological order.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Event {
    /// Retire whole instructions up to this frame-local timestamp.
    /// If already at or beyond the deadline do not execute more.
    RunTo(u32),
    /// Raise this auto-clearing 68000 interrupt before resuming.
    Interrupt(u8),
}

enum Counter {
    Horizontal,
    FirstLine,
    SecondLine,
}

impl Counter {
    // Each 512-byte mirror contains the same three word registers.
    fn decode(address: u32) -> Option<Self> {
        match address & 0x1ff {
            0x14e | 0x14f => Some(Self::Horizontal),
            0x150 | 0x151 => Some(Self::FirstLine),
            0x152 | 0x153 => Some(Self::SecondLine),
            _ => None,
        }
    }

    fn line(self) -> Option<usize> {
        match self {
            Self::Horizontal => None,
            Self::FirstLine => Some(0),
            Self::SecondLine => Some(1),
        }
    }
}

struct Beam {
    reload: [u16; 2],
    count: [u16; 2],
    delay: u8,
    horizontal: u8,
    origin: u32,
}

impl Default for Beam {
    fn default() -> Self {
        Self {
            reload: [511; 2],
            count: [0; 2],
            delay: 0,
            horizontal: 0,
            origin: 0,
        }
    }
}

impl Beam {
    fn start_line(&mut self, line: u32, origin: u32) -> bool {
        self.origin = origin;
        self.horizontal = self.delay;
        if line == 0 {
            self.count = self.reload;
        } else {
            self.count = self.count.map(|n| n.wrapping_sub(1) & 511);
        }
        self.count.contains(&0)
    }

    fn write(&mut self, counter: Counter, value: u16) {
        if let Some(i) = counter.line() {
            self.reload[i] = value & 511;
            if value & 0x8000 != 0 {
                self.count[i] = self.reload[i];
            }
        } else {
            self.delay = (value >> 1) as u8;
        }
    }

    fn read(&self, counter: Counter, now: u32, low_bit: u8) -> u16 {
        if let Some(i) = counter.line() {
            return self.count[i];
        }
        let elapsed = now.saturating_sub(self.origin).min(LINE_CYCLES);
        let ticks = (elapsed * 256 / LINE_CYCLES).min(255) as u8;
        (u16::from(self.horizontal.wrapping_sub(ticks)) * 2) | u16::from(low_bit & 1)
    }
}

/// Video-facing subset of the 68000 address space. Reads and writes are
/// byte cycles in bus order, including both bytes of word accesses.
pub struct Ports {
    ram: Box<[u8; 0x30000]>,
    objects: Box<[[u8; 0x2000]; 2]>,
    bank: usize,
    output: [u8; 16],
    registers: [u8; 256],
    palette: Palette,
    beam: Beam,
    low: u8,
}

impl Default for Ports {
    fn default() -> Self {
        Self {
            ram: vec![0; 0x30000].into_boxed_slice().try_into().unwrap(),
            objects: Box::new([[0; 0x2000]; 2]),
            bank: 0,
            output: [0; 16],
            registers: [0; 256],
            palette: Palette::default(),
            beam: Beam::default(),
            low: 0,
        }
    }
}

impl Ports {
    /// Read mapped RAM or a beam counter. A high-byte counter read
    /// latches the low byte, even if the beam advances before it is read.
    pub fn read(&mut self, address: u32, now: u32) -> Option<u8> {
        let i = address as usize;
        match address {
            0x900000..=0x92ffff => Some(self.ram[(i - 0x900000) ^ 1]),
            0x708000..=0x70ffff => Some(self.objects[self.bank][(i & 0x1fff) ^ 1]),
            0x800000..=0x807fff => {
                let counter = Counter::decode(address)?;
                if i & 1 != 0 {
                    return Some(self.low);
                }
                let value = self.beam.read(counter, now, self.registers[0x4e]);
                self.low = value as u8;
                Some((value >> 8) as u8)
            }
            _ => None,
        }
    }

    /// Write a video byte. Returns false for addresses owned by other devices.
    pub fn write(&mut self, address: u32, data: u8) -> bool {
        let i = address as usize;
        match address {
            0x900000..=0x92ffff => self.ram[(i - 0x900000) ^ 1] = data,
            0x700000..=0x701fff => self.objects[self.bank ^ 1][(i & 0x1fff) ^ 1] = data,
            0x708000..=0x70ffff => self.objects[self.bank][(i & 0x1fff) ^ 1] = data,
            0x400000..=0x40000f => self.output[i & 15] = data,
            0x800000..=0x807fff => match i & 511 {
                0xe1 => self.bank = usize::from(data & 1),
                0x100..=0x1ff => {
                    let reg = i & 255;
                    self.registers[reg ^ 1] = data;
                    if reg == 0x0b {
                        self.palette.transfer(&self.ram, &self.registers);
                    } else if reg & 1 != 0
                        && let Some(counter) = Counter::decode(address)
                    {
                        self.beam.write(counter, word(&self.registers, reg - 1));
                    }
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
}

/// Timed video controller, starting at vertical blank. Does not execute
/// CPU instructions or poll the host for inputs itself.
#[derive(Default)]
pub struct Controller {
    ports: Ports,
    raster: Vec<Raster>,
    latched: [u8; 16],
}

impl Controller {
    /// Video bus outside of frame execution.
    pub fn ports(&mut self) -> &mut Ports {
        &mut self.ports
    }

    /// Currently selected read/write object bank.
    pub fn object_bank(&self) -> usize {
        self.ports.bank
    }

    /// Between-frame warm reset: select bank zero and reset the line
    /// counters, retaining RAM, registers and horizontal reload.
    pub fn reset(&mut self) {
        let beam = &mut self.ports.beam;
        beam.count = [0; 2];
        beam.reload = [511; 2];
        beam.delay = 0;
        self.ports.bank = 0;
    }

    /// Execute 262 lines. A raster IRQ snapshots the *preceding* visible
    /// interval before the handler runs. The final snapshot closes the frame.
    pub fn run_frame(&mut self, mut run: impl FnMut(Event, &mut Ports)) -> Frame<'_> {
        let ports = &mut self.ports;
        self.raster.clear();
        let mut start = 0;
        for index in 0..LINES {
            let line = (VBLANK + index) % LINES;
            let origin = index * CYCLES / LINES;
            let mut raster = ports.beam.start_line(line, origin);
            if index == 0 {
                let simultaneous = raster && ports.beam.horizontal == 0;
                run(Event::Interrupt(if simultaneous { 6 } else { 2 }), ports);
                raster &= !simultaneous;
                self.latched = ports.output;
            }
            if raster {
                let delay = u32::from(ports.beam.horizontal) * LINE_CYCLES / 256;
                if delay != 0 {
                    run(Event::RunTo(origin + delay), ports);
                }
                run(Event::Interrupt(4), ports);
                if (FIRST + 1..VBLANK).contains(&line) {
                    self.raster.push(Raster {
                        start,
                        registers: ports.registers,
                    });
                    start = (line - FIRST) as u8;
                }
            }
            run(Event::RunTo((index + 1) * CYCLES / LINES), ports);
        }
        self.raster.push(Raster {
            start,
            registers: ports.registers,
        });
        Frame {
            ram: &ports.ram,
            objects: &ports.objects[ports.bank ^ 1],
            output: &self.latched,
            raster: &self.raster,
            palette: ports.palette.colors(),
        }
    }
}
