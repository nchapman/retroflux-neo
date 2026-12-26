//! In-memory ZIPs only. Never extract paths or search for parent archives.

use std::io::{Cursor, Read};
use zip::{ZipArchive, unstable::read::ZipIterable};

// Allow a stored ZIP of the largest standard cartridges in the catalog
// (over 63 MiB). Extracted data is bounded separately by each socket size.
const MAX_ARCHIVE: usize = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;
const SLOT_NAMES: [&str; 6] = [
    "slot1.zip",
    "slot2.zip",
    "slot3.zip",
    "slot4.zip",
    "slot5.zip",
    "slot6.zip",
];
const MAX_CONTAINER: usize = SLOT_NAMES.len() * MAX_ARCHIVE + (1 << 20);

type SlotArchives = Vec<Option<Vec<u8>>>;

/// Only exact reserved names select multi-slot mode. The adapter opens each
/// occupied slot as an ordinary cartridge, never as another container.
pub(crate) fn slot_archives(bytes: &[u8]) -> Result<Option<SlotArchives>, String> {
    let mut archive = Archive::open_bounded(bytes, MAX_CONTAINER)?;
    let slots = SLOT_NAMES.map(|name| archive.zip.index_for_name_raw(name.as_bytes()));
    let Some(last) = slots.iter().rposition(Option::is_some) else {
        return Ok(None);
    };
    if slots[0].is_none() || last == 0 {
        return Err("expected slot1.zip and at least one other slot".into());
    }
    if slots.iter().flatten().count() != archive.members.len() {
        return Err("unexpected member in MVS slot container".into());
    }
    if archive
        .members
        .iter()
        .any(|member| member.size > MAX_ARCHIVE)
    {
        return Err(format!("slot archive exceeds {} MiB", MAX_ARCHIVE >> 20));
    }

    // Different slots can legitimately hold byte-identical cartridges.
    let mut result = Vec::with_capacity(last + 1);
    for &index in &slots[..=last] {
        result.push(index.map(|i| archive.read_index(i)).transpose()?);
    }
    Ok(Some(result))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Member {
    pub size: usize,
    pub crc: u32,
}

impl Member {
    pub const fn new(size: usize, crc: u32) -> Self {
        Self { size, crc }
    }
}

pub(crate) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    members: Vec<Member>,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, String> {
        Self::open_bounded(bytes, MAX_ARCHIVE)
    }

    fn open_bounded(bytes: &'a [u8], limit: usize) -> Result<Self, String> {
        if bytes.len() > limit {
            return Err(format!("ROM archive exceeds {} MiB", limit >> 20));
        }
        // Check the count before building an index from the central directory.
        let reader = Cursor::new(bytes);
        let directory =
            ZipIterable::try_new(reader.clone(), Default::default()).map_err(zip_error)?;
        if directory.len() > MAX_ENTRIES {
            return Err("too many archive members".into());
        }
        let mut zip = ZipArchive::new(reader).map_err(zip_error)?;
        if zip.len() != directory.len() || zip.has_duplicate_names() {
            return Err("inconsistent or duplicate ZIP entries".into());
        }
        zip.validate_header_consistency().map_err(zip_error)?;
        let mut members = Vec::with_capacity(zip.len());
        for i in 0..zip.len() {
            let file = zip.by_index_data(i).map_err(zip_error)?;
            if !file.is_file() {
                return Err("expected only regular ROM files".into());
            }
            let size = usize::try_from(file.size()).map_err(|_| "invalid member size")?;
            members.push(Member::new(size, file.crc32()));
        }
        Ok(Self { zip, members })
    }

    /// Match by size and CRC, not filename or order. Only the selected program
    /// remains resident. Read all required streams through EOF for CRC checking.
    pub fn program(
        &mut self,
        program: Member,
        others: &[Member],
        exact: bool,
    ) -> Result<Vec<u8>, String> {
        if exact && self.members.len() != others.len() + 1 {
            return Err("unexpected parent member count".into());
        }
        let program = self.read(program)?;
        for &member in others {
            self.read(member)?;
        }
        Ok(program)
    }

    pub(crate) fn members(&self) -> &[Member] {
        &self.members
    }

    pub(crate) fn read(&mut self, member: Member) -> Result<Vec<u8>, String> {
        let mut matches = self
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| **m == member);
        let Some((index, _)) = matches.next() else {
            return Err(format!("missing member with CRC {:08x}", member.crc));
        };
        if matches.next().is_some() {
            return Err(format!("ambiguous member with CRC {:08x}", member.crc));
        }
        self.read_index(index)
    }

    // Callers first match a catalog size or check the per-slot archive limit.
    fn read_index(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let member = self.members[index];
        let mut file = self.zip.by_index(index).map_err(zip_error)?;
        let mut data = Vec::with_capacity(member.size);
        let invalid = |_| format!("invalid data for CRC {:08x}", member.crc);
        file.by_ref()
            .take(member.size as u64)
            .read_to_end(&mut data)
            .map_err(invalid)?;
        // Probe EOF for CRC and excess data without growing the bounded buffer.
        if data.len() != member.size || file.read(&mut [0]).map_err(invalid)? != 0 {
            return Err(format!("wrong length for CRC {:08x}", member.crc));
        }
        Ok(data)
    }
}

#[cfg(test)]
pub(crate) mod tests;

fn zip_error(error: zip::result::ZipError) -> String {
    format!("invalid ROM archive: {error}")
}
