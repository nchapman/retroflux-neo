//! Stored ZIPs and generated catalog chips shared by tests and the native bench.
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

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
pub(crate) fn chip(size: usize, crc: u32, mut data: Vec<u8>) -> Vec<u8> {
    assert!(data.len() + 4 <= size);
    data.resize(size, 0);
    let table = crc_table();
    let end = size - 4;
    let start = !crc32(&data[..end]);
    // Each table entry has a distinct top byte, so the CRC runs backward.
    let bytes = (0..4).fold(!crc, |crc, _| {
        let index = table.iter().position(|v| v >> 24 == crc >> 24).unwrap();
        ((crc ^ table[index]) << 8) | index as u32
    });
    data[end..].copy_from_slice(&(bytes ^ start).to_le_bytes());
    data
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
