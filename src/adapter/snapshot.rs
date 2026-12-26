//! Frame-boundary state, shared by native and libretro. The checksum detects
//! damage; it does not replace structural validation of the decoded machine.
use super::{Core, CoreError, Emulator, Stick};
use retroflux_state::{Reader, Writer};

// Includes space for up to 4096 carried stereo + PSG samples. Keep the host
// buffer fixed even though the actual interpolation tail varies by frame.
pub(super) const SIZE: usize = 240 * 1024;
// Keep the original two-player profile byte-compatible. Four-player
// wiring stores two additional stick histories before the CPU payload.
const VERSION: u16 = 1;
const MAGIC: &[u8] = b"NEO-MVS\0";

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
        w.bytes(&Self::FIRMWARE_BLAKE3[0].1)?;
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
        let firmware = &Self::FIRMWARE_BLAKE3[0].1;
        let set = self.board.set();
        if r.bytes(firmware.len())? != firmware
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
    use retroflux_sdk::Content;

    #[test]
    fn reject_unknown_versions_and_noncanonical_tails_even_with_a_valid_checksum() {
        let mut core = Core::load(Content::None).unwrap();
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
    fn reject_headers_and_input_history_from_another_configuration() {
        let mut core = Core::load(Content::None).unwrap();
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
