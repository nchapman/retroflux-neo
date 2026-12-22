//! Single-slot MVS sound bus, FBNeo 88e7f4a5 neo_run.cpp: NeoZ80SetBank*,
//! neogeoZ80In/Out, SendSoundCommand and neogeoSynchroniseZ80. The selected
//! MVS Europe/Asia v6 board (BIOS index 0) never maps the SM1 sound BIOS.

use super::ym::Ym;
use crate::z80::{Bus, Z80};

pub(super) struct Sound {
    cpu: Z80,
    bus: Ports,
}

impl Sound {
    pub(super) fn new(mut rom: Vec<u8>) -> Self {
        // The M1 chip occupies the beginning of a zero-filled cartridge ROM
        // allocation. A bank beyond the chip is not a wrap to bank zero.
        rom.resize(0x80000, 0);
        let mut cpu = Z80::default();
        cpu.reset();
        let mut ym = Ym::new();
        ym.reset(0);
        let bus = Ports {
            rom,
            banks: INITIAL_BANKS,
            ram: [0; 0x800],
            latch: 0,
            pending: false,
            reply: 0,
            nmi_enabled: false,
            ym,
        };
        Self { cpu, bus }
    }

    pub(super) fn position(&self) -> (u64, u16) {
        (self.cpu.ticks, self.cpu.pc())
    }

    pub(super) fn sync(&mut self, main_cycles: u64) {
        // 12 MHz : 4 MHz, with integer frame lengths in the same ratio.
        // Never rewind on a short poll after instruction overshoot.
        while self.cpu.ticks < main_cycles / 3 {
            self.cpu.step(&mut self.bus);
            self.bus.ym.advance(self.cpu.ticks);
        }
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

// Ascending port order: 2, 4, 8 and 16 KiB windows.
const INITIAL_BANKS: [usize; 4] = [0xf000, 0xe000, 0xc000, 0x8000];

struct Ports {
    rom: Vec<u8>,
    banks: [usize; 4],
    ram: [u8; 0x800],
    latch: u8,
    pending: bool,
    reply: u8,
    nmi_enabled: bool,
    ym: Ym,
}

impl Bus for Ports {
    fn irq(&self) -> bool {
        self.ym.irq()
    }

    fn read(&mut self, _at: u64, addr: u16) -> u8 {
        let addr = usize::from(addr);
        let index = match addr {
            0..0x8000 => addr,
            0x8000..0xc000 => self.banks[3] + (addr & 0x3fff),
            0xc000..0xe000 => self.banks[2] + (addr & 0x1fff),
            0xe000..0xf000 => self.banks[1] + (addr & 0xfff),
            0xf000..0xf800 => self.banks[0] + (addr & 0x7ff),
            _ => return self.ram[addr & 0x7ff],
        };
        self.rom[index]
    }

    fn write(&mut self, _at: u64, addr: u16, value: u8) {
        if addr >= 0xf800 {
            self.ram[usize::from(addr) & 0x7ff] = value;
        }
    }

    fn input(&mut self, at: u64, port: u16) -> u8 {
        let [lo, hi] = port.to_le_bytes();
        match lo {
            0 => {
                self.pending = false;
                self.latch
            }
            4..=6 => self.ym.read(at, lo - 4),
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
            4..=7 => self.ym.write(at, port as u8 & 3, value),
            8 => self.nmi_enabled = true,
            0x18 => self.nmi_enabled = false,
            0x0c => self.reply = value,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banks_switch_independently_on_input_and_remap_to_linear_rom() {
        let mut sound = Sound::new((0..0x20000).map(|i| (i >> 11) as u8).collect());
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
    fn pending_masks_reply_until_command_read_not_clear() {
        let mut sound = Sound::new(Vec::new());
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
        let mut sound = Sound::new(rom);
        sound.command(75, 0x91);
        assert_eq!(sound.position().0, 25);
        assert_eq!(sound.reply(77), 0);
        assert_eq!(sound.reply(78), 0);
        assert_eq!(sound.position().0, 47);
        assert_eq!(sound.reply(162), 0);
        assert_eq!(sound.reply(165), 0xc4);
    }
}
