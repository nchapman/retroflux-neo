use super::*;
use std::io::Write;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

// Standard CRC-32 check string, plus an independent secondary member.
const PROGRAM: Member = Member::new(9, 0xcbf43926);
const EXTRA: Member = Member::new(3, 0x352441c2);

fn crc_table() -> [u32; 256] {
    std::array::from_fn(|i| {
        (0..8).fold(i as u32, |crc, _| {
            (crc >> 1) ^ if crc & 1 != 0 { 0xedb88320 } else { 0 }
        })
    })
}

pub(crate) fn crc32(data: &[u8]) -> u32 {
    let table = crc_table();
    !data.iter().fold(!0, |crc, &byte| {
        table[(crc as u8 ^ byte) as usize] ^ (crc >> 8)
    })
}

/// Choose the last four bytes of generated data so that it has the size and
/// CRC of a catalog member. No original ROM contents are involved.
pub(crate) fn generated(member: Member, mut data: Vec<u8>) -> Vec<u8> {
    assert!(data.len() + 4 <= member.size);
    data.resize(member.size, 0);
    let table = crc_table();
    let end = member.size - 4;
    let start = !crc32(&data[..end]);
    // Each table entry has a distinct top byte, so the CRC runs backward.
    let bytes = (0..4).fold(!member.crc, |crc, _| {
        let index = table.iter().position(|v| v >> 24 == crc >> 24).unwrap();
        ((crc ^ table[index]) << 8) | index as u32
    });
    data[end..].copy_from_slice(&(bytes ^ start).to_le_bytes());
    data
}

#[test]
fn generated_members_pass_the_archive_checks() {
    let data = generated(Member::new(16, 0x12345678), vec![7, 8, 9]);
    assert_eq!(&data[..4], &[7, 8, 9, 0]);
    let bytes = fixture(&[&data]);
    let mut archive = Archive::open(&bytes).unwrap();
    assert_eq!(
        archive.read_first(Member::new(16, 0x12345678)).unwrap(),
        data
    );
}

pub(crate) fn fixture(files: &[&[u8]]) -> Vec<u8> {
    named_fixture(
        files
            .iter()
            .enumerate()
            .map(|(i, &bytes)| (format!("part-{i}"), bytes)),
    )
}

pub(crate) fn named_fixture<'a>(
    files: impl IntoIterator<Item = (impl Into<String>, &'a [u8])>,
) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in files {
        zip.start_file(name.into(), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn member_identity_uses_size_and_crc_not_order_or_names() {
    let bytes = fixture(&[b"abc", b"123456789"]);
    let mut archive = Archive::open(&bytes).unwrap();
    assert_eq!(archive.read_first(PROGRAM).unwrap(), b"123456789");
    assert_eq!(archive.read_first(EXTRA).unwrap(), b"abc");
    assert!(archive.read_first(Member::new(8, PROGRAM.crc)).is_err());
    assert!(archive.read_first(Member::new(9, PROGRAM.crc ^ 1)).is_err());
}

#[test]
fn reading_a_damaged_member_fails_its_crc() {
    let mut bytes = fixture(&[b"abc", b"123456789"]);
    let offset = bytes.windows(3).position(|w| w == b"abc").unwrap();
    bytes[offset] ^= 1;
    for open in [Archive::open, Archive::open_firmware] {
        let mut archive = open(&bytes).unwrap();
        assert!(archive.members().contains(&EXTRA));
        assert!(archive.read_first(EXTRA).is_err());
        assert!(archive.read_first(PROGRAM).is_ok());
    }
}

#[test]
fn firmware_ignores_folders_notes_and_copies_that_a_cartridge_may_not_have() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.add_directory("neogeo", options).unwrap();
    for (name, bytes) in [
        ("neogeo/README.txt", b"notes".as_slice()),
        ("neogeo/a.rom", b"123456789"),
        ("copy of a.rom", b"123456789"),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    assert!(Archive::open(&bytes).is_err());
    let mut archive = Archive::open_firmware(&bytes).unwrap();
    assert_eq!(archive.read_first(PROGRAM).unwrap(), b"123456789");
    assert!(archive.read_first(EXTRA).unwrap_err().contains("352441c2"));
}

#[test]
fn firmware_limits_apply_before_indexing() {
    let bytes = vec![0; MAX_FIRMWARE + 1];
    let error = Archive::open_firmware(&bytes).err().unwrap();
    assert!(error.contains("16 MiB"));
    assert!(Archive::open_firmware(&[]).is_err());
    let crowded = fixture(&vec![b"".as_slice(); MAX_FIRMWARE_ENTRIES + 1]);
    let error = Archive::open_firmware(&crowded).err().unwrap();
    assert!(error.contains("too many"));
}

#[test]
fn a_decoy_directory_cannot_hide_the_number_of_firmware_entries() {
    // The last end record claims two entries, but its second header is blank and
    // its directory stops a byte short of it. The reader then takes the record
    // for stray data and falls back to the crowded directory before it.
    let mut bytes = fixture(&vec![b"".as_slice(); MAX_FIRMWARE_ENTRIES + 1]);
    let header = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let name = usize::from(u16::from_le_bytes([bytes[header + 28], bytes[header + 29]]));
    let first = bytes[header..header + 46 + name].to_vec();
    let offset = u32::try_from(bytes.len()).unwrap();
    bytes.extend(&first);
    bytes.extend([0; 46]);
    bytes.extend(b"PK\x05\x06\0\0\0\0\x02\0\x02\0");
    bytes.extend(u32::try_from(first.len() + 45).unwrap().to_le_bytes());
    bytes.extend(offset.to_le_bytes());
    bytes.extend([0, 0]);
    let error = Archive::open_firmware(&bytes).err().unwrap();
    assert!(error.contains("too many"), "{error}");
}

#[test]
fn archive_limit_applies_to_container_bytes_before_indexing() {
    let bytes = vec![0; MAX_ARCHIVE + 1];
    let error = Archive::open(&bytes).err().unwrap();
    assert!(error.contains("128 MiB"));
}

#[test]
fn rejects_invalid_oversized_and_duplicate_directories() {
    assert!(Archive::open(&[]).is_err());
    assert!(Archive::open(&fixture(&[b"abc".as_slice(); MAX_ENTRIES + 1])).is_err());
    let mut bytes = fixture(&[b"abc", b"123456789"]);
    while let Some(i) = bytes.windows(6).position(|w| w == b"part-1") {
        bytes[i + 5] = b'0';
    }
    assert!(Archive::open(&bytes).is_err());
}

fn slots(bytes: &[u8]) -> Result<Option<Vec<Option<Vec<u8>>>>, String> {
    slot_archives(bytes)?.map(Iterator::collect).transpose()
}

#[test]
fn slots_are_inflated_only_when_reached() {
    let game = fixture(&[b"abc"]);
    let mut bytes = named_fixture(["slot1.zip", "slot2.zip"].map(|name| (name, game.as_slice())));
    let second = bytes.windows(3).rposition(|w| w == b"abc").unwrap();
    bytes[second] ^= 1;
    let mut slots = slot_archives(&bytes).unwrap().unwrap();
    assert_eq!(slots.next(), Some(Ok(Some(game))));
    assert!(slots.next().unwrap().is_err());
    assert!(slots.next().is_none());
}

#[test]
fn only_exact_reserved_names_select_slot_mode() {
    let bytes = named_fixture(
        ["chip.zip", "Slot1.zip", "slot7.zip", "dir/slot2.zip"]
            .map(|name| (name, b"abc".as_slice())),
    );
    assert_eq!(slots(&bytes).unwrap(), None);
    assert_eq!(slots(&fixture(&[b"abc"])).unwrap(), None);
}

#[test]
fn slot_order_preserves_holes_and_stops_at_last_supplied_slot() {
    let first = fixture(&[b"abc"]);
    let third = fixture(&[b"123456789"]);
    let bytes = named_fixture([("slot3.zip", third.as_slice()), ("slot1.zip", &first)]);
    assert_eq!(
        slots(&bytes).unwrap(),
        Some(vec![Some(first), None, Some(third)])
    );
}

#[test]
fn all_six_slots_can_hold_identical_cartridges() {
    let game = fixture(&[b"abc"]);
    let bytes = named_fixture(SLOT_NAMES.map(|name| (name, game.as_slice())));
    assert_eq!(slots(&bytes).unwrap(), Some(vec![Some(game); 6]));
}

#[test]
fn rejects_missing_slots_paths_and_extra_members() {
    let game = fixture(&[b"abc"]);
    for names in [
        &["slot1.zip"][..],
        &["slot2.zip", "slot3.zip"],
        &["slot1.zip", "slot2.zip", "dir/slot3.zip"],
        &["slot1.zip", "slot2.zip", "chip"],
        &["slot1.zip", "slot2.zip", "slot7.zip"],
    ] {
        let bytes = named_fixture(names.iter().map(|&name| (name, game.as_slice())));
        assert!(slots(&bytes).is_err(), "{names:?}");
    }
}

#[test]
fn rejects_mismatched_headers_and_duplicate_slots() {
    let game = fixture(&[b"abc"]);
    let mut bytes =
        named_fixture(["slot1.zip", "slot2.zip", "slot3.zip"].map(|name| (name, game.as_slice())));
    for _ in 0..2 {
        let offset = bytes.windows(9).position(|w| w == b"slot3.zip").unwrap();
        bytes[offset + 4] = b'2';
        assert!(slots(&bytes).is_err());
    }
}

#[test]
fn validates_all_declared_sizes_before_reading_and_checks_crc_and_length() {
    let game = fixture(&[b"abc"]);
    let mut bytes = named_fixture(["slot1.zip", "slot2.zip"].map(|name| (name, game.as_slice())));
    // Patch slot 2's uncompressed length in both the local and central headers.
    let mut names = bytes
        .windows(9)
        .enumerate()
        .filter(|(_, w)| *w == b"slot2.zip");
    let local = names.next().unwrap().0 - 8;
    let central = names.next().unwrap().0 - 22;
    let data = bytes.windows(3).position(|w| w == b"abc").unwrap();
    bytes[data] ^= 1;
    assert!(slots(&bytes).unwrap_err().contains("invalid data"));
    for offset in [local, central] {
        bytes[offset..offset + 4].copy_from_slice(&((MAX_ARCHIVE + 1) as u32).to_le_bytes());
    }
    assert!(slots(&bytes).unwrap_err().contains("128 MiB"));
    bytes[data] ^= 1;
    for size in [game.len() - 1, game.len() + 1] {
        for offset in [local, central] {
            bytes[offset..offset + 4].copy_from_slice(&(size as u32).to_le_bytes());
        }
        assert!(slots(&bytes).is_err());
    }
}

#[test]
fn slot_container_limit_applies_before_indexing() {
    let bytes = vec![0; MAX_CONTAINER + 1];
    assert!(slots(&bytes).unwrap_err().contains("769 MiB"));
}
