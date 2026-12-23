//! Generated-program CPS-3 host. See FBNeo 88e7f4a5 cps3run.cpp,
//! cps3Frame and CPU_RUN_SYNCINT. No game images or host callbacks.

use super::{
    Cabinet, Devices, Display, Dma, FPS_100, PAIRS,
    sh2::{Cpu, OnChip},
};

#[cfg(test)]
mod tests;

const CYCLES: u32 = 2_500_000_000 / FPS_100 as u32;
const WORK: u32 = 0x0200_0000;
const LAST: u32 = 0x0207_ffff;

/// Completed diagnostic interval at the pinned 59.59 Hz rate.
pub struct Output<'a> {
    /// Next instruction address, including delayed execution.
    pub pc: u32,
    /// Frame-local cycles, including incoming and outgoing excess.
    pub cycles: u32,
    /// Number of palette transfers started.
    pub transfers: u32,
    /// Resolved 384×224 RGB565 frame.
    pub screen: &'a [u16],
    /// Two-channel signed samples.
    pub stereo: [[i16; 2]; PAIRS],
}

/// SH-2 instruction core plus the peripheral bus. This diagnostic accepts only
/// plain generated programs; unsupported instructions and maps stop it.
pub struct Board<'a> {
    cpu: Cpu,
    bus: Bus<'a>,
    display: Display,
    extra: u32,
    divider: u8,
    failed: bool,
}

impl<'a> Board<'a> {
    /// Attach a linear test ROM (numeric big-endian longwords at address
    /// zero), interleaved graphics/sample bytes and a raw configuration.
    ///
    /// # Errors
    /// Requires an aligned in-ROM reset PC and a stack in main RAM.
    pub fn new(program: &'a [u32], data: &'a [u8], image: [u8; 512]) -> Result<Self, &'static str> {
        if !(2..=0x20000).contains(&program.len())
            || program[0] & 1 != 0
            || (program[0] as usize) / 4 >= program.len()
        {
            return Err("invalid SH-2 diagnostic program");
        }
        if program[1] & 3 != 0 || !(WORK + 8..=LAST + 1).contains(&program[1]) {
            return Err("invalid SH-2 diagnostic stack");
        }
        Ok(Self {
            cpu: Cpu::reset(program[0], program[1]),
            bus: Bus {
                program,
                work: vec![0; 0x20000].into_boxed_slice(),
                devices: Devices::with_configuration(data, image),
                on_chip: OnChip::default(),
                pending: 0,
                delay: None,
                transfers: 0,
            },
            display: Display::default(),
            extra: 0,
            divider: 0,
            failed: false,
        })
    }

    /// Reset CPU, frame phase and RAM. Sound and EEPROM follow device reset.
    pub fn reset(&mut self) {
        self.bus.work.fill(0);
        self.bus.on_chip = OnChip::default();
        self.bus.pending = 0;
        self.bus.delay = None;
        self.bus.devices.reset();
        self.cpu = Cpu::reset(self.bus.program[0], self.bus.program[1]);
        self.extra = 0;
        self.divider = 0;
        self.failed = false;
    }

    /// Drive an external request line on the diagnostic SH-2 DMAC.
    ///
    /// # Errors
    /// Only channels 0 and 1 exist.
    pub fn set_dreq(&mut self, channel: usize, asserted: bool) -> Result<(), &'static str> {
        *self
            .bus
            .on_chip
            .dreq
            .get_mut(channel)
            .ok_or("invalid SH-2 DMA channel")? = asserted;
        Ok(())
    }

    /// Latch a single transfer request until the channel is serviced.
    ///
    /// # Errors
    /// Only channels 0 and 1 exist.
    pub fn pulse_dreq(&mut self, channel: usize) -> Result<(), &'static str> {
        *self
            .bus
            .on_chip
            .pulse
            .get_mut(channel)
            .ok_or("invalid SH-2 DMA channel")? = true;
        Ok(())
    }

    /// Main RAM. Each numeric longword is little-endian in the arm64 capture.
    pub fn system_ram(&self) -> &[u32] {
        &self.bus.work
    }

    /// Persistent image, distinct from the work region.
    pub fn configuration(&self) -> &[u8; 512] {
        self.bus.devices.configuration()
    }

    /// Execute four interleaves. The periodic IRQ10 divider carries across
    /// frames independently of palette and character completion interrupts.
    ///
    /// # Errors
    /// Fails on unsupported instructions, unmapped accesses, invalid device
    /// commands or inability to leave a DMA loop. A partial frame cannot
    /// be resumed. Call [`Self::reset`] before running again after an error.
    pub fn advance(&mut self, cabinet: Cabinet) -> Result<Output<'_>, &'static str> {
        if self.failed {
            return Err("reset the CPS-3 diagnostic after a failed frame");
        }
        // Instructions and device writes earlier in this frame cannot be undone.
        self.failed = true;
        self.bus.devices.sample(cabinet);
        self.bus.transfers = 0;
        let mut now = self.extra;
        for part in 1..=4 {
            let end = part * CYCLES / 4;
            loop {
                if let Some(delay) = self.bus.delay.take() {
                    if now > CYCLES * 2 {
                        return Err("CPS-3 diagnostic DMA did not yield");
                    }
                    let completion = now + delay;
                    self.run(&mut now, completion)?;
                    // A write during the one-shot interval does not rearm it.
                    self.bus.delay = None;
                    self.bus.devices.complete_dma();
                    self.raise(10)?;
                }
                self.run(&mut now, end)?;
                if self.bus.delay.is_none() {
                    break;
                }
            }
            self.divider += 1;
            if self.divider == 3 {
                self.divider = 0;
                self.raise(10)?;
            }
        }
        self.raise(12)?;
        self.extra = now - CYCLES;
        let stereo = self.bus.devices.audio_frame();
        let screen = self.bus.devices.draw(&mut self.display)?;
        self.failed = false;
        Ok(Output {
            pc: self.cpu.next_pc(),
            cycles: now,
            transfers: self.bus.transfers,
            screen,
            stereo,
        })
    }

    fn raise(&mut self, level: u32) -> Result<(), &'static str> {
        self.bus.pending |= 1 << level;
        self.cpu.interrupt(&mut self.bus)
    }

    fn run(&mut self, now: &mut u32, end: u32) -> Result<(), &'static str> {
        // Sh2Run retires an instruction even on a non-positive sync
        // budget, e.g. when palette completion crossed the deadline.
        loop {
            *now += self.cpu.step(&mut self.bus)?;
            if *now >= end || self.bus.delay.is_some() {
                return Ok(());
            }
        }
    }
}

pub(super) struct Bus<'a> {
    program: &'a [u32],
    work: Box<[u32]>,
    devices: Devices<'a>,
    pub(super) on_chip: OnChip,
    pending: u16,
    delay: Option<u32>,
    transfers: u32,
}

#[cfg(test)]
pub(in crate::cps3) fn test_bus(program: &[u32]) -> Bus<'_> {
    Bus {
        program,
        work: vec![0; 0x20000].into_boxed_slice(),
        devices: Devices::new(&[]),
        on_chip: OnChip::default(),
        pending: 0,
        delay: None,
        transfers: 0,
    }
}

// Device apertures, including the driver's stub graphics flash and CD
// ports. Keep the diagnostic fail-closed outside these data mappings.
fn is_device(address: u32) -> bool {
    matches!(
        address,
        0x0400_0000..=0x043f_ffff
            | 0x0500_0000..=0x0505_ffff
            | 0x0510_0000..=0x0510_0003
            | 0x0511_0000..=0x0511_0003
            | 0x0514_0000..=0x0514_0003
    )
}

impl Bus<'_> {
    pub fn level(&self) -> u32 {
        if self.pending & (1 << 12) != 0 {
            12
        } else if self.pending & (1 << 10) != 0 {
            10
        } else {
            0
        }
    }

    pub fn fetch(&mut self, address: u32) -> Result<u16, &'static str> {
        if address & 1 != 0 {
            return Err("unaligned SH-2 instruction");
        }
        if !matches!(address & 0xc7ff_ffff, 0..=0x7ffff | WORK..=LAST) {
            return Err("SH-2 instruction outside diagnostic memory");
        }
        let value = self.long(address & !3)?;
        Ok(if address & 2 == 0 {
            (value >> 16) as u16
        } else {
            value as u16
        })
    }

    pub fn byte(&mut self, address: u32) -> Result<u8, &'static str> {
        if address >= 0xe000_0000 {
            return Ok((self.on_chip.read(address)? >> ((3 - (address & 3)) * 8)) as u8);
        }
        let a = address & 0xc7ff_ffff;
        if is_device(a) {
            return Ok(self.devices.read_byte(a));
        }
        Ok(self.long(a & !3)?.to_be_bytes()[(a & 3) as usize])
    }

    pub fn word(&mut self, address: u32) -> Result<u16, &'static str> {
        let a = address & 0xc7ff_ffff;
        if a & 1 != 0 {
            return Err("unaligned SH-2 word");
        }
        if address >= 0xe000_0000 {
            return Ok((self.on_chip.read(address)? >> ((2 - (address & 2)) * 8)) as u16);
        }
        match a {
            0..=0x7ffff | WORK..=LAST => self.fetch(a),
            _ if is_device(a) => Ok(self.devices.read_word(a)),
            _ => Err("unmapped SH-2 word read"),
        }
    }

    pub fn long(&mut self, address: u32) -> Result<u32, &'static str> {
        if address & 3 != 0 {
            return Err("unaligned SH-2 longword");
        }
        if address >= 0xe000_0000 {
            return self.on_chip.read(address);
        }
        let a = address & 0xc7ff_ffff;
        match a {
            WORK..=LAST => Ok(self.work[((a - WORK) / 4) as usize]),
            _ if is_device(a) => Ok(self.devices.read_long(a)),
            _ => self
                .program
                .get((a / 4) as usize)
                .copied()
                .ok_or("unmapped SH-2 longword read"),
        }
    }

    // Validate the entire exception frame before either word can change.
    pub fn stack_frame(&mut self, address: u32) -> Result<&mut [u32; 2], &'static str> {
        let a = address & 0xc7ff_ffff;
        if a & 3 != 0 || !(WORK..=LAST).contains(&a) {
            return Err("invalid SH-2 stack address");
        }
        self.work[((a - WORK) / 4) as usize..]
            .first_chunk_mut()
            .ok_or("truncated SH-2 stack frame")
    }

    pub fn store_long(&mut self, address: u32, value: u32) -> Result<(), &'static str> {
        if address >= 0xe000_0000 && address & 3 == 0 {
            return self.on_chip.write(address, value, u32::MAX);
        }
        let a = address & 0xc7ff_ffff;
        if a & 3 != 0 {
            return Err("unaligned SH-2 longword");
        }
        if is_device(a) || matches!(a, 0x07ff_000c | 0x07ff_0048) {
            self.devices.write_long(a, value);
            return Ok(());
        }
        if !(WORK..=LAST).contains(&a) {
            return Err("invalid SH-2 longword write");
        }
        self.work[((a - WORK) / 4) as usize] = value;
        Ok(())
    }

    pub fn store_byte(&mut self, address: u32, value: u8) -> Result<(), &'static str> {
        if address >= 0xe000_0000 {
            let shift = (3 - (address & 3)) * 8;
            return self
                .on_chip
                .write(address, u32::from(value) << shift, 0xff << shift);
        }
        let a = address & 0xc7ff_ffff;
        if is_device(a) {
            self.devices.write_byte(a, value);
            return Ok(());
        }
        if !(WORK..=LAST).contains(&a) {
            return Err("invalid SH-2 byte write");
        }
        let dest = &mut self.work[((a - WORK) / 4) as usize];
        let shift = (3 - (a & 3)) * 8;
        *dest = (*dest & !(0xff << shift)) | (u32::from(value) << shift);
        Ok(())
    }

    pub fn store_word(&mut self, address: u32, value: u16) -> Result<(), &'static str> {
        let a = address & 0xc7ff_ffff;
        if a & 1 != 0 {
            return Err("unaligned SH-2 word");
        }
        if address >= 0xe000_0000 {
            let shift = (2 - (address & 2)) * 8;
            return self
                .on_chip
                .write(address, u32::from(value) << shift, 0xffff << shift);
        }
        match a {
            WORK..=LAST => {
                let dest = &mut self.work[((a - WORK) / 4) as usize];
                let shift = if a & 2 == 0 { 16 } else { 0 };
                *dest = (*dest & !(0xffff << shift)) | (u32::from(value) << shift);
            }
            0x0510_0000 => self.pending &= !(1 << 12),
            0x0511_0000 => self.pending &= !(1 << 10),
            _ if is_device(a) => match self.devices.write_word(a, value)? {
                Some(Dma::Irq10) => self.pending |= 1 << 10,
                Some(Dma::Yield(delay)) => {
                    self.transfers += 1;
                    self.delay = Some(delay);
                }
                None => (),
            },
            _ => return Err("unmapped SH-2 word write"),
        }
        Ok(())
    }
}
