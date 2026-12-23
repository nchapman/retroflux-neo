//! Changed for Retroflux: Rust on-chip timers, interrupts and DMA for the diagnostic SH-2.
//! Source: FBNeo 88e7f4a5, src/cpu/sh2/sh2.cpp. See docs/reference.md.

/*****************************************************************************
 *
 *   Portable Hitachi SH-2 (SH7600 family) emulator
 *
 *   Copyright (c) 2000 Juergen Buchmueller <pullmoll@t-online.de>,
 *   all rights reserved.
 *
 *   - This source code is released as freeware for non-commercial purposes.
 *   - You are free to use and redistribute this code in modified or
 *     unmodified form, provided you list me in the credits.
 *   - If you modify this source code, you must add a notice to each modified
 *     source file that it has been changed.  If you're a nice person, you
 *     will clearly mark each change too.  :)
 *   - If you wish to use this for commercial purposes, please contact me at
 *     pullmoll@t-online.de
 *   - The author of this copywritten work reserves the right to change the
 *     terms of its usage and license at any time, including retroactively
 *   - This entire notice must remain in the source code.
 *
 *  This work is based on <tiraniddo@hotmail.com> C/C++ implementation of
 *  the SH-2 CPU core and was adapted to the MAME CPU core requirements.
 *  Thanks also go to Chuck Mason <chukjr@sundail.net> and Olivier Galibert
 *  <galibert@pobox.com> for letting me peek into their SEMU code :-)
 *
 *****************************************************************************
 *
 *  Port to Finalburn Alpha by OopsWare
 *  http://oopsware.googlepages.com/
 *
 *****************************************************************************/

use super::{Bus, MASK};

const CAPTURE: u32 = 0x0080_0000;
const MATCH_A: u32 = 0x0008_0000;
const MATCH_B: u32 = 0x0004_0000;
const OVERFLOW: u32 = 0x0002_0000;
const CLEAR_A: u32 = 0x0001_0000;
const FLAGS: u32 = CAPTURE | MATCH_A | MATCH_B | OVERFLOW;

#[derive(Default)]
pub(in crate::cps3) struct OnChip {
    now: u64,
    timer: Timer,
    watchdog: Watchdog,
    iprb_vcra: u32,
    vcrb_c: u32,
    vcrd: u32,
    icr_ipra: u32,
    vcrwdt: u32,
    irq: (u32, u32),
    channels: [Channel; 2],
    drcr: u32,
    dmaor: u32,
    pub(in crate::cps3) dreq: [bool; 2],
    pub(in crate::cps3) pulse: [bool; 2],
}

#[derive(Default)]
struct Timer {
    status: u32,
    control: u32,
    compare: [u16; 2],
    counter: u16,
    base: u64,
    deadline: Option<u64>,
}

impl Timer {
    fn bank(&self) -> usize {
        ((self.control >> 4) & 1) as usize
    }

    fn shift(&self) -> u32 {
        [3, 5, 7, 0][((self.control >> 8) & 3) as usize]
    }

    fn sync(&mut self, now: u64) {
        // The pinned FRT drops fractional ticks on resync, unlike the WDT.
        let ticks = (now - self.base) >> self.shift();
        if ticks != 0 {
            if self.shift() != 0 {
                self.counter = self.counter.wrapping_add(ticks as u16);
            }
            self.base = now;
        }
    }

    fn schedule(&mut self, now: u64) {
        let [a, b] = self.compare;
        let free = self.status & CLEAR_A == 0;
        // Keep the source's B eligibility test and zero-distance compares.
        let ticks = [
            (self.status & MATCH_A == 0).then_some(u64::from(a.wrapping_sub(self.counter))),
            (self.status & MATCH_B == 0 && (a <= b || free))
                .then_some(u64::from(b.wrapping_sub(self.counter))),
            (free && self.status & OVERFLOW == 0).then_some(65536 - u64::from(self.counter)),
        ]
        .into_iter()
        .flatten()
        .min();
        self.deadline = ticks.filter(|_| self.shift() != 0).map(|ticks| {
            self.base = now;
            now + (ticks << self.shift())
        });
    }

    fn fire(&mut self, now: u64) {
        self.sync(now);
        if self.counter == self.compare[1] {
            self.status |= MATCH_B;
        }
        if self.counter == 0 {
            self.status |= OVERFLOW;
        }
        if self.counter == self.compare[0] {
            self.status |= MATCH_A;
            if self.status & CLEAR_A != 0 {
                self.counter = 0;
            }
        }
        self.schedule(now);
    }
}

#[derive(Default)]
struct Watchdog {
    csr: u8,
    count: u8,
    base: u64,
    deadline: Option<u64>,
}

impl Watchdog {
    fn sync(&mut self, now: u64) -> bool {
        if self.csr & 0x20 == 0 {
            self.base = now;
            self.deadline = None;
            return false;
        }
        let divisor = [2, 64, 128, 256, 512, 1024, 4096, 8192][usize::from(self.csr & 7)];
        let ticks = (now - self.base) / divisor;
        self.base += ticks * divisor;
        let total = u64::from(self.count) + ticks;
        self.count = total as u8;
        self.deadline = Some(self.base + (256 - u64::from(self.count)) * divisor);
        if total > 255 {
            self.csr |= 0x80;
        }
        total > 255
    }
}

#[derive(Default)]
struct Channel {
    source: u32,
    destination: u32,
    count: u32,
    control: u32,
    vector: u32,
}

impl OnChip {
    pub(in crate::cps3) fn interrupt(&self, external: u32) -> (u32, u32) {
        // sh2_exception selects the internal vector on a level tie.
        if self.irq.0 >= external {
            self.irq
        } else {
            (external, 64 + external / 2)
        }
    }

    fn recalculate(&mut self) {
        let mut winner = (0, 0);
        let mut request = |priority: u32, vector: u32| {
            let level = priority & 15;
            if level > winner.0 {
                winner = (level, vector & 127);
            }
        };
        let status = self.timer.status;
        let active = status & (status >> 8) & FLAGS;
        if active != 0 {
            let vector = if active & CAPTURE != 0 {
                self.vcrb_c >> 8
            } else if active & (MATCH_A | MATCH_B) != 0 {
                self.vcrb_c
            } else {
                self.vcrd >> 24
            };
            request(self.iprb_vcra >> 24, vector);
        }
        for channel in &self.channels {
            if channel.control & 6 == 6 {
                request(self.icr_ipra >> 8, channel.vector);
            }
        }
        if self.watchdog.csr & 0xc0 == 0x80 {
            request(self.icr_ipra >> 4, self.vcrwdt >> 24);
        }
        self.irq = winner;
    }

    fn sync_watchdog(&mut self) {
        if self.watchdog.sync(self.now) {
            self.recalculate();
        }
    }

    pub(in crate::cps3) fn read(&mut self, address: u32) -> Result<u32, &'static str> {
        let channel = &self.channels[((address >> 4) & 1) as usize];
        Ok(match address & 0x1fc {
            0x010 => {
                self.timer.sync(self.now);
                self.timer.status | u32::from(self.timer.counter)
            }
            0x014 => self.timer.control | (u32::from(self.timer.compare[self.timer.bank()]) << 16),
            0x018 => 0, // No input capture line on this board.
            0x060 => self.iprb_vcra,
            0x064 => self.vcrb_c,
            0x068 => self.vcrd,
            0x070 => self.drcr,
            0x080 => {
                self.sync_watchdog();
                u32::from_be_bytes([self.watchdog.csr, self.watchdog.count, 0, 0x1f])
            }
            0x0e0 => self.icr_ipra | 0x8000_0000,
            0x0e4 => self.vcrwdt,
            0x180 | 0x190 => channel.source,
            0x184 | 0x194 => channel.destination,
            0x188 | 0x198 => channel.count,
            0x18c | 0x19c => channel.control,
            0x1a0 => self.channels[0].vector,
            0x1a8 => self.channels[1].vector,
            0x1b0 => self.dmaor,
            _ => return Err("unmapped SH-2 internal read"),
        })
    }

    pub(in crate::cps3) fn write(
        &mut self,
        address: u32,
        data: u32,
        lanes: u32,
    ) -> Result<(), &'static str> {
        let merge = |old: u32| (old & !lanes) | (data & lanes);
        let channel = &mut self.channels[((address >> 4) & 1) as usize];
        match address & 0x1fc {
            0x010 => {
                let timer = &mut self.timer;
                timer.status = merge(timer.status) & (!FLAGS | timer.status) & 0xffff_0000;
                if lanes & 0x00ff_ffff != 0 {
                    timer.sync(self.now);
                    timer.counter = merge(u32::from(timer.counter)) as u16;
                    timer.schedule(self.now);
                }
                self.recalculate();
            }
            0x014 => {
                let timer = &mut self.timer;
                timer.control = merge(timer.control) & 0xffff;
                timer.sync(self.now);
                let compare = &mut timer.compare[timer.bank()];
                *compare = (merge(u32::from(*compare) << 16) >> 16) as u16;
                timer.schedule(self.now);
            }
            0x018 => (),
            0x060 => {
                self.iprb_vcra = merge(self.iprb_vcra);
                self.recalculate();
            }
            0x064 => {
                self.vcrb_c = merge(self.vcrb_c);
                self.recalculate();
            }
            0x068 => {
                self.vcrd = merge(self.vcrd);
                self.recalculate();
            }
            0x070 => self.drcr = merge(self.drcr),
            0x080 => {
                if lanes >> 16 == 0xffff {
                    self.sync_watchdog();
                    let [key, value, ..] = data.to_be_bytes();
                    let wdt = &mut self.watchdog;
                    match key {
                        0xa5 => wdt.csr = (wdt.csr & value & 0x80) | (value & 0x67) | 0x18,
                        0x5a => wdt.count = value,
                        _ => return Ok(()),
                    }
                    wdt.base = self.now;
                    self.sync_watchdog();
                    if key == 0xa5 {
                        self.recalculate();
                    }
                }
            }
            // The pinned core latches IRQ arbitration only at explicit recalc
            // sites. IPRA, VCRWDT and CHCR writes do not refresh it alone.
            0x0e0 => self.icr_ipra = merge(self.icr_ipra),
            0x0e4 => self.vcrwdt = merge(self.vcrwdt),
            0x180 | 0x190 => channel.source = merge(channel.source),
            0x184 | 0x194 => channel.destination = merge(channel.destination),
            0x188 | 0x198 => channel.count = merge(channel.count) & 0xff_ffff,
            0x18c | 0x19c => channel.control = merge(channel.control) & (!2 | channel.control),
            0x1a0 | 0x1a8 => {
                let vector = &mut self.channels[((address >> 3) & 1) as usize].vector;
                *vector = merge(*vector);
                self.recalculate();
            }
            0x1b0 => self.dmaor = merge(self.dmaor) & (!6 | self.dmaor),
            _ => return Err("unmapped SH-2 internal write"),
        }
        Ok(())
    }
}

impl Bus<'_> {
    pub(in crate::cps3) fn retire(&mut self, cycles: u32) -> Result<(), &'static str> {
        let chip = &mut self.on_chip;
        chip.now += u64::from(cycles - 1);
        if chip.watchdog.deadline.is_some_and(|end| chip.now >= end) {
            chip.sync_watchdog();
        }
        if chip.dmaor & 7 == 1 {
            self.transfer_unit()?;
        }
        let chip = &mut self.on_chip;
        chip.now += 1;
        if chip.timer.deadline.is_some_and(|end| chip.now >= end) {
            chip.timer.fire(chip.now);
            chip.recalculate();
        }
        Ok(())
    }

    fn transfer_unit(&mut self) -> Result<(), &'static str> {
        let chip = &mut self.on_chip;
        let Some(index) = (0..2).find(|&i| {
            let control = chip.channels[i].control;
            control & 3 == 1 && (control & 0x200 != 0 || chip.dreq[i] || chip.pulse[i])
        }) else {
            return Ok(());
        };
        chip.pulse[index] = false;
        let channel = &chip.channels[index];
        let (src, dst, control) = (channel.source, channel.destination, channel.control);
        let size = [1, 2, 4, 16][((control >> 10) & 3) as usize];
        match size {
            1 => {
                let value = self.byte(src & MASK)?;
                self.store_byte(dst & MASK, value)?;
            }
            2 => {
                let value = self.word(src & MASK)?;
                self.store_word(dst & MASK, value)?;
            }
            _ => {
                // Bursts are four ordered bus operations, not a buffered copy.
                for offset in (0..size).step_by(4) {
                    let value = self.long(src.wrapping_add(offset) & MASK)?;
                    self.store_long(dst.wrapping_add(offset) & MASK, value)?;
                }
            }
        }
        let advance = |address: u32, mode: u32| match mode & 3 {
            1 => address.wrapping_add(size),
            2 => address.wrapping_sub(size),
            _ => address,
        };
        let channel = &mut self.on_chip.channels[index];
        channel.source = if size == 16 {
            src.wrapping_add(16)
        } else {
            advance(src, control >> 12)
        };
        channel.destination = advance(dst, control >> 14);
        channel.count = channel.count.wrapping_sub(if size == 16 { 4 } else { 1 }) & 0xff_ffff;
        if channel.count == 0 {
            channel.control |= 2;
            self.on_chip.recalculate();
        }
        Ok(())
    }
}
