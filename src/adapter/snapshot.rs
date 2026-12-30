//! Frame-boundary state, shared by native and libretro. The checksum detects
//! damage; it does not replace structural validation of the decoded machine.
use super::{Core, CoreError, Emulator, Stick};
use retroflux_state::{Reader, Writer};

// Includes space for up to 4096 carried stereo + PSG samples. Keep the host
// buffer fixed even though the actual interpolation tail varies by frame.
// Cartridges with RAM of their own add it to this; see `Core::state_bytes`.
pub(super) const SIZE: usize = 240 * 1024;
// Keep the original two-player profile byte-compatible. Four-player
// wiring stores two additional stick histories before the CPU payload.
const VERSION: u16 = 1;
const MAGIC: &[u8] = b"NEO-MVS\0";
// BLAKE3 of the one neogeo.zip that version 1 accepted. It no longer identifies
// the loaded file, whose chips have the same CRCs. Kept so old states load.
const FIRMWARE: [u8; 32] = [
    0xc5, 0x5f, 0x62, 0x37, 0x23, 0x96, 0x57, 0x7b, 0x15, 0xf9, 0x87, 0xf3, 0x0a, 0x28, 0xb1, 0x01,
    0xdd, 0x94, 0xc0, 0x7e, 0x6c, 0x48, 0xfd, 0x58, 0x25, 0x13, 0x08, 0x70, 0x22, 0x51, 0x6c, 0x41,
];

impl Core {
    fn snapshot_version(&self) -> u16 {
        if self.board.panel().ports() == 4 {
            2
        } else {
            VERSION
        }
    }

    pub(super) fn save(&self, bytes: &mut [u8]) -> Result<(), CoreError> {
        if bytes.len() != self.state_bytes() {
            return Err("wrong snapshot length".into());
        }
        let (digest, body) = bytes.split_at_mut(32);
        body.fill(0);
        let mut w = Writer::new(body);
        w.bytes(MAGIC)?;
        w.version(self.snapshot_version())?;
        w.bytes(&FIRMWARE)?;
        w.bytes(self.board.set().as_bytes())?;
        w.write(&0_u8)?;
        w.write(&self.verification)?;
        w.write(&self.skip_image)?;
        for stick in &self.sticks[..self.board.panel().ports()] {
            w.write(&[stick.last_single, stick.previous])?;
        }
        self.board.save(&mut w)?;
        digest.copy_from_slice(blake3::hash(body).as_bytes());
        Ok(())
    }

    pub(super) fn restore(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        if bytes.len() != self.state_bytes() {
            return Err("wrong snapshot length".into());
        }
        let (digest, body) = bytes.split_at(32);
        if digest != blake3::hash(body).as_bytes() {
            return Err("damaged snapshot".into());
        }
        let mut r = Reader::new(body);
        if r.bytes(MAGIC.len())? != MAGIC {
            return Err("snapshot board mismatch".into());
        }
        r.version(self.snapshot_version())?;
        let set = self.board.set();
        if r.bytes(FIRMWARE.len())? != FIRMWARE
            || r.bytes(set.len())? != set.as_bytes()
            || r.read::<u8>()? != 0
            || r.read::<bool>()? != self.verification
        {
            return Err("snapshot firmware, set or clock policy mismatch".into());
        }
        let skip_image = r.read::<bool>()?;
        if skip_image && !self.cartridge {
            return Err("unexpected cartridge presentation delay".into());
        }
        let mut sticks = self.sticks;
        sticks.iter_mut().for_each(Stick::forget);
        for stick in &mut sticks[..self.board.panel().ports()] {
            [stick.last_single, stick.previous] = r.read()?;
            if stick.last_single > 15
                || [3, 12]
                    .into_iter()
                    .any(|axis| stick.last_single & axis == axis || stick.previous & axis == axis)
            {
                return Err("invalid stick history".into());
            }
        }
        // Board restore commits only after checking the entire payload.
        self.board
            .restore(r, body.len(), self.cartridge && !skip_image)?;
        self.sticks = sticks;
        self.skip_image = skip_image;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use retroflux_sdk::{Content, Load};

    #[test]
    fn reject_unknown_versions_and_noncanonical_tails_even_with_a_valid_checksum() {
        let mut core = Load::content(Content::None).build::<Core>().unwrap();
        let mut original = vec![0; SIZE];
        core.serialize(&mut original).unwrap();
        // The last corruption is discovered only after decoding all devices.
        core.board.advance(Default::default()).unwrap();
        let mut running = vec![0; SIZE];
        core.serialize(&mut running).unwrap();
        assert!(running != original);
        for index in [32, 32 + MAGIC.len(), 32 + MAGIC.len() + 2, SIZE - 1] {
            let mut invalid = original.clone();
            invalid[index] ^= 1;
            let (digest, body) = invalid.split_at_mut(32);
            digest.copy_from_slice(blake3::hash(body).as_bytes());
            assert!(core.unserialize(&invalid).is_err());
            core.serialize(&mut invalid).unwrap();
            assert!(invalid == running);
        }
    }

    #[test]
    fn a_cartridge_with_ram_needs_and_restores_a_larger_state() {
        use crate::{catalog::Board, mvs::tests::protected};
        let load = || Core::start(protected(Board::Svc, 0x200000), true, true).unwrap();
        let mut core = load();
        assert_eq!(core.state_bytes(), SIZE + 0x2000);
        assert!(core.serialize(&mut vec![0; SIZE]).is_err());
        core.board.advance(Default::default()).unwrap();
        let mut saved = vec![0; core.state_bytes()];
        core.serialize(&mut saved).unwrap();
        let mut fresh = load();
        fresh.unserialize(&saved).unwrap();
        let mut copy = vec![0; saved.len()];
        fresh.serialize(&mut copy).unwrap();
        assert!(copy == saved);
        assert!(fresh.unserialize(&saved[..SIZE]).is_err());
    }

    #[test]
    fn a_state_records_the_firmware_identity_of_earlier_releases() {
        let core = Load::content(Content::None).build::<Core>().unwrap();
        let mut state = vec![0; SIZE];
        core.serialize(&mut state).unwrap();
        // Digest, magic and version come first.
        let hex: String = state[32 + MAGIC.len() + 2..][..32]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            hex,
            "c55f62372396577b15f987f30a28b101dd94c07e6c48fd582513087022516c41"
        );
    }

    #[test]
    fn reject_headers_and_input_history_from_another_configuration() {
        let mut core = Load::content(Content::None).build::<Core>().unwrap();
        let mut original = vec![0; SIZE];
        core.serialize(&mut original).unwrap();
        // Digest, magic and version, then firmware, set name and terminator.
        let firmware = 32 + MAGIC.len() + 2;
        let set = firmware + 32;
        let clock = set + core.board.set().len() + 1;
        let (skip, stick) = (clock + 1, clock + 2);
        let policy = "snapshot firmware, set or clock policy mismatch";
        let history = "invalid stick history";
        for (index, value, reason) in [
            (firmware, original[firmware] ^ 1, policy),
            (set, b'?', policy),
            (clock - 1, 1, policy),
            (clock, 1, policy),
            (skip, 1, "unexpected cartridge presentation delay"),
            (stick, 16, history),
            (stick, 3, history),
            (stick + 1, 12, history),
            (stick + 2, 12, history),
        ] {
            let mut invalid = original.clone();
            invalid[index] = value;
            let (digest, body) = invalid.split_at_mut(32);
            digest.copy_from_slice(blake3::hash(body).as_bytes());
            let error = core.unserialize(&invalid).unwrap_err();
            assert_eq!(error.to_string(), reason, "byte {index}");
            core.serialize(&mut invalid).unwrap();
            assert!(invalid == original);
        }
    }
}
