use super::*;
use std::io::Write;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

// Standard CRC-32 check string, plus an independent secondary member.
const PROGRAM: Member = Member::new(9, 0xcbf43926);
const EXTRA: Member = Member::new(3, 0x352441c2);

fn fixture(files: &[&[u8]]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (i, bytes) in files.iter().enumerate() {
        zip.start_file(format!("part-{i}"), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn member_identity_uses_size_and_crc_not_order_or_names() {
    let bytes = fixture(&[b"abc", b"123456789"]);
    let mut archive = Archive::open(&bytes).unwrap();
    assert_eq!(
        archive.program(PROGRAM, &[EXTRA], true).unwrap(),
        b"123456789"
    );
    assert!(
        archive
            .program(Member::new(8, PROGRAM.crc), &[EXTRA], true)
            .is_err()
    );
    assert!(archive.program(PROGRAM, &[], true).is_err());
    assert_eq!(archive.program(PROGRAM, &[], false).unwrap(), b"123456789");
}

#[test]
fn missing_and_duplicate_dependencies_fail_even_in_a_multi_bios_archive() {
    for files in [
        vec![b"123456789".as_slice()],
        vec![b"123456789", b"abc", b"abc"],
    ] {
        let bytes = fixture(&files);
        let mut archive = Archive::open(&bytes).unwrap();
        assert!(archive.program(PROGRAM, &[EXTRA], false).is_err());
    }
}

#[test]
fn crc_check_covers_discarded_streams_not_just_the_program() {
    let mut bytes = fixture(&[b"abc", b"123456789"]);
    let offset = bytes.windows(3).position(|w| w == b"abc").unwrap();
    bytes[offset] ^= 1;
    let mut archive = Archive::open(&bytes).unwrap();
    assert!(archive.members().contains(&EXTRA));
    assert!(archive.program(PROGRAM, &[EXTRA], true).is_err());
}

#[test]
fn archive_limit_applies_to_container_bytes_before_indexing() {
    let bytes = vec![0; MAX_ARCHIVE + 1];
    let error = Archive::open(&bytes).err().unwrap();
    assert!(error.contains("64 MiB"));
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
