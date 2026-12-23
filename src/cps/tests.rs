use super::catalog::A_BOARD_PLDS;
use super::*;
use crate::media::Member;
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

// CRCs for the generated patterns below, not for any game data. Exercise the
// production layouts with full-size program chips and tiny ancillary streams.
const LANES: &[[Member; 2]] = &[
    [
        Member::new(0x20000, 0x7a40b712),
        Member::new(0x20000, 0xf504f86a),
    ],
    [
        Member::new(0x20000, 0x95001d3f),
        Member::new(0x20000, 0x81fc8f55),
    ],
    [
        Member::new(0x20000, 0xc3a56580),
        Member::new(0x20000, 0x054f5aff),
    ],
    [
        Member::new(0x20000, 0x4716b02a),
        Member::new(0x20000, 0x2cb67e2b),
    ],
];

fn generated(parent: &Set) -> Set {
    const SOUND: Member = Member::new(5, 0x1c1584bb);
    const PLDS: &[Member] = &[Member::new(3, 0x282730a8)];
    Set {
        id: parent.id,
        wiring: parent.wiring,
        lanes: &LANES[..parent.lanes.len()],
        tail: parent
            .tail
            .map(|(m, order)| (Member::new(m.size, 0x33c0b213), order)),
        tiles: &[],
        sound: SOUND,
        samples: &[],
        optional: PLDS,
    }
}

fn fixture(set: &Set, ancillary: &[&[u8]]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (i, bytes) in ancillary.iter().enumerate() {
        zip.start_file(format!("extra{i}"), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    if set.tail.is_some() {
        zip.start_file("tail", options).unwrap();
        zip.write_all(&[0x71, 0x4e].repeat(0x40000)).unwrap();
    }
    for i in (0..set.lanes.len() * 2).rev() {
        let mut chip = vec![0x11 * (i as u8 + 1); 0x20000];
        match i {
            0 => chip[..4].copy_from_slice(&[0, 0xab, 0xfa, 0]),
            1 => chip[..4].copy_from_slice(&[0xff, 0x10, 8, 2]),
            _ => {}
        }
        chip[0x1ffff] ^= 0xff;
        zip.start_file(format!("chip{i}"), options).unwrap();
        zip.write_all(&chip).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn parent_manifests_have_distinct_members_and_fill_the_rom_window() {
    for (set, required, optional) in [
        (&SETS[0], 12, 7),
        (&SETS[1], 23, 8),
        (&SETS[2], 26, 7),
        (&SETS[3], 16, 7),
        (&SETS[4], 12, 7),
    ] {
        let mut members: Vec<_> = set.lanes.iter().flatten().copied().collect();
        members.extend(set.tail.map(|(member, _)| member));
        assert_eq!(members.iter().map(|m| m.size).sum::<usize>(), 0x100000);
        members.extend_from_slice(set.tiles);
        members.push(set.sound);
        members.extend_from_slice(set.samples);
        assert_eq!(members.len(), required);
        members.extend_from_slice(A_BOARD_PLDS);
        members.extend_from_slice(set.optional);
        assert_eq!(members.len(), required + optional);
        for (i, member) in members.iter().enumerate() {
            assert!(!members[..i].contains(member));
        }
    }
}

#[test]
fn every_revision_resolves_by_sockets_without_requiring_plds() {
    let all = || SETS.iter().chain(variants::SETS);
    for set in all() {
        let mut sockets: Vec<_> = set.required().collect();
        sockets.reverse();
        assert_eq!(
            set.lanes.len() * 0x40000 + set.tail.map_or(0, |(m, _)| m.size),
            0x100000
        );
        for optional in std::iter::once(None).chain(set.optional_members().map(Some)) {
            sockets.extend(optional);
            let ids: Vec<_> = all()
                .filter(|s| s.matches(&sockets))
                .map(|s| s.id)
                .collect();
            assert_eq!(ids, [set.id]);
        }
        for (i, socket) in sockets.iter().enumerate() {
            assert!(!sockets[..i].contains(socket), "{}", set.id);
        }
        sockets.remove(0);
        assert!(!set.matches(&sockets));
    }
}

#[test]
fn all_parents_fetch_from_rom_in_cpu_byte_order() {
    for (parent, id, word, fourth, last) in [
        (&SETS[0], "ffight", 0x4e71, 0x4e71, 0x4e71),
        (&SETS[1], "sf2", 0x5566, 0x7788, 0x8877),
        (&SETS[2], "ghouls", 0x714e, 0x714e, 0x714e),
        (&SETS[3], "strider", 0x4e71, 0x4e71, 0x4e71),
        (&SETS[4], "1941", 0x4e71, 0x4e71, 0x4e71),
    ] {
        let set = generated(parent);
        let bytes = fixture(&set, &[b"pld", b"tiles"]);
        assert!(ProgramBus::load(&bytes).is_err());
        let bus = ProgramBus::load_from(&bytes, &[set]).unwrap();
        assert_eq!(
            bus.reset_fetch().unwrap(),
            ResetFetch {
                set: id,
                stack: 0x00ffab10,
                pc: 0xfa080002,
                word,
            }
        );
        assert_eq!(bus.read_word(0x03fffe), Some(0xeedd));
        assert_eq!(bus.read_word(0x040000), Some(0x3344));
        assert_eq!(bus.read_word(0x07fffe), Some(0xccbb));
        assert_eq!(bus.read_word(0x080000), Some(word));
        assert_eq!(bus.read_byte(0xff080000), Some((word >> 8) as u8));
        assert_eq!(bus.read_byte(0x080001), Some(word as u8));
        assert_eq!(bus.read_word(0x0c0000), Some(fourth));
        assert_eq!(bus.read_word(0x0ffffe), Some(last));
        assert_eq!(bus.read_byte(0x0fffff), Some(last as u8));
        assert_eq!(bus.read_word(1), None);
        assert_eq!(bus.read_word(0x100000), None);
        assert_eq!(bus.read_byte(0xff0000), None);
    }
}

#[test]
fn audio_chips_load_in_socket_order_and_reject_corrupt_sample_data() {
    const SAMPLES: &[Member] = &[Member::new(5, 0x63d16616), Member::new(5, 0xfad837ac)];
    let sets = [Set {
        samples: SAMPLES,
        ..generated(&SETS[0])
    }];
    let mut bytes = fixture(&sets[0], &[b"bankB", b"tiles", b"bankA"]);
    let bus = ProgramBus::load_from(&bytes, &sets).unwrap();
    assert_eq!(bus.audio.program, b"tiles");
    assert_eq!(bus.audio.samples, b"bankAbankB");
    let at = bytes.windows(5).position(|v| v == b"bankB").unwrap();
    bytes[at] ^= 1;
    assert!(ProgramBus::load_from(&bytes, &sets).is_err());
}

#[test]
fn optional_chips_may_be_absent_but_no_unlisted_or_duplicate_chips_are_allowed() {
    let sets = [generated(&SETS[0])];
    let load = |files: &[&[u8]]| ProgramBus::load_from(&fixture(&sets[0], files), &sets);
    assert!(load(&[b"tiles"]).is_ok());
    assert!(load(&[]).is_err());
    assert!(load(&[b"other"]).is_err());
    assert!(load(&[b"tiles", b"other"]).is_err());
    assert!(load(&[b"tiles", b"pld", b"pld"]).is_err());
    assert!(load(&[b"pld", b"pld"]).is_err());
}

#[test]
fn corrupt_required_and_optional_streams_fail_even_when_the_directory_matches() {
    let sets = [generated(&SETS[1])];
    for pattern in [b"tiles".as_slice(), b"pld", &[0x55; 8]] {
        let mut bytes = fixture(&sets[0], &[b"tiles", b"pld"]);
        let offset = bytes
            .windows(pattern.len())
            .position(|w| w == pattern)
            .unwrap();
        bytes[offset] ^= 1;
        let err = ProgramBus::load_from(&bytes, &sets).err().unwrap();
        assert!(err.contains("invalid data"), "{err}");
    }
}

#[test]
fn shared_first_lane_does_not_hide_the_only_complete_revision() {
    let sibling = Set {
        id: "sibling",
        sound: Member::new(5, 0x63d16616),
        ..generated(&SETS[1])
    };
    let sets = [generated(&SETS[1]), sibling];
    for (chip, id) in [(b"tiles", "sf2"), (b"bankA", "sibling")] {
        let bytes = fixture(&sets[0], &[chip]);
        let bus = ProgramBus::load_from(&bytes, &sets).unwrap();
        assert_eq!(bus.reset_fetch().unwrap().set, id);
    }
    let mixed = fixture(&sets[0], &[b"tiles", b"bankA"]);
    assert!(ProgramBus::load_from(&mixed, &sets).is_err());
}

#[test]
fn two_matching_program_identities_are_ambiguous() {
    let other = Set {
        lanes: &LANES[1..],
        ..generated(&SETS[0])
    };
    let sets = [generated(&SETS[1]), other];
    let bytes = fixture(&sets[0], &[b"tiles"]);
    // Only the first layout is complete; the other needs a missing tail.
    assert_eq!(ProgramBus::load_from(&bytes, &sets).unwrap().set, "sf2");
    let duplicate = Set {
        id: "duplicate",
        ..generated(&SETS[1])
    };
    let err = ProgramBus::load_from(&bytes, [&sets[0], &duplicate])
        .err()
        .unwrap();
    assert!(err.contains("multiple CPS-1"));
}

#[test]
fn reset_rejects_odd_and_unmapped_fetches() {
    for (high, low) in [(0, 1), (0x10, 0)] {
        let bus = ProgramBus {
            set: "fixture",
            pixels: Vec::new(),
            stars: Vec::new(),
            audio: Default::default(),
            wiring: SETS[0].wiring,
            words: vec![0, 0, high, low],
        };
        assert!(bus.reset_fetch().is_err());
    }
}

#[test]
fn graphics_banks_change_bus_width_and_share_raw_lanes_with_stars() {
    const TILES: &[Member] = &[
        Member::new(0x80000, 0x60a29683),
        Member::new(0x80000, 0xac7163ea),
        Member::new(0x80000, 0x9dcc93a4),
        Member::new(0x80000, 0xc7c48710),
        Member::new(2, 0x57586539),
        Member::new(2, 0x9ca2b277),
        Member::new(2, 0xf95fd9d0),
        Member::new(2, 0x2619ef23),
        Member::new(2, 0xa402777a),
        Member::new(2, 0x08b73876),
        Member::new(2, 0x5eed9ff0),
        Member::new(2, 0x75c0cc33),
    ];
    let set = Set {
        tiles: TILES,
        ..generated(&SETS[3])
    };
    let mut data = vec![b"tiles".to_vec()];
    data.extend((0..4).map(|i| [0x80 >> i, i + 1].repeat(0x40000)));
    data.extend((0..8).map(|i| vec![0x80 >> i, 0xff]));
    let bytes = fixture(&set, &data.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let mut archive = Archive::open(&bytes).unwrap();
    assert!(video::decode(&mut archive, &TILES[4..11], set.wiring.display).is_err());
    let bus = ProgramBus::load_from(&bytes, &[set]).unwrap();
    assert_eq!(&bus.pixels[..8], &[1, 4, 0, 0, 0, 0, 8, 2]);
    assert_eq!(
        &bus.pixels[0x400000..0x400010],
        &[1, 2, 4, 8, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 4, 8]
    );
    assert_eq!(&bus.pixels[0x400010..], &[15; 16]);
    assert_eq!(&bus.stars[..4096], &[0x80; 4096]);
    assert_eq!(&bus.stars[4096..], &[0x20; 4096]);
}
