//! Compile beside a read-only link to the pinned Genesis CPU. Not a Neo dependency.
#![allow(
    dead_code,
    reason = "this diagnostic drives only the processor step interface"
)]

macro_rules! count {
    ($counter:ident) => {};
}
mod m68k;

use std::io::Read;

const FRAME: u64 = 3420 * 262;

struct Bus {
    ram: [u8; 4096],
    level: u8,
    dispatch: u64,
}

fn event(at: u64, kind: char, address: u32, value: u16) {
    assert_eq!(at % 7, 0);
    println!("{} {kind} {address:x} {value:x}", at / 7);
}

impl m68k::Bus for Bus {
    fn read8(&mut self, at: u64, address: u32) -> u8 {
        let value = self.ram[address as usize];
        event(at, 'b', address, value.into());
        value
    }

    fn read16(&mut self, at: u64, address: u32) -> u16 {
        let index = address as usize;
        let value = u16::from_be_bytes([self.ram[index], self.ram[index + 1]]);
        event(at, 'r', address, value);
        value
    }

    fn write8(&mut self, at: u64, address: u32, value: u8) {
        event(at, 'B', address, value.into());
        self.ram[address as usize] = value;
    }

    fn write16(&mut self, at: u64, address: u32, value: u16) {
        event(at, 'w', address, value);
        let index = address as usize;
        self.ram[index..index + 2].copy_from_slice(&value.to_be_bytes());
    }

    fn irq(&self) -> u8 {
        self.level
    }

    fn acknowledge(&mut self, level: u8) {
        event(self.dispatch, 'i', level.into(), 0);
        self.level = 0;
    }
}

fn main() -> std::io::Result<()> {
    let mut bus = Bus {
        ram: [0; 4096],
        level: 0,
        dispatch: 0,
    };
    std::io::stdin().read_exact(&mut bus.ram)?;
    let mut cpu = m68k::M68k::default();
    cpu.reset(&mut bus);
    event(cpu.ticks, 's', 0, 0);
    for step in 1..=48 {
        if step == 45 {
            bus.level = 2;
        }
        bus.dispatch = cpu.ticks;
        cpu.step(&mut bus);
        event(cpu.ticks, 's', step, 0);
    }
    Ok(())
}
