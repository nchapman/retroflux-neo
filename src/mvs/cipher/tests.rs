use super::*;
use crate::media::tests::crc32;

/// Repeatable bytes without any obvious structure.
fn noise(size: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9u32;
    (0..size.div_ceil(4))
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()
        })
        .collect()
}

#[test]
fn permuting_moves_listed_bits_and_keeps_the_rest() {
    assert_eq!(permute(0b1011_0001, &[0, 1, 2, 3]), 0b1011_1000);
    assert_eq!(permute(0xab12, &[]), 0xab12);
}

/// Decode noise on each board and take the CRC of the result. The expected
/// values were recorded once every one of these boards ran its own game in
/// step with FBNeo.
fn fingerprints(jobs: &[(Board, usize)], decode: fn(Board, &mut [u8])) -> Vec<u32> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = jobs
            .iter()
            .map(|&(board, banks)| {
                scope.spawn(move || {
                    let mut rom = noise(banks * BANK);
                    decode(board, &mut rom);
                    crc32(&rom)
                })
            })
            .collect();
        jobs.into_iter().map(|job| job.join().unwrap()).collect()
    })
}

#[test]
fn scrambled_programs_are_decoded() {
    let found = fingerprints(
        &[
            (Board::Kof98, 6),
            (Board::Kof99, 9),
            (Board::Garou, 9),
            (Board::MetalSlug3, 9),
            (Board::Kof2000, 9),
            (Board::MetalSlug5, 8),
            (Board::Svc, 8),
            (Board::Kof2003, 9),
            (Board::Garouh, 9),
            (Board::MetalSlug3a, 9),
            (Board::Kof2003h, 9),
        ],
        program,
    );
    assert_eq!(
        found,
        [
            0xa7538ec1, 0x6113991f, 0xb8d5845a, 0x98182ffe, 0x002e41fb, 0x3cc25c1b, 0xf6f4ea59,
            0x6e07a0c1, 0x409d191a, 0x6c59b39f, 0xdbda5b17
        ],
        "{found:08x?}"
    );
}

#[test]
fn pcm2_programs_are_reordered_in_blocks() {
    let blocks = |board, size: usize| {
        let mut rom: Vec<u8> = (0..size).map(|i| (i >> 19) as u8).collect();
        program(board, &mut rom);
        rom.iter().step_by(0x80000).copied().collect::<Vec<_>>()
    };
    let fixed = [0, 1, 4, 7, 8, 5, 2, 9, 6, 3];
    assert_eq!(blocks(Board::Kof2002, 5 * BANK), fixed);
    assert_eq!(blocks(Board::Matrimelee, 5 * BANK), fixed);
    assert_eq!(blocks(Board::Samsho5, 8 * BANK)[..5], [0, 1, 14, 13, 10]);
    assert_eq!(blocks(Board::Samsh5sp, 8 * BANK)[..5], [0, 1, 10, 9, 12]);
    assert_eq!(blocks(Board::MetalSlug4, 5 * BANK), Vec::from_iter(0..10));
}

#[test]
fn pcm2_sample_runs_change_places_except_the_last_pair() {
    let decode = |board, words: u16| {
        let mut rom: Vec<u8> = (0..words).flat_map(u16::to_le_bytes).collect();
        samples(board, &mut rom);
        rom.as_chunks::<2>()
            .0
            .iter()
            .map(|&w| u16::from_le_bytes(w))
            .collect::<Vec<_>>()
    };
    assert_eq!(decode(Board::Pnyaa, 6), [1, 0, 3, 2, 4, 5]);
    assert_eq!(decode(Board::MetalSlug4, 8), [2, 3, 0, 1, 4, 5, 6, 7]);
    assert_eq!(decode(Board::Rotd, 16)[..8], [4, 5, 6, 7, 0, 1, 2, 3]);
    assert_eq!(decode(Board::Kof99, 4), [0, 1, 2, 3]);
}

#[test]
fn pcm2_samples_are_unmasked_and_moved() {
    let boards = [
        Board::Kof2002,
        Board::Matrimelee,
        Board::Samsho5,
        Board::Samsh5sp,
        Board::MetalSlug5,
        Board::Svc,
        Board::Kof2003,
        Board::Kof2003h,
    ];
    let found = fingerprints(&boards.map(|board| (board, 16)), samples);
    assert_eq!(
        found,
        [
            0xcabf50ba, 0x7eb6c116, 0xe6b448cf, 0xd3b5875f, 0x63746ff7, 0x15d064e9, 0xa752a7b0,
            0xa752a7b0
        ],
        "{found:08x?}"
    );
}

#[test]
fn sound_decoding_moves_every_byte_within_its_bank() {
    let source: Vec<u8> = noise(0x20000);
    let plain = sound(source.clone());
    assert_eq!(plain.len(), SOUND_SIZE);
    assert_eq!(crc32(&plain), 0x6314_fa9e);
    for bank in 0..2 {
        let sorted = |rom: &[u8]| {
            let mut bytes = rom[bank << 16..][..0x10000].to_vec();
            bytes.sort_unstable();
            bytes
        };
        assert!(sorted(&plain) == sorted(&source));
    }
    // The rest of the space holds no chip.
    assert!(plain[0x20000..].iter().all(|&v| v == 0));
}

#[test]
fn cmc_sprites_are_decoded_for_one_two_and_three_pairs() {
    let sound = noise(SOUND_SIZE);
    let found = [
        (Wiring::Cmc42, 1),
        (Wiring::Cmc42, 2),
        (Wiring::Cmc50, 1),
        (Wiring::Cmc50, 3),
    ]
    .map(|(wiring, pairs)| {
        let raw = noise(2 * pairs * 0x80000);
        let chips = raw
            .chunks_exact(raw.len() / (2 * pairs))
            .map(<[u8]>::to_vec)
            .collect();
        crc32(&sprites(wiring, chips, &sound).concat())
    });
    assert_eq!(
        found,
        [0x713c3765, 0x9500c94a, 0x3922c0a2, 0xc3a86217],
        "{found:08x?}"
    );
}

#[test]
fn the_cmc_key_is_four_bytes_found_through_the_end_of_the_first_sound_bank() {
    let mut sound = vec![0; 0x10000];
    let table = &mut sound[0xf9a0..];
    table[0x10..0x12].copy_from_slice(&0x8001u16.to_le_bytes());
    table[0x04..0x06].copy_from_slice(&0x0101u16.to_be_bytes());
    table[0x1a..0x1c].copy_from_slice(&0x0200u16.to_le_bytes());
    // 0x8100 and 0x0200 rotate to 0x0201 and 0x0400.
    sound[0x201] = 0x5a;
    sound[0x400] = 0x0f;
    assert_eq!(cmc_key(&sound), 0x55);
}

#[test]
fn text_tiles_come_from_the_end_of_the_sprites_a_column_at_a_time() {
    let mut planes = vec![vec![0xff; BANK]; 2];
    for (plane, tag) in planes.iter_mut().zip([0, 0x80]) {
        for (i, byte) in plane[BANK - TEXT_SIZE / 2..].iter_mut().enumerate() {
            *byte = i as u8 & 0x7f | tag;
        }
    }
    let text = text(&planes);
    assert_eq!(text.len(), TEXT_SIZE);
    let columns = [0, 8, 16, 24, 32].map(|i| [text[i], text[i + 1], text[i + 7]]);
    assert_eq!(
        columns,
        [
            [1, 3, 15],
            [0, 2, 14],
            [0x81, 0x83, 0x8f],
            [0x80, 0x82, 0x8e],
            [17, 19, 31]
        ]
    );
}

#[test]
fn exchanged_sprite_lines_leave_a_gap_after_two_small_chips() {
    let chip =
        |tag: u8, size: usize| -> Vec<u8> { (0..size).map(|i| tag | (i >> 20) as u8).collect() };
    let banks = |chips: Vec<Vec<u8>>| {
        sprites(Wiring::Exchanged, chips, &[])
            .into_iter()
            .map(|plane| plane.iter().step_by(BANK).copied().collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    let one = banks(vec![chip(0x10, 2 * BANK), chip(0x20, 2 * BANK)]);
    assert_eq!(one, [[0x10, 0, 0x11], [0x20, 0, 0x21]]);
    let two = banks(
        [0x10, 0x20, 0x30, 0x40]
            .map(|tag| chip(tag, 2 * BANK))
            .to_vec(),
    );
    assert_eq!(two, [[0x10, 0x30, 0x11, 0x31], [0x20, 0x40, 0x21, 0x41]]);
}

#[test]
fn single_plane_chips_alternate_bytes_within_each_pair() {
    let chips = [0x10, 0x20, 0x30, 0x40]
        .map(|tag| vec![tag, tag + 1])
        .to_vec();
    assert_eq!(
        sprites(Wiring::Planes, chips, &[]),
        [[0x10, 0x20, 0x11, 0x21], [0x30, 0x40, 0x31, 0x41]]
    );
}

#[test]
fn a_dedicated_board_reads_the_same_words_from_two_wide_or_four_shared_chips() {
    const WIDE: usize = 0x2000000;
    let words = noise(2 * WIDE);
    let wide = words.chunks(WIDE).map(<[u8]>::to_vec).collect::<Vec<_>>();
    let half = |chip: &[u8], at: usize| -> Vec<u8> {
        let longs = chip.as_chunks::<4>().0.iter();
        longs.flat_map(|long| [long[at], long[at + 1]]).collect()
    };
    let shared: Vec<_> = wide
        .iter()
        .flat_map(|chip| [half(chip, 0), half(chip, 2)])
        .collect();
    let plain = dedicated(&wide);
    assert!(plain == dedicated(&shared));
    assert_eq!(plain[0].len(), WIDE);
    let found = [crc32(&plain[0]), crc32(&plain[1])];
    assert_eq!(found, [0x602f36a2, 0x35b2660d], "{found:08x?}");
    let text = crc32(&dedicated_text(&plain));
    assert_eq!(text, 0x4773e426, "{text:08x}");
}
