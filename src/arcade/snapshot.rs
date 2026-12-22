//! Frame-boundary state, shared by native and libretro. The checksum detects
//! damage; it does not replace structural validation of the decoded machine.
use super::{Core, CoreError, Emulator, Stick};
use retroflux_state::{Reader, Writer};

// Includes space for up to 4096 carried stereo + PSG samples. Keep the host
// buffer fixed even though the actual interpolation tail varies by frame.
pub(super) const SIZE: usize = 240 * 1024;
const VERSION: u16 = 1;
const MAGIC: &[u8] = b"NEO-MVS\0";

impl Core {
    pub(super) fn save(&self, bytes: &mut [u8]) -> Result<(), CoreError> {
        if bytes.len() != SIZE {
            return Err("wrong MVS snapshot length".into());
        }
        let (digest, body) = bytes.split_at_mut(32);
        body.fill(0);
        let mut w = Writer::new(body);
        w.bytes(MAGIC)?;
        w.version(VERSION)?;
        w.bytes(&Self::FIRMWARE_BLAKE3[0].1)?;
        w.bytes(self.board.set().as_bytes())?;
        w.write(&0_u8)?;
        w.write(&self.verification)?;
        w.write(&self.skip_image)?;
        for stick in &self.sticks {
            w.write(&[stick.last_single, stick.previous])?;
        }
        self.board.save(&mut w)?;
        digest.copy_from_slice(blake3::hash(body).as_bytes());
        Ok(())
    }

    pub(super) fn restore(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        if bytes.len() != SIZE {
            return Err("wrong MVS snapshot length".into());
        }
        let (digest, body) = bytes.split_at(32);
        if digest != blake3::hash(body).as_bytes() {
            return Err("damaged MVS snapshot".into());
        }
        let mut r = Reader::new(body);
        if r.bytes(MAGIC.len())? != MAGIC {
            return Err("not an MVS snapshot".into());
        }
        r.version(VERSION)?;
        let set = self.board.set().as_bytes();
        if r.bytes(32)? != Self::FIRMWARE_BLAKE3[0].1
            || r.bytes(set.len())? != set
            || r.read::<u8>()? != 0
            || r.read::<bool>()? != self.verification
        {
            return Err("snapshot firmware, set or clock policy mismatch".into());
        }
        let skip_image = r.read::<bool>()?;
        if skip_image && !self.cartridge {
            return Err("unexpected cartridge presentation delay".into());
        }
        let mut sticks = [Stick::default(), Stick::default()];
        for stick in &mut sticks {
            [stick.last_single, stick.previous] = r.read()?;
            if stick.last_single > 15
                || [3, 12]
                    .into_iter()
                    .any(|axis| stick.last_single & axis == axis || stick.previous & axis == axis)
            {
                return Err("invalid MVS stick history".into());
            }
        }
        // Nothing above changes the running core. Boot commits only after
        // validating all devices and the unused tail of the host buffer.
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
        for index in [32 + MAGIC.len(), 32 + MAGIC.len() + 2, SIZE - 1] {
            let mut invalid = original.clone();
            invalid[index] ^= 1;
            let (digest, body) = invalid.split_at_mut(32);
            digest.copy_from_slice(blake3::hash(body).as_bytes());
            assert!(core.unserialize(&invalid).is_err());
            core.serialize(&mut invalid).unwrap();
            assert!(invalid == running);
        }
    }
}
