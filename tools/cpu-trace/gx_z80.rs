//! Generated Z80 EI, HALT, interrupt and I/O probe for the pinned Genesis CPU.
#![allow(
    dead_code,
    reason = "only the guest step and interrupt interfaces are used"
)]

macro_rules! count {
    ($counter:ident) => {};
}
mod z80;

use std::io::Read;

struct Bus {
    ram: Vec<u8>,
    irq: bool,
}

fn event(at: u64, kind: char, address: u16, value: u8) {
    assert_eq!(at % 15, 0);
    println!("{} {kind} {address:x} {value:x}", at / 15);
}

impl z80::Bus for Bus {
    fn read(&mut self, at: u64, address: u16) -> u8 {
        let value = self.ram[usize::from(address)];
        event(at, 'r', address, value);
        value
    }

    fn write(&mut self, at: u64, address: u16, value: u8) {
        event(at, 'w', address, value);
        self.ram[usize::from(address)] = value;
    }

    fn input(&mut self, at: u64, port: u16) -> u8 {
        event(at, 'I', port, 0xab);
        0xab
    }

    fn output(&mut self, at: u64, port: u16, value: u8) {
        event(at, 'O', port, value);
    }

    fn irq(&self) -> bool {
        self.irq
    }
}

fn main() -> std::io::Result<()> {
    let mut bus = Bus {
        ram: vec![0; 65536],
        irq: false,
    };
    std::io::stdin().read_exact(&mut bus.ram)?;
    let mut cpu = z80::Z80::default();
    cpu.reset();
    event(cpu.ticks, 's', 0, 0);
    for step in 1..=12 {
        bus.irq = (6..=8).contains(&step);
        if step == 10 {
            cpu.nmi();
        }
        cpu.step(&mut bus);
        event(cpu.ticks, 's', step, 0);
    }
    Ok(())
}
