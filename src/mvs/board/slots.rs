//! Cartridge connectors and the shared motherboard. See FBNeo 88e7f4a5,
//! NeoInit, NeoMapActiveCartridge, WriteIO1, NeoUpdateVector and NeoScan.
use super::{Boot, CoreError, MainBus, ProgramBus, Protection, Reader, Writer};

// The hot path owns its current ROMs directly. Only inactive cartridges
// live here. An empty selection holds the sound CPU without replacing the
// previous sample ROM, so selected and resident may legitimately differ.
#[derive(Default)]
pub(super) struct Slots {
    parked: Vec<Option<ProgramBus>>,
    selected: u8,
    resident: u8,
}

impl Boot {
    pub(crate) fn verification_slots(
        mut media: Vec<Option<ProgramBus>>,
    ) -> Result<Self, CoreError> {
        let capacity = match media.iter().rposition(Option::is_some) {
            Some(1) => 2,
            Some(2 | 3) => 4,
            Some(4 | 5) => 6,
            _ => return Err("expected two to six MVS cartridges".into()),
        };
        if media.iter().flatten().any(|program| program.own_bios) {
            return Err("this game's own system ROM can't run in a multi-slot board".into());
        }
        media.resize_with(capacity, || None);
        for program in media.iter_mut().flatten() {
            // BurnDrvNeoGeoMVS owns geometry and raster policy for the rack.
            program.graphics.width = 320;
        }
        let first = media[0].take().ok_or("MVS slot 1 must be populated")?;
        for program in media.iter_mut().flatten() {
            // Firmware belongs to the motherboard, not the connector.
            program.bios = Vec::new();
            program.sm1 = Vec::new();
        }
        let mut board = Self::verification(first);
        board.bus.program.graphics.configure("neogeo");
        board.bus.slots.parked = media;
        Ok(board)
    }
}

impl MainBus {
    pub(super) fn resident(&self) -> u8 {
        self.slots.resident
    }

    pub(super) fn empty(&self) -> bool {
        self.slots.selected != self.slots.resident
    }

    pub(super) fn capacity(&self) -> usize {
        self.slots.parked.len().max(1)
    }

    pub(super) fn cartridge(&self, index: u8) -> Option<&ProgramBus> {
        if index == self.slots.resident {
            Some(&self.program)
        } else {
            self.slots.parked.get(usize::from(index))?.as_ref()
        }
    }

    // Swap immutable media without disturbing latches, sound voices or RAM.
    pub(super) fn bind(&mut self, selected: u8, resident: u8) {
        if resident != self.slots.resident {
            let mut next = self.slots.parked[usize::from(resident)]
                .take()
                .expect("occupied slot");
            self.sound.access().exchange_roms(&mut self.program);
            std::mem::swap(&mut next, &mut self.program);
            std::mem::swap(&mut next.bios, &mut self.program.bios);
            std::mem::swap(&mut next.bios_index, &mut self.program.bios_index);
            self.program.graphics.swap_board_text(&mut next.graphics);
            self.sound.access().exchange_roms(&mut self.program);
            self.slots.parked[usize::from(self.slots.resident)] = Some(next);
            self.slots.resident = resident;
        }
        self.slots.selected = selected;
        let empty = selected != resident;
        self.program.empty = empty;
        self.sound.access().set_bus_request(empty);
        self.video.set_empty_slot(empty);
    }

    pub(super) fn select_slot(&mut self, at: u64, index: u8) {
        let slot = if usize::from(index) < self.capacity() {
            index
        } else {
            0
        };
        self.sound.access().sync(at);
        if self.cartridge(slot).is_none() {
            self.bind(slot, self.slots.resident);
            self.program.map_vectors(true);
            self.program.reset_bank();
            return;
        }
        let vectors = self.program.board_vectors;
        self.bind(slot, slot);
        self.program.map_vectors(vectors);
        self.program.reset_bank();
        self.sound.access().remap(at);
        self.video.remap();
    }

    pub(super) fn save_slots(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        // Zero is the previous single-slot padding byte.
        w.write(&(self.slots.parked.len() as u8))?;
        if self.capacity() > 1 {
            for i in 0..self.capacity() {
                let id = self.cartridge(i as u8).map_or("", |cart| cart.set);
                w.bytes(id.as_bytes())?;
                w.write(&0u8)?;
            }
            w.write(&self.slots.selected)?;
            w.write(&self.slots.resident)?;
        }
        Ok(())
    }

    /// Every cartridge's own devices, in slot order.
    pub(super) fn save_protection(&self, w: &mut Writer<'_>) -> Result<(), CoreError> {
        (0..self.capacity())
            .filter_map(|slot| self.cartridge(slot as u8))
            .try_for_each(|cart| cart.protection.save(w))
    }

    /// Bytes of RAM on the cartridges themselves.
    pub(super) fn cartridge_ram(&self) -> usize {
        (0..self.capacity() as u8)
            .filter_map(|slot| self.cartridge(slot))
            .map(|cart| cart.protection.ram())
            .sum()
    }

    pub(super) fn decode_protection(
        &self,
        r: &mut Reader<'_>,
    ) -> Result<Vec<(u8, Protection)>, CoreError> {
        (0..self.capacity() as u8)
            .filter_map(|slot| Some((slot, self.cartridge(slot)?)))
            .map(|(slot, cart)| Ok((slot, cart.protection.load(r)?)))
            .collect()
    }

    pub(super) fn install_protection(&mut self, decoded: Vec<(u8, Protection)>) {
        for (slot, protection) in decoded {
            let cart = if slot == self.slots.resident {
                &mut self.program
            } else {
                self.slots.parked[usize::from(slot)]
                    .as_mut()
                    .expect("occupied slot")
            };
            cart.protect(protection);
        }
    }

    pub(super) fn decode_slots(&self, r: &mut Reader<'_>) -> Result<(u8, u8), CoreError> {
        if usize::from(r.read::<u8>()?) != self.slots.parked.len() {
            return Err("MVS slot count mismatch".into());
        }
        if self.capacity() == 1 {
            return Ok((0, 0));
        }
        for i in 0..self.capacity() {
            let id = self.cartridge(i as u8).map_or("", |cart| cart.set);
            if r.bytes(id.len())? != id.as_bytes() || r.read::<u8>()? != 0 {
                return Err("MVS cartridge order mismatch".into());
            }
        }
        let selected = r.read::<u8>()?;
        let resident = r.read::<u8>()?;
        if usize::from(selected) >= self.capacity()
            || self.cartridge(resident).is_none()
            || (selected != resident && self.cartridge(selected).is_some())
        {
            return Err("invalid MVS slot selection".into());
        }
        Ok((selected, resident))
    }
}
