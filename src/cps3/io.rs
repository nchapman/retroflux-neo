//! Six-button cabinet and nonvolatile configuration ports for the two
//! European parents. See cps3ReadWord / cps3WriteWord at FBNeo 88e7f4a5.

/// Active-high controls after opposing-direction filtering.
#[derive(Default, Clone, Copy)]
pub struct Cabinet {
    /// Up, down, left, right, then weak through strong punch, low bit first.
    pub players: [u8; 2],
    /// Weak, medium and strong kick in bits 0–2 for each player.
    pub kicks: [u8; 2],
    /// P1/P2 credits on bits 0/1 and starts on bits 4/5.
    pub buttons: u8,
    /// Service and diagnostic switches on bits 0 and 1.
    pub service: u8,
}

impl Cabinet {
    pub(super) fn read(&self, address: u32) -> u16 {
        let [p1, p2] = self.kicks;
        match address {
            // P2 strong kick is wired between the coin and start lines.
            0x0500_0000 => {
                !u16::from_le_bytes([self.service & 3, (self.buttons & 0x33) | (p2 & 4)])
            }
            0x0500_0002 => !u16::from_le_bytes(self.players.map(|p| p & 0x7f)),
            0x0500_0004 => !u16::from((p1.reverse_bits() >> 4 & 0xe) | ((p2 & 3) << 4)),
            0x0500_0006 | 0x0500_0a00..=0x0500_0a1e => 0xffff,
            _ => 0,
        }
    }
}

pub(super) struct Config {
    pub image: [u8; 512],
    latch: u16,
}

impl Config {
    pub fn new(image: [u8; 512]) -> Self {
        Self { image, latch: 0 }
    }

    pub fn reset(&mut self) {
        self.latch = 0;
        // Both parents have region DIP bit 7 clear. The driver refreshes
        // only the high bytes of these two physical words at reset.
        for word in [0x11, 0x29] {
            self.image[word * 2 + 1] = 0;
        }
    }

    // FBNeo saves the entire 512-byte region in native longword order
    // on arm64. Only the first 64 halfwords are mapped on the SH-2 bus.
    fn offset(address: u32) -> usize {
        ((address as usize) & 0x7e) ^ 2
    }

    pub fn read(&mut self, address: u32) -> u16 {
        match address {
            0x0500_1100..=0x0500_117e => {
                let i = Self::offset(address);
                self.latch = u16::from_le_bytes([self.image[i], self.image[i + 1]]);
                0
            }
            0x0500_1202 => self.latch,
            _ => 0,
        }
    }

    pub fn write(&mut self, address: u32, value: u16) {
        let i = Self::offset(address);
        self.image[i..i + 2].copy_from_slice(&value.to_le_bytes());
    }
}
