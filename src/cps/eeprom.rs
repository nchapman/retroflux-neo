//! CPS-2 serial configuration store. See docs/reference.md for the
//! pinned FBNeo wiring and device behavior. No filesystem access here.

/// Word-addressed EEPROM with separate persistent and volatile state.
/// The power-on image is erased. A warm reset only cancels the transfer.
#[derive(Clone)]
pub struct Eeprom {
    image: [u8; 128],
    high: bool,
    shift: Transfer,
}

#[derive(Clone, Copy)]
enum Transfer {
    Receive { bits: u8, value: u32 },
    // Bit 16 is the current output; the word starts below it, giving a
    // dummy zero immediately after the address. Extra clocks shift in ones.
    Send(u32),
    Invalid,
}

const IDLE: Transfer = Transfer::Receive { bits: 0, value: 0 };

impl Default for Eeprom {
    fn default() -> Self {
        Self::power_on([0xff; 128])
    }
}

impl Eeprom {
    /// Start from a complete raw disk image, high byte first per word.
    pub fn power_on(image: [u8; 128]) -> Self {
        Self {
            image,
            high: true,
            shift: IDLE,
        }
    }

    /// Persistent bytes only. Pending writes have no effect until complete.
    pub fn image(&self) -> &[u8; 128] {
        &self.image
    }

    /// Abort any command without changing the current clock level.
    pub fn reset(&mut self) {
        self.shift = IDLE;
    }

    /// Pin returned on bit zero of input port 0x21.
    pub fn read(&self) -> u8 {
        match self.shift {
            Transfer::Send(value) => ((value >> 16) & 1) as u8,
            _ => 1,
        }
    }

    /// Latch output port 0x40. Data and select settle before the clock edge.
    pub fn write(&mut self, port: u8) {
        let high = port & 0x20 != 0;
        if port & 0x40 == 0 {
            self.reset();
        } else if high && !self.high {
            self.shift = match self.shift {
                Transfer::Send(value) => Transfer::Send((value << 1) | 1),
                Transfer::Receive { bits, value } => {
                    self.receive(bits + 1, (value << 1) | u32::from((port >> 4) & 1))
                }
                Transfer::Invalid => Transfer::Invalid,
            };
        }
        self.high = high;
    }

    fn receive(&mut self, bits: u8, value: u32) -> Transfer {
        // The command prefix is exactly four bits, including the initial
        // zero. A malformed request cannot resynchronize while selected.
        match bits {
            10 => {
                let index = (value as usize & 63) * 2;
                match value >> 6 {
                    5 => Transfer::Receive { bits, value },
                    6 => Transfer::Send(u32::from(u16::from_be_bytes([
                        self.image[index],
                        self.image[index + 1],
                    ]))),
                    7 => {
                        self.image[index..index + 2].fill(0xff);
                        IDLE
                    }
                    _ => Transfer::Invalid,
                }
            }
            26 => {
                let index = ((value >> 16) as usize & 63) * 2;
                self.image[index..index + 2].copy_from_slice(&(value as u16).to_be_bytes());
                IDLE
            }
            _ => Transfer::Receive { bits, value },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(device: &mut Eeprom, value: u32, bits: u8) {
        for i in (0..bits).rev() {
            let data = 0x40 | (((value >> i) & 1) as u8) << 4;
            device.write(data);
            device.write(data | 0x20);
        }
    }

    fn read_word(device: &mut Eeprom, index: u32) -> u16 {
        device.write(0);
        send(device, 6 << 6 | index, 10);
        assert_eq!(device.read(), 0);
        let mut word = 0;
        for _ in 0..16 {
            send(device, 0, 1);
            word = (word << 1) | u16::from(device.read());
        }
        word
    }

    #[test]
    fn every_word_survives_restart_and_erases_independently() {
        let mut device = Eeprom::default();
        assert_eq!(device.image(), &[0xff; 128]);
        for index in 0..64 {
            send(&mut device, 5 << 22 | index << 16 | (index * 997 + 1), 26);
        }
        assert_eq!(&device.image()[..4], &[0, 1, 3, 230]);
        let mut device = Eeprom::power_on(*device.image());
        for index in (0..64).rev() {
            assert_eq!(read_word(&mut device, index), (index * 997 + 1) as u16);
            send(&mut device, 0, 1);
            assert_eq!(device.read(), 1);
            device.write(0);
            send(&mut device, 7 << 6 | index, 10);
            assert_eq!(read_word(&mut device, index), 0xffff);
        }
    }

    #[test]
    fn truncated_and_invalid_writes_leave_storage_untouched() {
        let mut device = Eeprom::default();
        for n in 0..26 {
            device.write(0);
            send(&mut device, (5 << 22 | 0x1234) >> (26 - n), n);
            device.reset();
        }
        send(&mut device, 0, 1);
        send(&mut device, 5 << 22 | 0x1234, 26);
        assert_eq!(device.image(), &[0xff; 128]);
        device.write(0);
        send(&mut device, 5 << 22 | 0x1234, 26);
        assert_eq!(read_word(&mut device, 0), 0x1234);
    }

    #[test]
    fn rising_edges_only_and_reset_preserves_clock_level() {
        let mut device = Eeprom::power_on([0; 128]);
        for _ in 0..2 {
            device.write(0x70);
            send(&mut device, 6 << 6, 10);
            assert_eq!(device.read(), 0);
            for _ in 0..32 {
                device.write(0x70);
            }
            assert_eq!(device.read(), 0);
            device.reset();
            assert_eq!(device.read(), 1);
        }
    }
}
