//! MVS sound bus, FBNeo 88e7f4a5 neo_run.cpp: NeoZ80SetBank*,
//! neogeoZ80In/Out, SendSoundCommand and neogeoSynchroniseZ80. The selected
//! MVS Europe/Asia v6 board (BIOS index 0) never maps the SM1 sound BIOS.

use std::sync::Arc;

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

use super::ym::Ym;
use crate::z80::{Bus, Z80};

#[derive(Clone)]
pub(super) struct Sound {
    cpu: Z80,
    bus: Ports,
    bus_request: bool, // Derived from the slot mapping, not serialized.
}

impl Ports {
    registers!(latch, pending, reply, nmi_enabled);

    fn new(rom: Vec<u8>, ym: Ym) -> Self {
        Self {
            rom: Arc::new(rom),
            sm1: Arc::default(),
            board_rom: false,
            banks: INITIAL_BANKS,
            ram: [0; 0x800],
            modified: false,
            latch: 0,
            pending: false,
            reply: 0,
            nmi_enabled: false,
            ym,
        }
    }
}

impl Sound {
    pub(super) fn save(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        w.write(&self.cpu)?;
        self.bus.save_registers(w)?;
        w.bytes(&self.bus.ram)?;
        w.write(&self.bus.banks.map(|v| v as u32))?;
        self.bus.ym.save(w)
    }

    pub(super) fn load(r: &mut Reader<'_>, start: u64) -> Result<Self, CoreError> {
        let cpu = r.read::<Z80>()?;
        // A dispatch may include a full address space of DD/FD prefixes.
        if (start == 0 && cpu.ticks != 0) || !(start..=start + 4 * 65536 + 256).contains(&cpu.ticks)
        {
            return Err("invalid MVS sound clock".into());
        }
        let mut bus = Ports::new(Vec::new(), Ym::with_rom(Vec::new()));
        bus.load_registers(r)?;
        r.bytes_into(&mut bus.ram)?;
        bus.banks = r.read::<[u32; 4]>()?.map(|v| v as usize);
        for (i, &base) in bus.banks.iter().enumerate() {
            if base >= 0x40000 || !base.is_multiple_of(0x800 << i) {
                return Err("invalid MVS Z80 bank".into());
            }
        }
        bus.ym.load(r, start, cpu.ticks)?;
        Ok(Self {
            cpu,
            bus,
            bus_request: false,
        })
    }

    pub(super) fn install(&mut self, mut decoded: Self) {
        std::mem::swap(&mut self.bus.rom, &mut decoded.bus.rom);
        std::mem::swap(&mut self.bus.sm1, &mut decoded.bus.sm1);
        self.bus.ym.swap_rom(&mut decoded.bus.ym);
        *self = decoded;
    }
}

impl Sound {
    #[cfg(test)]
    pub(super) fn new(rom: Vec<u8>, samples: Vec<u8>) -> Self {
        Self::with_sample_roms(rom, samples, None)
    }

    /// Without a dedicated ADPCM-B region Delta-T shares ADPCM-A's ROM.
    pub(super) fn with_sample_roms(
        mut rom: Vec<u8>,
        samples: Vec<u8>,
        delta: Option<Vec<u8>>,
    ) -> Self {
        // The M1 chip occupies the beginning of a zero-filled cartridge ROM
        // allocation. A bank beyond the chip is not a wrap to bank zero.
        rom.resize(M1_SIZE, 0);
        let mut cpu = Z80::default();
        cpu.reset();
        let mut ym = Ym::with_sample_roms(samples, delta);
        ym.reset(0);
        let bus = Ports::new(rom, ym);
        Self {
            cpu,
            bus,
            bus_request: false,
        }
    }

    /// The board synchronizes before exchanging slots and remaps banks after.
    /// The active cartridge has empty buffers while Sound owns its ROMs.
    pub(super) fn exchange_roms(&mut self, program: &mut super::ProgramBus) {
        if !program.sound.is_empty() && program.sound.len() < M1_SIZE {
            program.sound.resize(M1_SIZE, 0);
        }
        std::mem::swap(Arc::make_mut(&mut self.bus.rom), &mut program.sound);
        self.bus
            .ym
            .exchange_roms(&mut program.samples, &mut program.delta);
    }

    pub(super) fn mount_sm1(&mut self, mut rom: Vec<u8>) {
        if !rom.is_empty() {
            rom.resize(0x8000, 0);
        }
        self.bus.sm1 = Arc::new(rom);
    }

    pub(super) fn select_board_rom(&mut self, enabled: bool) {
        self.bus.board_rom = enabled && !self.bus.sm1.is_empty();
    }

    pub(super) fn bus_request(&self) -> bool {
        self.bus_request
    }

    pub(super) fn set_bus_request(&mut self, held: bool) {
        self.bus_request = held;
    }

    // RAMIndex places Z80 RAM immediately after the 68000 work RAM.
    pub(super) fn ram_head(&mut self) -> &mut [u8] {
        &mut self.bus.ram[..2]
    }

    pub(super) fn reset(&mut self, at: u64, main_cycles: u64, occupied: bool) {
        // neogeoReset clears the port latches before remapping the cartridge.
        self.bus.board_rom = false;
        self.bus.latch = 0;
        self.bus.pending = false;
        self.bus.reply = 0;
        self.bus.nmi_enabled = false;
        // NeoMapActiveCartridge synchronizes *before* the CPU reset and
        // ZetNewFrame. Only a lagging Z80 re-enters the old frame's clock.
        if self.cpu.ticks < main_cycles / 3 {
            self.bus.ym.resume_previous_frame(super::video::FRAME / 3);
            self.sync(main_cycles);
        }
        self.cpu.reset();
        self.cpu.ticks = at;
        // neogeoReset lets the Z80 run even on an empty slot, where it keeps
        // the last cartridge's program and banks.
        self.bus_request = false;
        if occupied {
            self.bus.banks = INITIAL_BANKS;
        }
        self.bus.ym.reset(at);
    }

    pub(super) fn position(&self) -> (u64, u16) {
        (self.cpu.ticks, self.cpu.pc())
    }

    pub(super) fn sync(&mut self, main_cycles: u64) {
        // 12 MHz : 4 MHz, with integer frame lengths in the same ratio.
        // Never rewind on a short poll after instruction overshoot.
        let target = main_cycles / 3;
        if self.cpu.ticks >= target {
            return;
        }
        if self.bus_request {
            // ZetRun charges the requested cycles without executing Z80 code.
            self.bus.ym.idle_until(target);
            self.cpu.ticks = target;
        } else {
            self.run_until(target);
            self.bus.ym.returned(self.cpu.ticks);
        }
    }

    fn run_until(&mut self, target: u64) {
        while self.cpu.ticks < target {
            self.bus.modified = false;
            let start = self.cpu.clone();
            let mut stable = true;
            for _ in 0..16 {
                stable = self.cpu.poll_step(&mut self.bus);
                self.bus.ym.advance(self.cpu.ticks);
                if self.cpu.ticks >= target {
                    return;
                }
                if !stable {
                    break;
                }
                if self.cpu.pc() == start.pc() && !self.bus.irq() {
                    if self.bus.modified {
                        break;
                    }
                    // Reads of M1 ROM and RAM are stable until the next
                    // main-CPU access. Never skip a YM timer boundary.
                    let budget =
                        (target - self.cpu.ticks).min(self.bus.ym.cycles_until_due(self.cpu.ticks));
                    let skipped = self.cpu.repeat_poll(start, budget);
                    if skipped != 0 {
                        #[cfg(feature = "profile")]
                        crate::profile::sound(|w| w.folded_cycles += skipped);
                        self.bus.ym.advance(self.cpu.ticks);
                    }
                    break;
                }
            }
            if !stable {
                if self.counted_poll(target) || self.cpu.ticks >= target {
                    continue;
                }
                // Avoid repeated probes in code doing useful work.
                for _ in 0..64 {
                    self.cpu.step(&mut self.bus);
                    self.bus.ym.advance(self.cpu.ticks);
                    if self.cpu.ticks >= target {
                        return;
                    }
                }
            }
        }
    }

    // INC/DEC ends the read-only probe. A following store can be a
    // heartbeat that the poll itself never observes.
    #[inline(never)]
    fn counted_poll(&mut self, target: u64) -> bool {
        let store = usize::from(self.cpu.pc());
        if self.bus.board_rom || !(4..0x7ffa).contains(&store) || self.bus.rom[store] != 0x32 {
            return false;
        }
        let head = store - 4;
        let bytes = &self.bus.rom[head..head + 10];
        let addr = u16::from_le_bytes([bytes[1], bytes[2]]);
        if addr < 0xf800
            || bytes[0] != 0x3a
            || !matches!(bytes[3], 0x3c | 0x3d)
            || bytes[1..3] != bytes[5..7]
            || bytes[7] != 0x3a
        {
            return false;
        }
        let dec = bytes[3] == 0x3d;
        // Align to the load without rewinding or assuming the preceding
        // instructions executed. Stop at any interrupt or control escape.
        for _ in 0..16 {
            if self.cpu.pc() as usize == head {
                break;
            }
            let op = self.cpu.step(&mut self.bus);
            self.bus.ym.advance(self.cpu.ticks);
            if self.cpu.ticks >= target || op.is_none() {
                return false;
            }
        }
        if self.cpu.pc() as usize != head || self.bus.board_rom {
            return false;
        }
        let start = self.cpu.clone();
        let mut compared = false;
        for i in 0..20 {
            let pc = usize::from(self.cpu.pc());
            if pc >= 0x7ffe {
                return false;
            }
            let Some(op) = self.cpu.step(&mut self.bus) else {
                self.bus.ym.advance(self.cpu.ticks);
                return false;
            };
            self.bus.ym.advance(self.cpu.ticks);
            if self.cpu.ticks >= target {
                return false;
            }
            // The reload after the store kills A, CP kills the INC flags
            // before any branch, and no fetch or load aliases the counter.
            if i >= 3 {
                match op {
                    0x3a if self.bus.rom[pc + 1..pc + 3] != addr.to_le_bytes() => (),
                    0x47 | 0x4f | 0x57 | 0x5f | 0x67 | 0x6f => (),
                    0xb8..=0xbd | 0xbf => compared = true,
                    0x20 | 0x28 | 0x30 | 0x38 if compared => (),
                    _ => return false,
                }
            }
            if self.cpu.pc() as usize == head && compared && !self.bus.irq() {
                let cycles = self.cpu.ticks - start.ticks;
                let budget =
                    (target - self.cpu.ticks).min(self.bus.ym.cycles_until_due(self.cpu.ticks));
                let skipped = self.cpu.repeat_poll(start, budget);
                if skipped != 0 {
                    let delta = (skipped / cycles) as u8;
                    let counter = &mut self.bus.ram[usize::from(addr - 0xf800)];
                    *counter = counter.wrapping_add(if dec { delta.wrapping_neg() } else { delta });
                    self.bus.ym.advance(self.cpu.ticks);
                    #[cfg(feature = "profile")]
                    crate::profile::sound(|w| w.folded_cycles += skipped);
                }
                return true;
            }
        }
        false
    }

    pub(super) fn finish(&mut self, main_cycles: u64) {
        self.sync(main_cycles);
        self.bus.ym.finish(main_cycles / 3);
    }

    pub(super) fn audio(&self) -> &[[i16; 2]] {
        self.bus.ym.audio()
    }

    pub(super) fn remap(&mut self, at: u64) {
        self.sync(at);
        self.bus.banks = INITIAL_BANKS;
    }

    pub(super) fn command(&mut self, at: u64, byte: u8) {
        self.sync(at);
        self.bus.latch = byte;
        self.bus.pending = true;
        if self.bus.nmi_enabled {
            self.cpu.nmi();
        }
    }

    pub(super) fn reply(&mut self, at: u64) -> u8 {
        self.sync(at);
        self.bus.reply & if self.bus.pending { 0x7f } else { 0xff }
    }
}

const M1_SIZE: usize = 0x80000;

// Ascending port order: 2, 4, 8 and 16 KiB windows.
const INITIAL_BANKS: [usize; 4] = [0xf000, 0xe000, 0xc000, 0x8000];

#[derive(Clone)]
struct Ports {
    rom: Arc<Vec<u8>>,
    sm1: Arc<Vec<u8>>,
    board_rom: bool,
    banks: [usize; 4],
    ram: [u8; 0x800],
    modified: bool,
    latch: u8,
    pending: bool,
    reply: u8,
    nmi_enabled: bool,
    ym: Ym,
}

impl Ports {
    #[inline(never)]
    fn fetch_split(&mut self, at: u64, addr: u16) -> u16 {
        u16::from_le_bytes([self.read(at, addr), self.read(at, addr.wrapping_add(1))])
    }

    // Keep the bank decoder out of the fixed M1 fetch path.
    #[inline(never)]
    fn read_mapped(&self, addr: usize) -> u8 {
        let index = match addr {
            0..0x8000 => return self.sm1[addr],
            0x8000..0xc000 => self.banks[3] + (addr & 0x3fff),
            0xc000..0xe000 => self.banks[2] + (addr & 0x1fff),
            0xe000..0xf000 => self.banks[1] + (addr & 0xfff),
            0xf000..0xf800 => self.banks[0] + (addr & 0x7ff),
            _ => return self.ram[addr & 0x7ff],
        };
        self.rom[index]
    }
}

impl Bus for Ports {
    fn irq(&self) -> bool {
        self.ym.irq()
    }

    #[inline(always)]
    fn read(&mut self, _at: u64, addr: u16) -> u8 {
        let addr = usize::from(addr);
        if addr < 0x8000 && !self.board_rom {
            return self.rom[addr];
        }
        if addr >= 0xf800 {
            return self.ram[addr & 0x7ff];
        }
        self.read_mapped(addr)
    }

    #[inline(always)]
    fn fetch_word(&mut self, at: u64, addr: u16) -> u16 {
        if addr < 0x7fff && !self.board_rom {
            let i = usize::from(addr);
            return u16::from_le_bytes([self.rom[i], self.rom[i + 1]]);
        }
        self.fetch_split(at, addr)
    }

    fn write(&mut self, _at: u64, addr: u16, value: u8) {
        if addr >= 0xf800 {
            let byte = &mut self.ram[usize::from(addr) & 0x7ff];
            self.modified |= *byte != value;
            *byte = value;
        }
    }

    fn input(&mut self, _at: u64, port: u16) -> u8 {
        let [lo, hi] = port.to_le_bytes();
        match lo {
            0 => {
                self.pending = false;
                self.latch
            }
            4..=6 => self.ym.input(lo - 4),
            8..=11 => {
                let bank = usize::from(lo - 8);
                self.banks[bank] = (usize::from(hi) << (11 + bank)) & 0x3ffff;
                0
            }
            _ => 0,
        }
    }

    fn output(&mut self, at: u64, port: u16, value: u8) {
        match port as u8 {
            0 => self.latch = 0,
            4..=7 => self.ym.output(at, port as u8 & 3, value),
            8 => self.nmi_enabled = true,
            0x18 => self.nmi_enabled = false,
            0x0c => {
                self.reply = value;
                self.ym.end_run();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: u64 = 67584;

    #[test]
    fn slot_exchange_moves_all_roms_without_resetting_the_board() {
        let mut sound = Sound::new(vec![0x76], vec![0x00; 256]);
        // A and shared B play page zero on opposite sides. Timer B runs
        // across the frame boundary with 384 cycles left until reload.
        for (port, reg, value) in [
            (6, 1, 63),
            (6, 8, 0x9f),
            (6, 0x20, 0),
            (6, 0, 1),
            (4, 0x11, 0x40),
            (4, 0x14, 0),
            (4, 0x1a, 0x40),
            (4, 0x1b, 255),
            (4, 0x10, 0x80),
            (4, 0x26, 255),
            (4, 0x27, 2),
        ] {
            sound.bus.output(0, port, reg);
            sound.bus.output(0, port + 1, value);
        }
        sound.finish(3 * FRAME);
        sound.bus.output(FRAME, 5, 10);
        sound.bus.input(FRAME, 0x000b);
        sound.bus.write(FRAME, 0xf800, 0xab);
        let position = sound.position();
        let mut active = crate::mvs::ProgramBus::self_test();
        active.sound.clear();
        active.samples.clear();
        sound.exchange_roms(&mut active);
        assert!(sound.bus.rom.is_empty());
        assert_eq!(active.sound[0], 0x76);
        assert_eq!(active.samples, vec![0; 256]);
        assert!(active.delta.is_none());

        let mut next = crate::mvs::ProgramBus::self_test();
        next.sound = vec![0x42];
        next.samples = vec![0x99; 256];
        next.delta = Some(vec![0x11; 256]);
        sound.exchange_roms(&mut next);
        assert!(next.sound.is_empty() && next.samples.is_empty() && next.delta.is_none());
        assert_eq!(sound.position(), position);
        assert_eq!(sound.bus.read(FRAME, 0xf800), 0xab);
        assert_eq!(sound.bus.read(FRAME, 0x8000), 0x42);
        sound.remap(3 * FRAME);
        assert_eq!(sound.bus.read(FRAME, 0x8000), 0);
        sound.sync(3 * (FRAME + 380));
        assert!(!sound.bus.irq());
        sound.sync(3 * (FRAME + 384));
        assert!(sound.bus.irq());
        sound.finish(6 * FRAME);
        assert!(sound.audio().iter().any(|&[l, r]| l < 0 && r > 0));
        assert_eq!(sound.bus.input(2 * FRAME, 6), 1);
        sound.exchange_roms(&mut active);
        assert_eq!(active.delta, Some(vec![0x11; 256]));
        assert_eq!(active.samples, vec![0x99; 256]);
        assert_eq!(sound.bus.read(2 * FRAME, 0), 0x76);
    }

    #[test]
    fn bus_request_idles_exact_cycles_but_ym_keeps_playing_and_reloading() {
        // LD A,$53; OUT ($0c),A; HALT. Stop before the OUT.
        let mut sound = Sound::new(vec![0x3e, 0x53, 0xd3, 12, 0x76], vec![0x11; 256]);
        for (port, reg, value) in [
            (6, 1, 63),
            (6, 8, 0x9f),
            (6, 0x20, 0),
            (6, 0, 1),
            (4, 0x24, 255),
            (4, 0x25, 3),
            (4, 0x27, 5),
        ] {
            sound.bus.output(0, port, reg);
            sound.bus.output(0, port + 1, value);
        }
        sound.sync(3);
        sound.set_bus_request(true);
        sound.sync(6);
        assert_eq!(sound.position(), (7, 2));
        assert_eq!(sound.reply(3 * 149), 0);
        assert_eq!(sound.position(), (149, 2));
        assert!(sound.bus.irq());
        sound.bus.output(149, 5, 0x15);
        sound.sync(3 * 215);
        assert!(!sound.bus.irq());
        sound.sync(3 * 216);
        assert!(sound.bus.irq());
        sound.finish(3 * FRAME);
        assert!(sound.audio().iter().any(|&[l, _]| l > 0));
        assert_eq!(sound.position(), (FRAME, 2));
        let mut bytes = vec![0; 16384];
        sound.save(&mut Writer::new(&mut bytes)).unwrap();
        for restore in [false, true] {
            if restore {
                sound.install(Sound::load(&mut Reader::new(&bytes), FRAME).unwrap());
                sound.set_bus_request(true);
            }
            assert_eq!(sound.reply(3 * (FRAME + 1)), 0);
            sound.set_bus_request(false);
            assert_eq!(sound.reply(3 * (FRAME + 2)), 0x53);
            assert_eq!(sound.position(), (FRAME + 12, 4));
        }
    }

    #[test]
    fn separate_delta_rom_survives_restore_with_active_stereo_voices() {
        // A plays page zero on the left. Only B has page one, on the right.
        let mut sound = Sound::with_sample_roms(vec![0x76], vec![0x11; 256], Some(vec![0x99; 512]));
        for (port, reg, value) in [
            (6, 1, 63),
            (6, 8, 0x9f),
            (6, 0x20, 0),
            (6, 0, 1),
            (4, 0x11, 0x40),
            (4, 0x12, 1),
            (4, 0x14, 1),
            (4, 0x1a, 0x40),
            (4, 0x1b, 255),
            (4, 0x10, 0x80),
        ] {
            sound.bus.output(0, port, reg);
            sound.bus.output(0, port + 1, value);
        }
        sound.finish(3 * FRAME);
        assert!(sound.audio().iter().any(|&[l, r]| l > 0 && r < 0));
        assert_eq!(sound.bus.input(FRAME, 6), 0);
        let mut bytes = vec![0; 16384];
        sound.save(&mut Writer::new(&mut bytes)).unwrap();
        sound.finish(6 * FRAME);
        assert_eq!(sound.bus.input(2 * FRAME, 6), 1);
        let expected = sound.audio().to_vec();
        sound.finish(9 * FRAME);
        assert_eq!(sound.bus.input(3 * FRAME, 6), 0x81);
        let restored = Sound::load(&mut Reader::new(&bytes), FRAME).unwrap();
        sound.install(restored);
        sound.finish(6 * FRAME);
        assert_eq!(sound.audio(), expected);
        assert_eq!(sound.bus.input(2 * FRAME, 6), 1);
    }

    #[test]
    fn z80_fetches_operands_across_fixed_and_banked_rom_with_either_mapping() {
        let mut rom = vec![0; M1_SIZE];
        rom[..3].copy_from_slice(&[0xc3, 0xfe, 0x7f]); // JP 7FFE
        rom[0x7ffe..0x8000].copy_from_slice(&[0xc3, 0x34]);
        rom[0xc000] = 0x12;
        let mut sm1 = rom[..0x8000].to_vec();
        sm1[0x7fff] = 0x56;
        let mut sound = Sound::new(rom, vec![]);
        sound.mount_sm1(sm1);
        for (board, target) in [(false, 0x1234), (true, 0x1256)] {
            sound.reset(0, 0, true);
            sound.select_board_rom(board);
            sound.bus.input(0, 0x030b); // Map C000 at 8000.
            sound.sync(3 * 11);
            assert_eq!(sound.position(), (20, target));
        }
    }

    #[test]
    fn banks_switch_independently_on_input_and_remap_to_linear_rom() {
        let mut sound = Sound::new(
            (0..0x20000).map(|i| (i >> 11) as u8).collect(),
            vec![0; 256],
        );
        for (i, start) in INITIAL_BANKS.into_iter().enumerate() {
            let bus = &mut sound.bus;
            assert_eq!(bus.read(0, start as u16), (start >> 11) as u8);
            let port = 8 + i as u16;
            bus.input(0, 0x0100 | port);
            assert_eq!(bus.read(0, start as u16), 1 << i);
            bus.input(0, 0xff00 | port);
            assert_eq!(bus.read(0, start as u16), 0);
        }
        sound.remap(0);
        assert_eq!(sound.bus.read(0, 0xf7ff), 30);
        sound.bus.write(0, 0xf800, 0xaa);
        assert_eq!(sound.bus.read(0, 0xf800), 0xaa);
    }

    #[test]
    fn reset_clears_latches_before_the_final_cartridge_sync() {
        let mut rom = vec![0; FRAME as usize / 4];
        // NOPs until the frame edge, then IN A,($00); CPL; OUT ($0c),A.
        rom.extend([0xdb, 0, 0x2f, 0xd3, 12]);
        let mut sound = Sound::new(rom, Vec::new());
        sound.command(3 * FRAME, 0x57);
        sound.finish(3 * FRAME);
        // The last OUT crosses the sync target. Its reply survives ZetReset.
        sound.reset(FRAME, 3 * (FRAME + 16), true);
        assert_eq!(sound.reply(3 * FRAME), 0xff);
    }

    #[test]
    fn polling_with_subroutine_preserves_stack_writes_and_refresh() {
        let mut fast = Sound::new(
            vec![
                0x31, 0, 0, 0xcd, 13, 0, 0x3a, 0, 0xf8, 0xa7, 0xca, 3, 0, 0xc9,
            ],
            vec![],
        );
        let mut slow = fast.clone();
        #[cfg(feature = "profile")]
        crate::profile::take_sound();
        for target in [71, 4111, 7820, 7990] {
            if target == 7820 {
                fast.bus.ram[0x7fe] = 0xff;
                slow.bus.ram[0x7fe] = 0xff;
            }
            fast.sync(target * 3);
            while slow.cpu.ticks < target {
                slow.cpu.step(&mut slow.bus);
                slow.bus.ym.advance(slow.cpu.ticks);
            }
            assert_eq!(fast.cpu, slow.cpu);
            assert_eq!(fast.bus.ram, slow.bus.ram);
        }
        #[cfg(feature = "profile")]
        assert!(crate::profile::take_sound().folded_cycles > 6000);
    }

    #[test]
    fn counted_polls_preserve_counter_wrap_flags_and_changed_input() {
        // Step a heartbeat either way, then compare two bytes. Input zero
        // reads back the heartbeat and cannot be batched.
        for (step, input, first) in [(0x3c, 1, 0xff), (0x3c, 0, 0xff), (0x3d, 1, 0), (0x3d, 0, 0)] {
            let mut fast = Sound::new(
                vec![
                    0x3a, 0, 0xf8, step, 0x32, 0, 0xf8, 0x3a, input, 0xf8, 0x47, 0x3a, 2, 0xf8,
                    0xb8, 0x28, 0xef, 0x76,
                ],
                vec![],
            );
            fast.bus.ram[0] = first;
            let mut slow = fast.clone();
            #[cfg(feature = "profile")]
            crate::profile::take_sound();
            for target in [74, 31415, 31691, 31790] {
                if target == 31691 {
                    fast.bus.ram[1] = 1;
                    slow.bus.ram[1] = 1;
                }
                fast.sync(target * 3);
                while slow.cpu.ticks < target {
                    slow.cpu.step(&mut slow.bus);
                    slow.bus.ym.advance(slow.cpu.ticks);
                }
                assert_eq!(fast.cpu, slow.cpu);
                assert_eq!(fast.bus.ram, slow.bus.ram);
                #[cfg(feature = "profile")]
                if target == 31415 && input == 1 {
                    assert!(crate::profile::take_sound().folded_cycles > 29000);
                }
            }
        }
    }

    #[test]
    fn counted_polls_stop_for_every_timer_period_and_its_interrupt() {
        // INC ($f800), then compare $f801 with $f802 and loop while equal.
        let mut rom = vec![0; 0x80];
        rom[..18].copy_from_slice(&[
            0x3a, 0, 0xf8, 0x3c, 0x32, 0, 0xf8, 0x3a, 1, 0xf8, 0x47, 0x3a, 2, 0xf8, 0xb8, 0x28,
            0xef, 0x76,
        ]);
        for control in [1, 5] {
            let mut fast = Sound::new(rom.clone(), vec![]);
            for (reg, value) in [(0x24, 250), (0x25, 1), (0x27, control)] {
                fast.bus.output(0, 4, reg);
                fast.bus.output(0, 5, value);
            }
            let mut slow = fast.clone();
            #[cfg(feature = "profile")]
            crate::profile::take_sound();
            for target in (500..20000).step_by(977) {
                fast.sync(target * 3);
                while slow.cpu.ticks < target {
                    slow.cpu.step(&mut slow.bus);
                    slow.bus.ym.advance(slow.cpu.ticks);
                }
                slow.bus.ym.returned(slow.cpu.ticks);
                assert_eq!(fast.cpu, slow.cpu);
                assert_eq!(fast.bus.ram, slow.bus.ram);
                assert_eq!(fast.bus.irq(), slow.bus.irq());
                assert_eq!(fast.bus.ym.until_timer(), slow.bus.ym.until_timer());
            }
            assert_eq!(fast.bus.irq(), control == 5);
            #[cfg(feature = "profile")]
            if control == 1 {
                assert!(crate::profile::take_sound().folded_cycles > 5000);
            }
        }
    }

    #[test]
    fn restore_rejects_a_clock_or_bank_the_board_cannot_reach() {
        let mut sound = Sound::new(vec![0x76], vec![0; 256]);
        sound.finish(3 * FRAME);
        let restore = |sound: &Sound, start| {
            let mut bytes = vec![0; 16384];
            sound.save(&mut Writer::new(&mut bytes)).unwrap();
            Sound::load(&mut Reader::new(&bytes), start).is_ok()
        };
        assert!(restore(&sound, FRAME));
        // Behind the frame, too far ahead, and running before power-on.
        for start in [2 * FRAME, 0] {
            assert!(!restore(&sound, start));
        }
        let ticks = std::mem::replace(&mut sound.cpu.ticks, FRAME + 4 * 65536 + 257);
        assert!(!restore(&sound, FRAME));
        sound.cpu.ticks = ticks;
        for (window, base) in [(0, 0x40000), (0, 0x400), (3, 0x2000)] {
            let bank = std::mem::replace(&mut sound.bus.banks[window], base);
            assert!(!restore(&sound, FRAME), "window {window} at {base:x}");
            sound.bus.banks[window] = bank;
        }
        assert!(restore(&sound, FRAME));
    }

    #[test]
    fn absolute_jump_poll_preserves_refresh_and_skips_only_complete_iterations() {
        // LD HL,$f800; LD A,(HL); AND A; JP Z,$0003.
        let mut fast = Sound::new(vec![0x21, 0, 0xf8, 0x7e, 0xa7, 0xca, 3, 0, 0x76], vec![]);
        let mut slow = fast.clone();
        #[cfg(feature = "profile")]
        crate::profile::take_sound();
        for target in [512, 4011, 4050, 4070, 4120] {
            if target == 4050 {
                fast.bus.ram[0] = 1;
                slow.bus.ram[0] = 1;
            }
            fast.sync(target * 3);
            while slow.cpu.ticks < target {
                slow.cpu.step(&mut slow.bus);
                slow.bus.ym.advance(slow.cpu.ticks);
            }
            assert_eq!(fast.cpu, slow.cpu);
        }
        #[cfg(feature = "profile")]
        assert!(crate::profile::take_sound().folded_cycles > 3000);
    }

    #[test]
    fn polling_matches_single_steps_through_refresh_wrap_and_timer_irq() {
        let mut rom = vec![0; 0x80];
        // EI; LD A,($f800); OR A; JR Z,loop. IRQ writes RAM and resumes.
        rom[..7].copy_from_slice(&[0xfb, 0x3a, 0, 0xf8, 0xb7, 0x28, 0xf9]);
        rom[7] = 0x76;
        rom[0x38..0x3e].copy_from_slice(&[0x3e, 1, 0x32, 0, 0xf8, 0xc9]);
        let mut fast = Sound::new(rom, vec![]);
        for (reg, value) in [(0x24, 230), (0x25, 0), (0x27, 5)] {
            fast.bus.output(0, 4, reg);
            fast.bus.output(0, 5, value);
        }
        let mut slow = fast.clone();
        #[cfg(feature = "profile")]
        crate::profile::take_sound();
        for target in [4111, 7460, 7488, 7500, 7800, 14003] {
            fast.sync(target * 3);
            while slow.cpu.ticks < target {
                slow.cpu.step(&mut slow.bus);
                slow.bus.ym.advance(slow.cpu.ticks);
            }
            assert_eq!(fast.cpu, slow.cpu);
            assert_eq!(fast.bus.ram, slow.bus.ram);
            assert_eq!(fast.bus.irq(), slow.bus.irq());
        }
        assert_eq!(fast.bus.ram[0], 1);
        #[cfg(feature = "profile")]
        assert!(crate::profile::take_sound().folded_cycles > 6000);
    }

    #[test]
    fn command_and_timer_at_frame_boundary_resume_in_interrupt_order() {
        let mut rom = vec![0; 0x70];
        // LD SP,$ffff; OUT ($08),A; EI; HALT. Repeated fetches end at 1 mod 4.
        rom[..7].copy_from_slice(&[0x31, 0xff, 0xff, 0xd3, 8, 0xfb, 0x76]);
        // NMI echoes the command, IRQ acknowledges Timer A through port $05.
        rom[0x66..0x6c].copy_from_slice(&[0xdb, 0, 0xd3, 12, 0xed, 0x45]);
        rom[0x38..0x3c].copy_from_slice(&[0x3e, 0x10, 0xd3, 5]);
        let mut sound = Sound::new(rom, Vec::new());
        let start = FRAME + 1 - 72;
        sound.sync(3 * start);
        assert_eq!(sound.position().0, start);
        for (reg, value) in [(0x24, 255), (0x25, 3), (0x27, 5)] {
            sound.bus.output(start, 4, reg);
            sound.bus.output(start, 5, value);
        }
        sound.command(3 * FRAME, 0xc4);
        sound.finish(3 * FRAME);
        let mut bytes = vec![0; 16384];
        sound.save(&mut Writer::new(&mut bytes)).unwrap();
        for restore in [false, true] {
            if restore {
                sound.install(Sound::load(&mut Reader::new(&bytes), FRAME).unwrap());
            }
            assert!(sound.bus.irq());
            assert_eq!(sound.position().0, FRAME + 1);
            assert_eq!(sound.reply(3 * (FRAME + 1) + 2), 0);
            assert!(sound.bus.pending);
            assert_eq!(sound.reply(3 * (FRAME + 2)), 0);
            assert_eq!(sound.position(), (FRAME + 23, 0x68));
            assert!(!sound.bus.pending);
            assert_eq!(sound.reply(3 * (FRAME + 24)), 0xc4);
            sound.sync(3 * (FRAME + 53));
            assert!(sound.bus.irq());
            sound.sync(3 * (FRAME + 73));
            assert!(!sound.bus.irq());
        }
    }

    #[test]
    fn port_instruction_finishes_before_timer_delivery_and_reload() {
        // Sixteen NOPs and an IN cross the 72-cycle Timer A deadline.
        let mut rom = vec![0; 32];
        rom[16..20].copy_from_slice(&[0xdb, 4, 0xd3, 12]);
        let mut sound = Sound::new(rom, vec![0; 256]);
        for (address, value) in [(0x24, 255), (0x25, 3), (0x27, 5)] {
            sound.bus.output(0, 4, address);
            sound.bus.output(0, 5, value);
        }
        sound.sync(75 * 3);
        assert!(sound.bus.irq());
        sound.bus.output(75, 5, 0x15);
        assert_eq!(sound.reply(86 * 3), 0);
        // Reload from 75, not 72. NOPs land at 146 then 150.
        sound.sync(146 * 3);
        assert!(!sound.bus.irq());
        sound.sync(150 * 3);
        assert!(sound.bus.irq());
    }

    #[test]
    fn pending_masks_reply_until_command_read_not_clear() {
        let mut sound = Sound::new(Vec::new(), vec![0; 256]);
        sound.bus.output(0, 12, 0xaa);
        sound.command(0, 0x12);
        assert_eq!(sound.reply(0), 0x2a);
        sound.bus.output(0, 0, 1);
        assert_eq!(sound.reply(0), 0x2a);
        assert_eq!(sound.bus.input(0, 0), 0);
        assert_eq!(sound.reply(0), 0xaa);
    }

    #[test]
    fn command_syncs_before_nmi_and_a_real_handler_updates_the_reply() {
        let mut rom = vec![0; 0x70];
        // LD SP,$ffff; OUT ($08),A; HALT
        rom[..6].copy_from_slice(&[0x31, 0xff, 0xff, 0xd3, 8, 0x76]);
        // IN A,($00); XOR $55; OUT ($0c),A; RETN
        rom[0x66..0x6e].copy_from_slice(&[0xdb, 0, 0xee, 0x55, 0xd3, 12, 0xed, 0x45]);
        let mut sound = Sound::new(rom, vec![0; 256]);
        sound.command(75, 0x91);
        assert_eq!(sound.position().0, 25);
        assert_eq!(sound.reply(77), 0);
        assert_eq!(sound.reply(78), 0);
        assert_eq!(sound.position().0, 47);
        assert_eq!(sound.reply(162), 0);
        assert_eq!(sound.reply(165), 0xc4);
    }
}
