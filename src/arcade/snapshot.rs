//! Frame-boundary state, shared by native and libretro. The checksum detects
//! damage; it does not replace structural validation of the decoded machine.
use super::{Board, Core, CoreError, Emulator, Stick};
use retroflux_state::{Reader, Writer};

// Includes space for up to 4096 carried stereo + PSG samples. Keep the host
// buffer fixed even though the actual interpolation tail varies by frame.
pub(super) const SIZE: usize = 240 * 1024;
pub(super) const CPS_SIZE: usize = 320 * 1024;
pub(super) const PAC_SIZE: usize = 16 * 1024;
const VERSION: u16 = 1;
const MAGIC: &[u8] = b"NEO-MVS\0";

impl Core {
    // Keep the original MVS wire format. Standard CPS-1 has neither
    // board firmware nor a clock option; bind to its validated parent.
    fn identity(&self) -> (&'static [u8], &'static [u8], &'static str) {
        match &self.board {
            Board::Mvs(board) => (MAGIC, &Self::FIRMWARE_BLAKE3[0].1, board.set()),
            Board::Cps(board) => (b"NEO-CPS1", &[], board.set()),
            Board::Pac(board) => (b"NEO-PAC1", &[], board.set()),
        }
    }

    pub(super) fn save(&self, bytes: &mut [u8]) -> Result<(), CoreError> {
        if bytes.len() != self.state_bytes() {
            return Err("wrong snapshot length".into());
        }
        let (digest, body) = bytes.split_at_mut(32);
        body.fill(0);
        let mut w = Writer::new(body);
        let (magic, firmware, set) = self.identity();
        w.bytes(magic)?;
        w.version(VERSION)?;
        w.bytes(firmware)?;
        w.bytes(set.as_bytes())?;
        w.write(&0_u8)?;
        w.write(&self.verification)?;
        w.write(&self.skip_image)?;
        for stick in &self.sticks {
            w.write(&[stick.last_single, stick.previous])?;
        }
        match &self.board {
            Board::Mvs(board) => board.save(&mut w)?,
            Board::Cps(board) => board.save(&mut w)?,
            Board::Pac(board) => board.save(&mut w)?,
        }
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
        let (magic, firmware, set) = self.identity();
        if r.bytes(magic.len())? != magic {
            return Err("snapshot board mismatch".into());
        }
        r.version(VERSION)?;
        if r.bytes(firmware.len())? != firmware
            || r.bytes(set.len())? != set.as_bytes()
            || r.read::<u8>()? != 0
            || r.read::<bool>()? != self.verification
        {
            return Err("snapshot firmware, set or clock policy mismatch".into());
        }
        let skip_image = r.read::<bool>()?;
        if skip_image && !self.cartridge && matches!(self.board, Board::Mvs(_)) {
            return Err("unexpected cartridge presentation delay".into());
        }
        let mut sticks = [Stick::default(), Stick::default()];
        for stick in &mut sticks {
            [stick.last_single, stick.previous] = r.read()?;
            if (matches!(self.board, Board::Pac(_)) && (stick.last_single | stick.previous) != 0)
                || stick.last_single > 15
                || (matches!(self.board, Board::Cps(_)) && stick.previous > 15)
                || [3, 12]
                    .into_iter()
                    .any(|axis| stick.last_single & axis == axis || stick.previous & axis == axis)
            {
                return Err("invalid stick history".into());
            }
        }
        // Board restore commits only after checking the entire payload.
        match &mut self.board {
            Board::Mvs(board) => board.restore(r, body.len(), self.cartridge && !skip_image)?,
            Board::Cps(board) => board.restore(r, body.len(), !skip_image)?,
            Board::Pac(board) => board.restore(r, body.len(), !skip_image)?,
        }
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
    fn maze_reset_steps_once_and_preserves_the_presentation_boundary() {
        let mut core = Core::standalone(Board::Pac(Box::new(crate::pac::trace::board())));
        let info = core.av_info();
        assert_eq!((info.geometry.width, info.geometry.height), (288, 224));
        assert_eq!(info.geometry.aspect_ratio, Some(3.0 / 4.0));
        assert_eq!(
            (info.frames_per_second, info.sample_rate_hz),
            (60.0, 48000.0)
        );
        assert_eq!(core.save_ram_bytes(), 0);
        assert_eq!(core.state_bytes(), PAC_SIZE);
        let mut cold = vec![0; PAC_SIZE];
        core.serialize(&mut cold).unwrap();
        core.skip_image = false;
        core.reset();
        assert!(core.skip_image);
        assert_eq!(core.system_ram()[0x1001], 120);
        let mut reset = cold.clone();
        core.serialize(&mut reset).unwrap();
        core.unserialize(&cold).unwrap();
        assert_eq!(core.system_ram()[0x1001], 0);
        core.unserialize(&reset).unwrap();
        assert_eq!(core.system_ram()[0x1001], 120);
        let mut bad = cold.clone();
        bad[PAC_SIZE - 1] = 1;
        let (digest, body) = bad.split_at_mut(32);
        digest.copy_from_slice(blake3::hash(body).as_bytes());
        assert!(core.unserialize(&bad).is_err());
        core.serialize(&mut bad).unwrap();
        assert!(bad == reset);
    }

    #[test]
    fn cps_restore_retains_work_ram_and_rejects_foreign_or_invalid_states_atomically() {
        let mut core = Core::from_cps(crate::cps::test_board(0));
        let other = Core::from_cps(crate::cps::test_board(1));
        assert_eq!(core.save_ram_bytes(), 0);
        assert_eq!(core.state_bytes(), CPS_SIZE);
        let mut original = vec![0; CPS_SIZE];
        core.serialize(&mut original).unwrap();
        core.reset();
        assert_eq!(core.system_ram()[0], 1);
        assert!(core.skip_image);
        let mut running = original.clone();
        core.serialize(&mut running).unwrap();
        let mut invalid = vec![0; CPS_SIZE];
        other.serialize(&mut invalid).unwrap();
        assert!(core.unserialize(&invalid).is_err());
        assert!(core.unserialize(&original[1..]).is_err());
        for index in [32, 40, CPS_SIZE - 1] {
            invalid.copy_from_slice(&original);
            invalid[index] ^= 1;
            let (digest, body) = invalid.split_at_mut(32);
            digest.copy_from_slice(blake3::hash(body).as_bytes());
            assert!(core.unserialize(&invalid).is_err());
            core.serialize(&mut invalid).unwrap();
            assert!(invalid == running);
        }
        core.reset();
        assert_eq!(core.system_ram()[0], 2);
        core.unserialize(&running).unwrap();
        assert_eq!(core.system_ram()[0], 1);
        core.reset();
        assert_eq!(core.system_ram()[0], 2);
        core.unserialize(&original).unwrap();
        assert_eq!(core.system_ram()[0], 0);
    }

    #[test]
    fn reject_unknown_versions_and_noncanonical_tails_even_with_a_valid_checksum() {
        let mut core = Core::load(Content::None).unwrap();
        let mut original = vec![0; SIZE];
        core.serialize(&mut original).unwrap();
        // The last corruption is discovered only after decoding all devices.
        let Board::Mvs(board) = &mut core.board else {
            unreachable!()
        };
        board.advance(Default::default()).unwrap();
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
