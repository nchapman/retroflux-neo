use super::*;

fn vectors() -> Vec<u16> {
    let mut words = vec![0; 32768];
    words[..4].copy_from_slice(&[0xff, 0xf000, 0, 0x100]);
    for (level, handler) in [(2, 0x200), (4, 0x280), (6, 0x280)] {
        words[2 * (24 + level) + 1] = handler;
    }
    words
}

fn write_word(value: u16, addr: u32) -> [u16; 4] {
    [0x33fc, value, (addr >> 16) as u16, addr as u16]
}

fn sample(addr: u32, offset: u16) -> [u16; 5] {
    [0x33f9, (addr >> 16) as u16, addr as u16, 0xff, offset]
}

// A ROM-free program for the pinned Cps2Frame observer. Level 2
// samples inputs and the Z80 mailbox, level 4 samples the counters.
fn program() -> Vec<u16> {
    let mut rom = vectors();
    let mut setup = Vec::new();
    for (addr, value) in [
        (0x900002, 0xff00), // red pen 1
        (0x804170, 1),
        (0x80410a, 0x9000), // DMA the sprite page
        (0x700000, 0x2000),
        (0x70000a, 0x8000), // one object, then terminator
        (0x804150, 0x60),
        (0x80414e, 0x80), // raster position
    ] {
        setup.extend(write_word(value, addr));
    }
    setup.extend([0x46fc, 0x2000, 0x60fe]); // unmask, spin
    rom[0x80..0x80 + setup.len()].copy_from_slice(&setup);

    let mut blank = vec![0x5279, 0xff, 0];
    for (addr, offset) in [
        (0x804000, 2),
        (0x804020, 4),
        (0x804030, 6),
        (0x618000, 8),
        (0x804150, 10),
    ] {
        blank.extend(sample(addr, offset));
    }
    blank.extend([0x13f9, 0xff, 1, 0x61, 0x801f, 0x4e73]); // publish frame number, RTE
    rom[0x100..0x100 + blank.len()].copy_from_slice(&blank);

    let mut raster = vec![0x5279, 0xff, 12];
    for (addr, offset) in [
        (0x80414e, 14),
        (0x804150, 16),
        (0x618002, 18),
        (0x618004, 20),
    ] {
        raster.extend(sample(addr, offset));
    }
    raster.push(0x4e73);
    rom[0x140..0x140 + raster.len()].copy_from_slice(&raster);
    rom
}

#[test]
fn dual_cpu_raster_program_matches_fbneo_through_warm_reset() {
    let main = program();
    let z80 = qsound::test_program();
    let samples: Vec<_> = (0..131072)
        .map(|i| ((i * 37) ^ (i >> 6) ^ ((i >> 12) * 11)) as u8)
        .collect();
    let pens = vec![1; 131072];
    let mut board = Board::new(&main, &pens, &z80, &samples, [255; 128]).unwrap();
    let mut trace = blake3::Hasher::new();
    for frame in 0..64 {
        if frame == 32 {
            board.reset();
        }
        let output = board.advance(Cabinet::default()).unwrap();
        assert_eq!((output.pc, output.cycles), (0x13c, 197896));
        assert_eq!(output.screen[0], if frame == 0 { 0 } else { 0xff0000 });
        assert!(output.stereo.iter().flatten().any(|&v| v != 0));
        let (pc, cycles, bank) = (output.pc, output.cycles, output.object_bank);
        let mut data = Vec::with_capacity(384 * 224 * 4 + qsound::PAIRS * 4);
        for &pixel in output.screen {
            data.extend(pixel.to_le_bytes());
        }
        for &sample in output.stereo.iter().flatten() {
            data.extend(sample.to_le_bytes());
        }
        let sound = board.sound();
        assert_eq!(board.system_ram()[0], frame + 1);
        assert_eq!(board.system_ram()[12], frame + 1);
        assert_eq!(sound.shared()[15], frame + 1);
        for field in [
            pc,
            cycles,
            u32::from(sound.pc()),
            sound.cycles() + qsound::CYCLES,
            bank as u32,
        ] {
            trace.update(&field.to_le_bytes());
        }
        trace.update(&data);
        trace.update(board.system_ram());
        trace.update(sound.shared());
        trace.update(sound.work());
    }
    assert_eq!(
        trace.finalize().to_hex().as_str(),
        "96ffe0e24db1986a240be21e7ef0c766e0ecaf8f57ef89b0452d255ecaee6d1c"
    );
}

#[test]
fn main_program_reads_active_low_cabinet_and_pulses_serial_store() {
    let mut main = vectors();
    let mut code = Vec::new();
    for (port, offset) in [(0, 0), (0x10, 2), (0x20, 4)] {
        code.extend(sample(0x804000 + port, offset));
    }
    // EEPROM write word 63, high and low clock writes on the high byte.
    let command = (5u32 << 22) | (63 << 16) | 0xa54c;
    for i in (0..26).rev() {
        let bit = ((command >> i) & 1) as u16;
        for pin in [0x4008, 0x6008] {
            code.extend(write_word(pin | (bit << 12), 0x804040));
        }
    }
    code.push(0x60fe);
    main[0x80..0x80 + code.len()].copy_from_slice(&code);
    let mut board = Board::new(&main, &[1; 256], &[0; 32768], &[], [255; 128]).unwrap();
    board
        .advance(Cabinet {
            players: [0x12, 0x24],
            auxiliary: 0x52,
            system: 0x41,
            service: 4,
        })
        .unwrap();
    assert_eq!(
        &board.system_ram()[..6],
        &[0xed, 0xdb, 0xad, 0xff, 0xfb, 0xbe]
    );
    board.reset();
    assert_eq!(board.configuration()[126..], [0xa5, 0x4c]);
    assert!(board.configuration()[..126].iter().all(|&v| v == 255));
}

#[test]
fn reject_incomplete_devices_before_executing() {
    let mut main = vectors();
    let check = |words: &[u16], pens: &[u8], audio: &[u8]| {
        Board::new(words, pens, audio, &[], [255; 128]).is_err()
    };
    assert!(check(&main[..3], &[0; 256], &[0; 32768]));
    assert!(check(&main, &[], &[0; 32768]));
    assert!(check(&main, &[16; 256], &[0; 32768]));
    assert!(check(&main, &[0; 256], &[]));
    main[3] = 1;
    assert!(check(&main, &[0; 256], &[0; 32768]));
}

#[test]
fn frozen_device_layouts_match_by_id_and_capacity() {
    for (id, pens_mib, z80_chips, sample_mib) in [
        ("avsp", 24, 1, 4),
        ("sfa3", 64, 2, 8),
        ("19xx", 32, 1, 4),
        ("ddsom", 48, 2, 4),
        ("spf2t", 8, 2, 4),
    ] {
        let video = graphics::LAYOUTS.iter().find(|v| v.id == id).unwrap();
        let audio = roms::AUDIO.iter().find(|a| a.id == id).unwrap();
        assert_eq!(video.pen_count(), pens_mib << 20);
        assert_eq!(audio.program.len(), z80_chips);
        assert!(audio.program.iter().all(|chip| chip.size == 0x20000));
        assert_eq!(
            audio.samples.iter().map(|m| m.size).sum::<usize>(),
            sample_mib << 20
        );
    }
}

#[test]
fn generated_device_zip_drives_independent_boards() {
    use crate::media::Member;
    use std::io::{Cursor, Write};
    use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut write = |name: &str, data: &[u8]| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    };
    write("unused", b"ignored");
    write("sample2", &[42; 65536]);
    write("audio", &qsound::test_program());
    write("sample1", &[63; 65536]);
    // The second bank has twice the chip size. Mark the first longword
    // in each block to check both interleave passes and the bank gap.
    for i in 0..8 {
        let mut chip = vec![0; if i < 4 { 0x80000 } else { 0x100000 }];
        chip[0] = 0x80 >> i;
        chip[3] = 1 << i;
        if i >= 4 {
            chip[0x80000] = 1 << i;
        }
        write(&format!("chip{i}"), &chip);
    }
    let bytes = zip.finish().unwrap().into_inner();
    let mut directory = ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut member = |i| {
        let f = directory.by_index(i).unwrap();
        Member::new(f.size() as usize, f.crc32())
    };
    let mut audio = [roms::Layout {
        id: "test",
        program: &[member(2)],
        samples: [member(3), member(1)],
    }];
    let video = [graphics::Layout {
        id: "test",
        banks: &[
            (0x80000, std::array::from_fn(|i| member(i + 4).crc)),
            (0x100000, std::array::from_fn(|i| member(i + 8).crc)),
        ],
    }];
    let media = Media::load_from(&bytes, &video, &audio).unwrap();
    assert_eq!(media.id(), "test");
    let pens = media.graphics.pens();
    assert_eq!(pens.len(), 0x1000000);
    assert_eq!(&pens[..2], &[1, 4]);
    assert_eq!(&pens[10..12], &[1, 4]);
    assert_eq!(&pens[0x200006..0x200008], &[8, 2]);
    assert!(pens[0x400000..0x800000].iter().all(|&p| p == 15));
    assert_eq!(&pens[0x800004..0x800006], &[1, 4]);
    assert_eq!(&pens[0xc00002..0xc00004], &[4, 1]);
    let main = program();
    let mut board = media.power_on(&main, [255; 128]).unwrap();
    let other = media.power_on(&main, [0; 128]).unwrap();
    board.advance(Cabinet::default()).unwrap();
    let output = board.advance(Cabinet::default()).unwrap();
    assert_eq!(output.screen[0], 0xff0000);
    assert!(output.stereo.iter().flatten().any(|&v| v != 0));
    assert_eq!(board.sound().shared()[15], 2);
    assert_eq!(other.sound().shared()[15], 0);
    assert_eq!(other.configuration(), &[0; 128]);
    audio[0].id = "different";
    assert!(matches!(Media::load_from(&bytes, &video, &audio), Err(e) if e.contains("mismatched")));
}
