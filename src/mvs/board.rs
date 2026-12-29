//! MVS main bus. Behavioral source: FBNeo 88e7f4a5 neo_run.cpp
//! (NeoInitCommon, neogeoReset, NeoFrame and handlers); see docs/reference.md.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

use super::{
    Card, Inputs, Panel, ProgramBus,
    cabinet::Cabinet,
    calendar::Calendar,
    protection::Protection,
    sound::Sound,
    video::{FRAME, LINE, Renderer, Video},
};
use crate::m68k::{Bus, M68k};

mod output;
mod slots;
#[cfg(test)]
mod tests;

/// Main processor diagnostics, not an audio/video frame or a save state.
#[derive(Debug, PartialEq, Eq)]
pub struct Boundary {
    /// A watchdog restart occurred after input sampling this frame.
    pub watchdog_reset: bool,
    /// Absolute CPU cycles, including instruction overshoot.
    pub cycles: u64,
    /// Next program counter.
    pub pc: u32,
    /// Active stack pointer.
    pub stack: u32,
    /// Z80 T-states, including instruction overshoot.
    pub sound_cycles: u64,
    /// Z80 program counter at the boundary.
    pub sound_pc: u16,
    /// Last issued sound command and main CPU timestamp, if any.
    pub command: Option<(u64, u8)>,
    /// Number of sound reply reads so far.
    pub reply_reads: u64,
}

/// MVS motherboard. Direct diagnostic construction uses the verification epoch.
pub struct Boot {
    cpu: M68k,
    bus: MainBus,
    start: u64,
}

impl Boot {
    pub(crate) fn set(&self) -> &'static str {
        self.bus.cartridge(0).expect("occupied first slot").set
    }

    pub(crate) fn save(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        w.write(&self.start)?;
        w.write(&self.cpu)?;
        w.write(&self.bus.program.board_vectors)?;
        w.write(&self.bus.writable)?;
        w.write(&self.bus.watchdog)?;
        w.write(&self.bus.reply_reads)?;
        w.write(&self.bus.command.is_some())?;
        let (at, value) = self.bus.command.unwrap_or_default();
        w.write(&at)?;
        w.write(&value)?;
        w.bytes(&self.bus.ram)?;
        self.bus.calendar.save(w)?;
        self.bus.video.save(w)?;
        self.bus.sound.ready().save(w)?;
        // Use one byte of trailing padding. A non-switchable window always
        // encodes zero, preserving the original fixed-size snapshots.
        w.write(&self.bus.program.bank)?;
        w.write(&(self.bus.card as u8))?;
        self.bus.cabinet.save(w)?;
        self.bus.save_slots(w)?;
        w.write(&self.bus.program.bios_index)?;
        self.bus.video.save_extra(w)?;
        if self.panel() == Panel::Gambling && self.bus.card == Card::Absent {
            w.write(&self.bus.unmounted_head)?;
        }
        w.write(&self.bus.led_latch)?;
        self.bus.save_protection(w)?;
        // An empty slot holds the Z80 until a reset lets it go.
        if self.bus.empty() && !self.bus.sound.ready().bus_request() {
            w.write(&true)?;
        }
        Ok(())
    }

    /// Room that these cartridges need in a snapshot beyond any other's.
    pub(crate) fn extra_state(&self) -> usize {
        self.bus.cartridge_ram()
    }

    pub(crate) fn restore(
        &mut self,
        mut r: Reader<'_>,
        size: usize,
        already_presenting: bool,
    ) -> Result<(), CoreError> {
        let start = r.read::<u64>()?;
        let cpu = r.read::<M68k>()?;
        let vectors = r.read()?;
        let writable = r.read()?;
        let watchdog = r.read::<u64>()?;
        let reply_reads = r.read::<u64>()?;
        let has_command = r.read::<bool>()?;
        let at = r.read::<u64>()?;
        let value = r.read::<u8>()?;
        if !start.is_multiple_of(FRAME)
            || start > i64::MAX as u64
            || (start == 0 && (already_presenting || cpu.ticks != 0))
            || !(start..=start + LINE).contains(&cpu.ticks)
            || watchdog > 10 * FRAME
            || reply_reads > i64::MAX as u64
            || at > cpu.ticks
            || (!has_command && (at != 0 || value != 0))
        {
            return Err("invalid MVS frame boundary".into());
        }
        let ram = r.bytes(self.bus.ram.len())?;
        let calendar = Calendar::load(&mut r, cpu.ticks)?;
        let mut video = Video::load(&mut r, self.bus.program.graphics.width, start)?;
        let sound = Sound::load(&mut r, start / 3)?;
        let bank = r.read::<u8>()?;
        if r.read::<u8>()? != self.bus.card as u8 {
            return Err("MVS memory card configuration mismatch".into());
        }
        let cabinet = self.bus.cabinet.decode(&mut r)?;
        let (selected, resident) = self.bus.decode_slots(&mut r)?;
        if r.read::<u8>()? != self.bus.program.bios_index {
            return Err("MVS BIOS mismatch".into());
        }
        video.load_extra(&mut r)?;
        let unmounted_head = if self.panel() == Panel::Gambling && self.bus.card == Card::Absent {
            r.read()?
        } else {
            0
        };
        let led_latch = r.read()?;
        let protection = self.bus.decode_protection(&mut r)?;
        let released = selected != resident && r.read()?;
        if !self
            .bus
            .cartridge(resident)
            .is_some_and(|p| p.valid_bank(bank))
            || (selected != resident && bank != 0)
            || (start == 0 && (bank != 0 || selected != 0))
        {
            return Err("invalid MVS program mapping".into());
        }
        if r.bytes(size - r.position())?.iter().any(|&v| v != 0) {
            return Err("nonzero MVS snapshot padding".into());
        }
        r.finish()?;

        // No fallible work beyond this point. Keep the loaded media and host
        // storage. The next frame supplies new inputs and imports backup RAM.
        self.start = start;
        self.cpu = cpu;
        self.bus.cabinet = cabinet;
        self.bus.unmounted_head = unmounted_head;
        self.bus.led_latch = led_latch;
        self.bus.writable = writable;
        self.bus.watchdog = watchdog;
        self.bus.reply_reads = reply_reads;
        self.bus.command = has_command.then_some((at, value));
        self.bus.kick = None;
        self.bus.ram.copy_from_slice(ram);
        self.bus.calendar = calendar;
        self.bus.video = video;
        self.bus.sound.access().install(sound);
        self.bus.bind(selected, resident);
        if released {
            self.bus.sound.access().set_bus_request(false);
        }
        self.bus
            .sound
            .access()
            .select_board_rom(self.bus.video.board_text);
        self.bus.program.board_vectors = vectors;
        self.bus.install_protection(protection);
        self.bus.program.set_bank(bank);
        Ok(())
    }
}

impl Boot {
    /// Start at the actual BIOS vectors, not a host-supplied register snapshot.
    pub fn verification(mut program: ProgramBus) -> Self {
        program.reset_mapping();
        let mut bus = MainBus::new(program);
        let mut cpu = M68k::default();
        cpu.reset(&mut bus);
        Self { cpu, bus, start: 0 }
    }

    pub(crate) fn set_panel(&mut self, panel: Panel) {
        self.bus.cabinet.panel = panel;
        self.bus.cabinet.reset();
        self.mount_card(self.bus.card);
    }

    /// The controls of the only cartridge. A rack has two plain sticks.
    pub(crate) fn own_panel(&self) -> Panel {
        if self.bus.capacity() == 1 {
            self.bus.program.panel
        } else {
            Panel::Standard
        }
    }

    /// Contacts supplied to the latest frame.
    pub(crate) fn input(&self) -> Inputs {
        self.bus.input
    }

    pub(crate) fn panel(&self) -> Panel {
        self.bus.cabinet.panel
    }

    pub(crate) fn mount_card(&mut self, card: Card) {
        // A JAMMA board has no card connector.
        let card = if self.bus.program.dedicated {
            Card::Absent
        } else {
            card
        };
        self.bus.card = card;
        let extra = if self.panel() == Panel::Gambling {
            0x2000
        } else {
            0
        };
        self.bus.backup.resize(card.storage_bytes() + extra, 0);
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        self.bus.backup.len()
    }

    pub(crate) fn backup(&mut self) -> &mut [u8] {
        &mut self.bus.backup
    }

    pub(crate) fn set_utc(&mut self, seconds: u64) -> Result<(), &'static str> {
        self.bus.calendar.set_utc(seconds)
    }

    pub(crate) fn reset(&mut self) {
        // Only the host reset branch in NeoFrame clears work RAM.
        self.bus.ram.fill(0);
        self.bus.cabinet.reset();
        self.reset_devices();
    }

    fn reset_devices(&mut self) {
        self.bus.program.reset_mapping();
        self.bus.writable = false;
        self.bus.video.reset();
        let occupied = !self.bus.empty();
        self.bus
            .sound
            .access()
            .reset(self.start / 3, self.cpu.ticks, occupied);
        self.bus.command = None;
        self.bus.reply_reads = 0;
        self.bus.watchdog = 0;
        self.bus.kick = None;
        self.bus.calendar.rebase(self.start);
        self.cpu.ticks = self.start;
        self.cpu.reset(&mut self.bus);
    }

    /// FBNeo's little-endian word backing as exposed by the system RAM channel.
    pub fn system_ram(&self) -> &[u8] {
        &self.bus.ram
    }

    /// Current board raster, tightly packed XRGB8888, 224 rows.
    /// This is not a presentation event: the frontend can skip a frame.
    pub fn screen(&self) -> (usize, &[u32]) {
        (self.bus.program.graphics.width, &self.bus.video.pixels)
    }

    /// Latest stereo segment at the verification profile's requested 48 kHz.
    pub fn audio(&self) -> &[[i16; 2]] {
        self.bus.sound.ready().audio()
    }

    /// Run a full 264-line interval, carrying excess cycles across boundaries.
    ///
    /// # Errors
    /// Stops on a stalled processor.
    pub fn advance(&mut self, input: Inputs) -> Result<Boundary, String> {
        self.bus.input = input;
        self.bus.cabinet.sample(&input);
        let watchdog_reset = self.bus.watchdog > 8 * FRAME;
        if watchdog_reset {
            self.bus.cabinet.watchdog_reset();
            self.reset_devices();
        }
        self.bus.sound.start_frame(self.start + FRAME);
        if let Err(error) = self.run_display() {
            self.bus.sound.access();
            self.bus.renderer.cancel();
            return Err(error);
        }
        self.bus
            .renderer
            .finish(&mut self.bus.video, &self.bus.program.graphics);
        self.bus.sound.finish(self.start + FRAME);
        // The pin accumulates SekTotalCycles (including carry), but a kick
        // subtracts the elapsed part of this frame before it is charged.
        if let Some(kick) = self.bus.kick.take() {
            self.bus.watchdog = self.cpu.ticks - kick;
        } else {
            self.bus.watchdog += self.cpu.ticks - self.start;
        }
        self.start += FRAME;
        self.bus.video.vblank(self.start);
        let (sound_cycles, sound_pc) = self.bus.sound.ready().position();
        self.bus.calendar.advance(self.cpu.ticks);
        Ok(Boundary {
            watchdog_reset,
            cycles: self.cpu.ticks,
            pc: self.cpu.pc(),
            stack: self.cpu.stack(),
            sound_cycles,
            sound_pc,
            command: self.bus.command,
            reply_reads: self.bus.reply_reads,
        })
    }

    fn run_display(&mut self) -> Result<(), String> {
        self.run_to(self.start + 16 * LINE)?;
        self.bus.video.line_zero();
        self.bus.sound.after_blank(self.start + FRAME);
        self.run_to(self.start + 40 * LINE)?;
        self.bus.video.begin_frame(&self.bus.program.graphics);
        self.bus.renderer.schedule(self.start, &self.bus.video);
        self.bus.sound.at_display(self.start + FRAME);
        self.run_to(self.start + FRAME)
    }

    fn run_to(&mut self, until: u64) -> Result<(), String> {
        let mut hot = crate::m68k::BackEdge::default();
        while self.cpu.ticks < until {
            let before = self.cpu.ticks;
            if self.bus.video.poll(before) && before >= self.start + 40 * LINE {
                self.bus.video.raster(&self.bus.program.graphics, before);
            }
            self.bus.segment = self.bus.video.segment_end(until);
            self.bus.run_end = self
                .bus
                .video
                .deadline()
                .filter(|&due| due > before)
                .map_or(self.bus.segment, |due| due.min(self.bus.segment));
            let end = self.bus.run_end;
            self.cpu.run_cached(&mut self.bus, end, &mut hot);
            #[cfg(feature = "profile")]
            crate::profile::count(|w| w.slices += 1);
            if self.cpu.ticks <= before {
                return Err("68000 failed to advance".into());
            }
        }
        Ok(())
    }
}

struct MainBus {
    program: ProgramBus,
    slots: slots::Slots,
    ram: Vec<u8>,
    // Host-owned save region: SRAM, optional 8 KiB extension, then card.
    backup: Vec<u8>,
    // RAMIndex reserves the card even when its connector is disabled.
    // Only the first word is reachable by an aligned long past NeoNVRAM2.
    unmounted_head: u16,
    card: Card,
    writable: bool,
    input: Inputs,
    cabinet: Cabinet,
    led_latch: u8,
    video: Video,
    renderer: Renderer,
    calendar: Calendar,
    sound: output::SoundLane,
    command: Option<(u64, u8)>,
    reply_reads: u64,
    watchdog: u64,
    kick: Option<u64>,
    // Transient SekRun budgets, rebuilt on every scheduler entry.
    segment: u64,
    run_end: u64,
}

impl MainBus {
    fn new(mut program: ProgramBus) -> Self {
        program.graphics.configure(program.set);
        let width = program.graphics.width;
        let mut sound = Sound::with_sample_roms(
            std::mem::take(&mut program.sound),
            std::mem::take(&mut program.samples),
            program.delta.take(),
        );
        sound.mount_sm1(std::mem::take(&mut program.sm1));
        Self {
            sound: output::SoundLane::new(sound),
            program,
            slots: slots::Slots::default(),
            ram: vec![0; 65536],
            backup: vec![0; Card::Absent.storage_bytes()],
            unmounted_head: 0,
            card: Card::Absent,
            writable: false,
            input: Inputs::default(),
            cabinet: Cabinet::default(),
            led_latch: 0,
            video: Video::new(width),
            renderer: Renderer::default(),
            calendar: Calendar::verification(),
            command: None,
            reply_reads: 0,
            watchdog: 0,
            kick: None,
            segment: 0,
            run_end: 0,
        }
    }

    #[inline(never)]
    fn fetch_other(&mut self, at: u64, addr: u32) -> u16 {
        if (0xc00080..0xc80000).contains(&addr) && addr & 1 == 0 {
            let i = (addr as usize - 0xc00000) >> 1;
            return u16::from_le_bytes(self.program.bios.as_chunks::<2>().0[i]);
        }
        // Only the first 8 KiB of the gambling overlay is also MAP_FETCH.
        if (0x200000..0x300000).contains(&addr)
            && addr & 1 == 0
            && !self.program.empty
            && (addr >= 0x202000 || !self.gambling())
            && !self.program.guards_fetch(addr)
        {
            return self.program.cart_word(self.program.bank_offset(addr));
        }
        self.read16(at, addr)
    }

    #[inline(never)]
    fn read_other(&mut self, at: u64, addr: u32) -> u16 {
        if (0x200000..=0x2fffff).contains(&addr) && self.gambling() {
            return match addr {
                0x200000..=0x201fff => {
                    u16::from_be_bytes([self.read8(at, addr), self.read8(at, addr + 1)])
                }
                0x280000 => u16::from(!self.input.coins),
                0x2c0000 => 3,
                _ => 0xffff,
            };
        }
        if self.program.guards_read(addr) {
            return self.program.guarded_read(&self.ram, addr);
        }
        if (0x200000..0x300000).contains(&addr) && addr & 1 == 0 && !self.program.empty {
            return self.program.cart_word(self.program.bank_offset(addr));
        }
        if let Some(word) = self.program.read_word(addr) {
            return word;
        }
        if (0x3c0000..=0x3dffff).contains(&addr) {
            return self.video.read(at, addr);
        }
        let addr = match addr {
            0x300000..=0x31ffff | 0x340000..=0x35ffff | 0x380000..=0x39ffff => addr & !1,
            // The first address selects one handler for both bytes, so an odd
            // word at the end of a region cannot reach the next device.
            0x37ffff | 0x3bffff | 0x3fffff | 0x41ffff | 0xcfffff | 0xffffff => return 0xffff,
            0x0fffff | 0x2fffff if self.program.empty => return 0xffff,
            0xbfffff => {
                let card = |at| self.card.read(&self.backup, at);
                return u16::from_be_bytes([card(addr), card(addr + 1)]);
            }
            _ => addr,
        };
        u16::from_be_bytes([self.read8(at, addr), self.read8(at, addr + 1)])
    }

    #[inline(never)]
    fn write_other(&mut self, at: u64, addr: u32, value: u16) {
        if (0x3c0000..=0x3dffff).contains(&addr) {
            self.video_write(at, addr, value);
        } else if (0xd00000..=0xdfffff).contains(&addr) {
            if self.writable {
                let offset = addr as usize & 0xffff;
                for (slot, byte) in self.backup[offset..].iter_mut().zip(value.to_le_bytes()) {
                    *slot = byte;
                }
            }
        } else if (0x400000..=0x7fffff).contains(&addr) {
            let [hi, lo] = value.to_be_bytes();
            self.video.paint(addr as usize & !1, hi);
            self.video.paint(addr as usize | 1, lo);
        } else if (0x200000..=0x2fffff).contains(&addr) && (addr >= 0x2ffff0 || !self.gambling()) {
            self.program.write_window(addr, value, true);
        } else {
            let [hi, lo] = value.to_be_bytes();
            self.write8(at, addr, hi);
            match addr {
                // As for reads, the first address selects the handler.
                0x0fffff | 0x3bffff | 0x3fffff | 0xcfffff => {}
                0xbfffff => self.card.write(&mut self.backup, addr + 1, lo),
                _ => self.write8(at, addr + 1, lo),
            }
        }
    }

    #[inline(never)]
    fn read_byte_other(&mut self, at: u64, addr: u32) -> u8 {
        let offset = (addr as usize & 0xffff) ^ 1;
        let high = addr & 1 == 0;
        match addr {
            0x200000..=0x201fff if self.gambling() => self.backup[0x10000 + offset],
            0x202000..=0x2fffff if self.gambling() => match addr {
                0x280001 => !self.input.coins,
                0x2c0001 => 3,
                _ => 0xff,
            },
            _ if self.program.guards_read(addr) => self.program.guarded_read_byte(&self.ram, addr),
            0x800000..=0xbfffff => self.card.read(&self.backup, addr),
            0xd00000..=0xdfffff => self.backup[offset],
            0x300000..=0x31ffff => match addr & 255 {
                0 => self.cabinet.stick(&self.input, 0),
                offset => self
                    .cabinet
                    .switches(&self.input, offset as u8, self.capacity()),
            },
            // vliner_timing answers for the first page of a V-Liner.
            0x320002..=0x3203ff if self.program.no_coins => 0xff,
            0x320000..=0x33ffff if high => {
                self.reply_reads += 1;
                self.sound.access().reply(at)
            }
            0x320000..=0x33ffff => (self.calendar.read(at) << 6) | self.coins(addr),
            0x340000..=0x35ffff if high => self.cabinet.stick(&self.input, 1),
            0x380000..=0x39ffff if high => self.cabinet.buttons(&self.input, self.card.contacts()),
            0x3c0000..=0x3dffff if high => (self.video.read(at, addr) >> 8) as u8,
            0x400000..=0x401fff | 0x420000..=0x7fffff => self.video.color(addr as usize),
            _ => self
                .program
                .read_word(addr & !1)
                .unwrap_or(0xffff)
                .to_be_bytes()[addr as usize & 1],
        }
    }

    #[inline(never)]
    fn write_byte_other(&mut self, at: u64, addr: u32, value: u8) {
        let offset = (addr as usize & 0xffff) ^ 1;
        match addr {
            0x200000..=0x201fff if self.gambling() => self.backup[0x10000 + offset] = value,
            0x200000..=0x2fffff => self.program.write_window(addr, value.into(), false),
            0x800000..=0xbfffff => self.card.write(&mut self.backup, addr, value),
            0xd00000..=0xdfffff if self.writable => self.backup[offset] = value,
            0x300000..=0x30ffff if addr & 1 != 0 => self.kick = Some(at),
            0x320000..=0x32ffff if addr & 1 == 0 => {
                self.command = Some((at, value));
                self.sound.access().command(at, value);
            }
            0x380000..=0x38ffff if addr & 0xff == 0x21 => {
                self.select_slot(at, value);
            }
            // WriteIO1 latches the inverted byte. The pin disables the
            // separate display strobe and does not clear the latch on reset.
            0x380000..=0x38ffff if addr & 0xff == 0x41 => self.led_latch = !value,
            0x380000..=0x38ffff if addr & 0x7f == 0x51 => self.calendar.write(at, value),
            0x380000..=0x38ffff => self.cabinet.write(addr as u8, value),
            0x3a0000..=0x3affff => self.strobe(addr),
            0x3c0000..=0x3dffff => {
                self.video.dirty = true;
                if addr & 1 == 0 {
                    self.video_write(at, addr, u16::from_be_bytes([value; 2]));
                }
            }
            0x400000..=0x7fffff => self.video.paint(addr as usize, value),
            _ => {}
        }
    }

    fn gambling(&self) -> bool {
        self.cabinet.panel == Panel::Gambling && !self.program.empty
    }

    fn coins(&self, addr: u32) -> u8 {
        if self.program.no_coins && addr == 0x320001 {
            0x3f
        } else {
            self.cabinet.coins(&self.input, self.capacity())
        }
    }

    // FBNeo maps some devices for data only, over the program.
    fn fetches_around(&self, addr: u32) -> bool {
        ((0x202000..=0x2fffff).contains(&addr) && self.gambling())
            || (self.program.guards_read(addr) && !self.program.guards_fetch(addr))
    }

    fn video_write(&mut self, at: u64, addr: u32, value: u16) {
        let adjust = self.video.adjusts_run(addr, value);
        self.video.write(at, addr, value);
        if adjust && let Some(due) = self.video.deadline() {
            // The adjustment is relative to the segment, even when another
            // pending timer has already shortened this execute call.
            self.run_end = self
                .run_end
                .saturating_sub(self.segment.saturating_sub(due));
        }
    }

    fn strobe(&mut self, addr: u32) {
        match addr & 31 {
            1 | 17 => self.video.shadow(addr & 16 != 0),
            3 | 19 => {
                self.program.vector_strobe(addr);
            }
            11 | 27 => {
                self.video.board_text = addr & 16 == 0;
                self.sound.access().select_board_rom(self.video.board_text);
            }
            13 | 29 => self.writable = addr & 16 != 0,
            15 | 31 => self.video.select(usize::from(addr & 16 == 0)),
            _ => {}
        }
    }
}

impl Bus for MainBus {
    fn trace_key(&self) -> Option<u8> {
        (!self.program.empty).then(|| self.resident() | self.program.revision() << 4)
    }

    fn trace_word(&self, addr: u32) -> Option<u16> {
        if (super::VECTOR_BYTES..0x100000).contains(&addr) && !self.program.empty {
            self.program.read_word(addr)
        } else {
            None
        }
    }

    fn trace_data(&self, addr: u32, bytes: u32) -> bool {
        (0x100000..0x200000).contains(&addr)
            && (bytes == 1 || addr & 1 == 0 && (addr & 0xffff) + bytes <= 0x10000)
    }

    fn stable_word(&self, addr: u32) -> Option<u16> {
        if addr & 1 != 0 {
            return None;
        }
        match addr {
            0x100000..=0x1fffff => {
                let i = addr as usize & 0xffff;
                Some(u16::from_le_bytes([self.ram[i], self.ram[i + 1]]))
            }
            0..=0x0fffff | 0xc00000..=0xc7ffff => self.program.read_word(addr),
            _ => None,
        }
    }

    fn stream_port(&self, addr: u32) -> bool {
        (0x3c0000..0x3e0000).contains(&addr) && addr & 15 == 2
    }
    fn stream_write(&mut self, at: u64, _addr: u32, value: u16) {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[7] += 1);
        self.video.write(at, 2, value);
    }

    fn stable_input(&self, addr: u32) -> Option<(u8, u64)> {
        if !(0x320000..=0x33ffff).contains(&addr)
            || addr & 1 == 0
            || (self.program.no_coins && (0x320002..=0x3203ff).contains(&addr))
        {
            return None;
        }
        let (pins, until) = self.calendar.stable_pins()?;
        Some(((pins << 6) | self.coins(addr), until))
    }

    fn repeat_strobe(&mut self, addr: u32, last: u64) -> Option<()> {
        if !(0x300000..=0x30ffff).contains(&addr) || addr & 1 == 0 {
            return None;
        }
        self.kick = Some(last);
        Some(())
    }

    fn checkpoint(&self) -> u64 {
        self.renderer.due
    }
    fn on_checkpoint(&mut self) {
        self.renderer.start(&self.video, &self.program.graphics);
    }

    fn adjusted_end(&self, _: u64) -> u64 {
        self.run_end
    }

    fn irq(&self) -> u8 {
        self.video.level
    }

    // Device acknowledge is a separate software write to the video controller.
    fn acknowledge(&mut self, _level: u8) {}

    #[inline(always)]
    fn read8(&mut self, at: u64, addr: u32) -> u8 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[3] += 1);
        let addr = addr & 0xffffff;
        let offset = (addr as usize & 0xffff) ^ 1;
        if (0x100000..=0x1fffff).contains(&addr) {
            return self.ram[offset];
        }
        self.read_byte_other(at, addr)
    }

    #[inline(always)]
    fn read16(&mut self, at: u64, addr: u32) -> u16 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[4] += 1);
        let addr = addr & 0xffffff;
        if (0x100000..=0x1fffff).contains(&addr) && addr & 1 == 0 {
            let i = addr as usize & 0xffff;
            return u16::from_le_bytes(self.ram.as_chunks::<2>().0[i >> 1]);
        }
        if (super::VECTOR_BYTES..0x100000).contains(&addr) && addr & 1 == 0 && !self.program.empty {
            return u16::from_le_bytes(self.program.cart.as_chunks::<2>().0[addr as usize >> 1]);
        }
        self.read_other(at, addr)
    }

    // NeoMapActiveCartridge installs only MAP_READ on the gambling
    // input aperture. Program fetches keep the underlying cartridge map.
    fn fetch8(&mut self, at: u64, addr: u32) -> u8 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[0] += 1);
        let addr = addr & 0xffffff;
        if self.fetches_around(addr) {
            return self
                .program
                .read_word(addr & !1)
                .unwrap_or(0xffff)
                .to_be_bytes()[addr as usize & 1];
        }
        self.read8(at, addr)
    }

    #[inline(always)]
    fn fetch16(&mut self, at: u64, addr: u32) -> u16 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[1] += 1);
        let addr = addr & 0xffffff;
        // Most prefetches are aligned and outside either vector overlay.
        // Keep the data-port decoder off that path, including on refill.
        if (super::VECTOR_BYTES..0x100000).contains(&addr) && addr & 1 == 0 && !self.program.empty {
            return u16::from_le_bytes(self.program.cart.as_chunks::<2>().0[addr as usize >> 1]);
        }
        self.fetch_other(at, addr)
    }

    fn fetch32(&mut self, at: u64, addr: u32) -> u32 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[2] += 1);
        let addr = addr & 0xffffff;
        if self.fetches_around(addr)
            && let Some(long) = self.program.rom_long(addr)
        {
            return long;
        }
        self.read32(at, addr)
    }

    fn read32(&mut self, at: u64, addr: u32) -> u32 {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[5] += 1);
        let addr = addr & 0xffffff;
        if (0x100000..=0x1fffff).contains(&addr) && addr & 1 == 0 && addr & 0xffff != 0xfffe {
            let i = addr as usize & 0xffff;
            return u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap()).rotate_left(16);
        }
        if (0x200000..=0x2fffff).contains(&addr) && self.gambling() {
            let hi = self.read16(at, addr);
            let lo = match addr {
                0x201ffe => self
                    .backup
                    .get(0x12000..0x12002)
                    .map_or(self.unmounted_head, |b| u16::from_le_bytes([b[0], b[1]])),
                0x2ffffe..=0x2fffff => 0xffff,
                _ => self.read16(at, addr + 2),
            };
            return u32::from(hi) << 16 | u32::from(lo);
        }
        if self.program.guards_read(addr) {
            // One device answers both words, even past the end of its page.
            let hi = self.program.guarded_read(&self.ram, addr);
            let lo = self.program.guarded_read(&self.ram, addr + 2);
            return u32::from(hi) << 16 | u32::from(lo);
        }
        if let Some(long) = self.program.rom_long(addr) {
            return long;
        }
        // Sek direct odd accesses redispatch individual bytes. Handler
        // accesses keep their original device even when crossing a page.
        if (0x800000..=0xbfffff).contains(&addr) {
            return u32::from_be_bytes(std::array::from_fn(|i| {
                self.card.read(&self.backup, addr + i as u32)
            }));
        }
        let hi = self.read16(at, addr);
        let lo = match addr {
            0x100000..=0x1fffff if addr & 0xffff == 0xfffe => {
                let bytes = self.sound.access().ram_head();
                u16::from_le_bytes([bytes[0], bytes[1]])
            }
            0xd00000..=0xdfffff if addr & 0xffff == 0xfffe => self
                .backup
                .get(0x10000..0x10002)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            0x400000..=0x401fff | 0x420000..=0x7fffff if addr & 0x1fff == 0x1ffe => {
                self.video.after_palette(addr)
            }
            0x3c0000..=0x3dffff => self.video.read(at, addr + 2),
            0x0ffffe..=0x0fffff if self.program.empty => 0xffff,
            // Off the end of direct memory, each byte finds its own device.
            0x2fffff if !self.program.empty => {
                u16::from_be_bytes([self.read8(at, addr + 2), self.read8(at, addr + 3)])
            }
            0x3bfffe..=0x3bffff
            | 0x3ffffe..=0x3fffff
            | 0x41fffe..=0x41ffff
            | 0xcffffe..=0xcfffff
            | 0xfffffe..=0xffffff => 0xffff,
            _ => self.read16(at, addr + 2),
        };
        u32::from(hi) << 16 | u32::from(lo)
    }

    #[inline(always)]
    fn write8(&mut self, at: u64, addr: u32, value: u8) {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[6] += 1);
        let addr = addr & 0xffffff;
        let offset = (addr as usize & 0xffff) ^ 1;
        if (0x100000..=0x1fffff).contains(&addr) {
            self.ram[offset] = value;
            return;
        }
        self.write_byte_other(at, addr, value)
    }

    #[inline(always)]
    fn write16(&mut self, at: u64, addr: u32, value: u16) {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[7] += 1);
        let addr = addr & 0xffffff;
        if (0x100000..=0x1fffff).contains(&addr) && addr & 1 == 0 {
            let i = addr as usize & 0xffff;
            self.ram[i..i + 2].copy_from_slice(&value.to_le_bytes());
        } else {
            self.write_other(at, addr, value);
        }
    }

    fn write32(&mut self, at: u64, addr: u32, value: u32) {
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.bus[8] += 1);
        let addr = addr & 0xffffff;
        if (0x100000..=0x1fffff).contains(&addr) && addr & 1 == 0 && addr & 0xffff != 0xfffe {
            let i = addr as usize & 0xffff;
            self.ram[i..i + 4].copy_from_slice(&value.rotate_left(16).to_le_bytes());
            return;
        }
        if (0x800000..=0xbfffff).contains(&addr) {
            for (i, byte) in value.to_be_bytes().into_iter().enumerate() {
                self.card.write(&mut self.backup, addr + i as u32, byte);
            }
            return;
        }
        self.write16(at, addr, (value >> 16) as u16);
        let lo = value as u16;
        match addr {
            0x100000..=0x1fffff if addr & 0xffff == 0xfffe => self
                .sound
                .access()
                .ram_head()
                .copy_from_slice(&lo.to_le_bytes()),
            0x201ffe if self.gambling() => {
                if let Some(bytes) = self.backup.get_mut(0x12000..0x12002) {
                    bytes.copy_from_slice(&lo.to_le_bytes());
                } else {
                    self.unmounted_head = lo;
                }
            }
            0x2ffffe..=0x2fffff
                if !self.program.empty
                    && (self.program.cart.len() > super::BANK
                        || self.program.guards_read(addr)) =>
            {
                self.program.write_window(addr + 2, lo, true);
            }
            0x3dfffe..=0x3dffff => self.video_write(at, addr + 2, lo),
            0x7ffffe..=0x7fffff => self.write16(at, 0x400000, lo),
            0xdffffe..=0xdfffff => self.write16(at, 0xd00000 | ((addr + 2) & 0xffff), lo),
            0x0ffffe..=0x0fffff
            | 0x3bfffe..=0x3bffff
            | 0x3ffffe..=0x3fffff
            | 0xcffffe..=0xcfffff => {}
            _ => self.write16(at, addr + 2, lo),
        }
    }
}
