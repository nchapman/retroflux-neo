//! JEIDA connector on cartridge systems. FBNeo 88e7f4a5 neo_run.cpp:
//! NeoFrame, NeoScan and the byte handlers mapped to slot 2.

pub(super) const SRAM_BYTES: usize = 0x10000;
const CARD_BYTES: usize = 0x20000;

// Stable snapshot tags. Absent was zero padding in the original format.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Card {
    #[default]
    Absent = 0,
    Normal = 1,
    NormalProtected = 2,
    Wide = 3,
    WideProtected = 4,
}

impl Card {
    pub(super) fn storage_bytes(self) -> usize {
        SRAM_BYTES + if self == Self::Absent { 0 } else { CARD_BYTES }
    }

    fn writable(self) -> bool {
        matches!(self, Self::Normal | Self::Wide)
    }

    // Both detect lines and the write-enable line are inverted at the port.
    pub(super) fn contacts(self) -> u8 {
        match self {
            Self::Absent => 0,
            _ if self.writable() => 0x70,
            _ => 0x30,
        }
    }

    fn index(self, address: u32) -> Option<usize> {
        let connected = match self {
            Self::Absent => false,
            Self::Normal | Self::NormalProtected => address & 1 != 0,
            Self::Wide | Self::WideProtected => true,
        };
        // The scan image keeps even the unconnected bytes on a normal card.
        connected.then_some(address as usize & (CARD_BYTES - 1))
    }

    pub(super) fn read(self, storage: &[u8], address: u32) -> u8 {
        self.index(address)
            .map_or(0xff, |index| storage[storage.len() - CARD_BYTES + index])
    }

    pub(super) fn write(self, storage: &mut [u8], address: u32, value: u8) {
        if self.writable()
            && let Some(index) = self.index(address)
        {
            storage[storage.len() - CARD_BYTES + index] = value;
        }
    }
}
