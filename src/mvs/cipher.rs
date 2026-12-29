//! Cartridge scrambling, undone once while loading.
//!
//! Behavioral sources: FBNeo 88e7f4a5, src/burn/drv/neogeo/{neo_decrypt.cpp,
//! neogeo.cpp, d_neogeo.cpp} (Team FB Neo © 2004–2025; Final Burn © 2001
//! Dave), based on MAME work by Bryan McPhail, Fuzz, Ernesto Corvi, Andrew
//! Prime, Zsolt Vasvari and IQ_132. See LICENSE-FBNeo (including MAME notices)
//! and docs/reference.md for terms.

mod tables;

use super::BANK;
use crate::catalog::{Board, Wiring};
use tables::Cmc;

const TEXT_SIZE: usize = 0x80000;
const SOUND_SIZE: usize = 0x80000;

/// Rearrange the low bits of `value`. `order` lists source bits from the
/// highest result bit down; any bits above them stay where they are.
pub(super) fn permute(value: usize, order: &[u8]) -> usize {
    let kept = value >> order.len();
    order
        .iter()
        .fold(kept, |out, &bit| out << 1 | (value >> bit) & 1)
}

/// Undo the program scrambling of a game, given its complete program space.
pub(super) fn program(board: Board, rom: &mut [u8]) {
    match board {
        Board::Kof98 => kof98(rom),
        Board::Kof99 => sma(rom, &KOF99),
        Board::Garou => sma(rom, &GAROU),
        Board::Garouh => sma(rom, &GAROUH),
        Board::MetalSlug3a => sma(rom, &METAL_SLUG_3A),
        Board::MetalSlug3 => sma(rom, &METAL_SLUG_3),
        Board::Kof2000 => sma(rom, &KOF2000),
        Board::Kof2002 | Board::Matrimelee => {
            reorder(&mut rom[BANK..], &[2, 5, 6, 3, 0, 7, 4, 1]);
        }
        Board::Samsho5 => {
            reorder(rom, &[0, 1, 14, 13, 10, 3, 4, 9, 6, 15, 12, 5, 2, 11, 8, 7]);
        }
        Board::Samsh5sp => {
            reorder(rom, &[0, 1, 10, 9, 12, 11, 14, 5, 2, 13, 8, 15, 4, 7, 6, 3]);
        }
        Board::MetalSlug5 => pvc(rom, &METAL_SLUG_5),
        Board::Svc => pvc(rom, &SVC),
        Board::Kof2003 => pvc(rom, &KOF2003),
        Board::Kof2003h => pvc(rom, &KOF2003H),
        _ => {}
    }
}

/// Copy 512 KiB blocks into place from the listed positions.
fn reorder(rom: &mut [u8], blocks: &[usize]) {
    const BLOCK: usize = 0x80000;
    let source = rom[..blocks.len() * BLOCK].to_vec();
    for (target, &block) in rom.as_chunks_mut::<BLOCK>().0.iter_mut().zip(blocks) {
        target.copy_from_slice(&source[block * BLOCK..][..BLOCK]);
    }
}

fn kof98(rom: &mut [u8]) {
    let source = rom[..2 * BANK].to_vec();
    // The header and the first vectors are stored in the clear.
    for (i, byte) in rom[..BANK].iter_mut().enumerate().skip(0x800) {
        let mut from = i;
        for (mask, value, flip) in [
            (0x0000fc, 0x000000, 0x000100),
            (0x0c0008, 0x080008, 0x000100),
            (0x0c00fe, 0x080000, 0x000100),
            (0x0c0002, 0x080002, 0x000100),
            (0x000002, 0x000002, 0x100002),
            (0x000008, 0x000008, 0x100002),
        ] {
            if i & mask == value {
                from ^= flip;
            }
        }
        if i & 0x0c0000 != 0x080000 {
            from ^= 0x100;
        }
        *byte = source[from];
    }
    // The second half of P1 is only a source for the first. P2 follows on.
    rom.copy_within(2 * BANK..6 * BANK, BANK);
}

struct Sma {
    data: [u8; 16],
    /// Where the first 768 KiB is taken from, and in which order.
    head: usize,
    head_order: [u8; 18],
    /// Extent and order of the scrambling within the banked chips.
    size: usize,
    order: &'static [u8],
}

const KOF99: Sma = Sma {
    data: [13, 7, 3, 0, 9, 4, 5, 6, 1, 12, 8, 14, 10, 11, 2, 15],
    head: 0x700000,
    head_order: [11, 6, 14, 17, 16, 5, 8, 10, 12, 0, 4, 3, 2, 7, 9, 15, 13, 1],
    size: 0x600000,
    order: &[6, 2, 4, 9, 8, 3, 1, 7, 0, 5],
};

const GAROU: Sma = Sma {
    data: [13, 12, 14, 10, 8, 2, 3, 1, 5, 9, 11, 4, 15, 0, 6, 7],
    head: 0x710000,
    head_order: [4, 5, 16, 14, 7, 9, 6, 13, 17, 15, 3, 1, 2, 12, 11, 8, 10, 0],
    size: 0x800000,
    order: &[9, 4, 8, 3, 13, 6, 2, 7, 0, 12, 1, 11, 10, 5],
};

const GAROUH: Sma = Sma {
    data: [14, 5, 1, 11, 7, 4, 10, 15, 3, 12, 8, 13, 0, 2, 9, 6],
    head: 0x7f8000,
    head_order: [5, 16, 11, 2, 6, 7, 17, 3, 12, 8, 14, 4, 0, 9, 1, 10, 15, 13],
    size: 0x800000,
    order: &[12, 8, 1, 7, 11, 3, 13, 10, 6, 9, 5, 4, 0, 2],
};

const METAL_SLUG_3A: Sma = Sma {
    data: [2, 11, 12, 14, 9, 3, 1, 4, 13, 7, 6, 8, 10, 15, 0, 5],
    head: 0x5d0000,
    head_order: [1, 16, 14, 7, 17, 5, 8, 4, 15, 6, 3, 2, 0, 13, 10, 12, 9, 11],
    size: 0x800000,
    order: &[12, 0, 11, 3, 4, 13, 6, 8, 14, 7, 5, 2, 10, 9, 1],
};

const METAL_SLUG_3: Sma = Sma {
    data: [4, 11, 14, 3, 1, 13, 0, 7, 2, 8, 12, 15, 10, 9, 5, 6],
    head: 0x5d0000,
    head_order: [15, 2, 1, 13, 3, 0, 9, 6, 16, 4, 11, 5, 7, 12, 17, 14, 10, 8],
    size: 0x800000,
    order: &[2, 11, 0, 14, 6, 4, 13, 8, 9, 3, 10, 7, 5, 12, 1],
};

const KOF2000: Sma = Sma {
    data: [12, 8, 11, 3, 15, 14, 7, 0, 10, 13, 6, 5, 9, 2, 1, 4],
    head: 0x73a000,
    head_order: [8, 4, 15, 13, 3, 14, 16, 2, 6, 17, 7, 12, 10, 0, 5, 11, 1, 9],
    size: 0x63a000,
    order: &[4, 1, 3, 8, 6, 2, 7, 0, 9, 5],
};

fn sma(rom: &mut [u8], key: &Sma) {
    for word in rom[BANK..].as_chunks_mut::<2>().0 {
        let value = permute(usize::from(u16::from_le_bytes(*word)), &key.data);
        *word = (value as u16).to_le_bytes();
    }
    // The head comes from the banked chips before their words are reordered.
    let source = rom[key.head..key.head + BANK].to_vec();
    for (i, word) in rom[..0xc0000].as_chunks_mut::<2>().0.iter_mut().enumerate() {
        *word = source.as_chunks::<2>().0[permute(i, &key.head_order)];
    }
    for block in rom[BANK..BANK + key.size].chunks_exact_mut(2 << key.order.len()) {
        let source = block.to_vec();
        for (i, word) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *word = source.as_chunks::<2>().0[permute(i, key.order)];
        }
    }
}

struct Pvc {
    /// The first bank's key is stored inverted.
    inverted: bool,
    /// Ends of the areas with scrambled bytes and scrambled middle words.
    bytes_end: usize,
    words_end: usize,
    words: [u8; 16],
    /// Order of the first bank's 64 KiB blocks.
    blocks: [u8; 4],
    /// Order of the 4 KiB pages in every other bank, and of their quarters.
    pages: [u8; 8],
    flip: usize,
    /// A second program chip follows the pair, and the pair moves up a bank.
    extra: bool,
}

const METAL_SLUG_5: Pvc = Pvc {
    inverted: false,
    bytes_end: 0x700000,
    words_end: 0x700000,
    words: [15, 14, 13, 12, 10, 11, 8, 9, 6, 7, 4, 5, 3, 2, 1, 0],
    blocks: [1, 0, 3, 2],
    pages: [5, 4, 7, 6, 1, 0, 3, 2],
    flip: 0x700,
    extra: false,
};

const SVC: Pvc = Pvc {
    inverted: true,
    bytes_end: 0x800000,
    words_end: 0x600000,
    blocks: [2, 3, 0, 1],
    pages: [4, 5, 6, 7, 1, 0, 3, 2],
    flip: 0xa00,
    ..METAL_SLUG_5
};

const KOF2003: Pvc = Pvc {
    inverted: true,
    bytes_end: 0x800000,
    words_end: 0x800000,
    words: [15, 14, 13, 12, 5, 4, 7, 6, 9, 8, 11, 10, 3, 2, 1, 0],
    blocks: [0, 1, 2, 3],
    pages: [4, 5, 6, 7, 1, 0, 3, 2],
    flip: 0x800,
    extra: true,
};

const KOF2003H: Pvc = Pvc {
    words: METAL_SLUG_5.words,
    blocks: [1, 0, 3, 2],
    pages: [6, 7, 4, 5, 0, 1, 2, 3],
    flip: 0x400,
    ..KOF2003
};

fn pvc(rom: &mut [u8], key: &Pvc) {
    let unmask = |bytes: &mut [u8], mask: &[u8], invert: bool| {
        for (byte, mask) in bytes.iter_mut().zip(mask.iter().cycle()) {
            *byte ^= if invert { !mask } else { *mask };
        }
    };
    let mask = rom[BANK - 32..BANK].to_vec();
    unmask(&mut rom[..BANK], &mask, key.inverted);
    if key.extra {
        // Every odd word of the pair masks two words of the extra chip.
        let (pair, extra) = rom.split_at_mut(8 * BANK);
        for (i, byte) in extra.iter_mut().enumerate() {
            *byte ^= pair[BANK | i | 2];
        }
    }
    let mask = rom[8 * BANK - 32..8 * BANK].to_vec();
    unmask(&mut rom[BANK..key.bytes_end], &mask, true);
    for long in rom[BANK..key.words_end].as_chunks_mut::<4>().0 {
        let middle = usize::from(u16::from_le_bytes([long[1], long[2]]));
        [long[1], long[2]] = (permute(middle, &key.words) as u16).to_le_bytes();
    }

    let source = rom[..BANK].to_vec();
    for (i, block) in rom[..BANK]
        .as_chunks_mut::<0x10000>()
        .0
        .iter_mut()
        .enumerate()
    {
        block.copy_from_slice(&source[permute(i, &key.blocks) << 16..][..0x10000]);
    }
    // The pin works in the bank that the pair doesn't fill, and leaves the
    // last result there, where it is visible at power-on.
    let (banks, spare) = if key.extra {
        rom.copy_within(BANK..7 * BANK, 2 * BANK);
        (2..9, 1)
    } else {
        (1..7, 7)
    };
    for bank in banks {
        let source = rom[bank * BANK..(bank + 1) * BANK].to_vec();
        for (i, block) in rom[bank * BANK..(bank + 1) * BANK]
            .as_chunks_mut::<0x100>()
            .0
            .iter_mut()
            .enumerate()
        {
            let page = permute(i >> 4, &key.pages) << 12;
            let from = page | (i << 8 & 0xf00) ^ key.flip;
            block.copy_from_slice(&source[from..from + 0x100]);
        }
        rom.copy_within(bank * BANK..(bank + 1) * BANK, spare * BANK);
    }
}

/// Undo the NEO-PCM2's scrambling of the sample chips.
pub(super) fn samples(board: Board, rom: &mut [u8]) {
    let (offset, start, mask) = match board {
        Board::MetalSlug4 => return exchange_samples(rom, 1),
        Board::Rotd => return exchange_samples(rom, 2),
        Board::Pnyaa => return exchange_samples(rom, 0),
        Board::Kof2002 => (0xa5000, 0, [0xf9, 0xe0, 0x5d, 0xf3, 0xea, 0x92, 0xbe, 0xef]),
        Board::Matrimelee => (
            0x01000,
            0xffce20,
            [0xc4, 0x83, 0xa8, 0x5f, 0x21, 0x27, 0x64, 0xaf],
        ),
        Board::Samsho5 => (
            0x0a000,
            0xfeb2c0,
            [0xcb, 0x29, 0x7d, 0x43, 0xd2, 0x3a, 0xc2, 0xb4],
        ),
        Board::Samsh5sp => (
            0x02000,
            0xffb440,
            [0x4b, 0xa4, 0x63, 0x46, 0xf0, 0x91, 0xea, 0x62],
        ),
        Board::MetalSlug5 => (
            0x4e001,
            0xfe2cf6,
            [0xc3, 0xfd, 0x81, 0xac, 0x6d, 0xe7, 0xbf, 0x9e],
        ),
        Board::Svc => (
            0xc2000,
            0xffac28,
            [0xc3, 0xfd, 0x81, 0xac, 0x6d, 0xe7, 0xbf, 0x9e],
        ),
        Board::Kof2003 | Board::Kof2003h => (
            0xa7001,
            0xff14ea,
            [0x4b, 0xa4, 0x63, 0x46, 0xf0, 0x91, 0xea, 0x62],
        ),
        _ => return,
    };
    let source = rom.to_vec();
    for i in 0..rom.len() {
        // Address lines 0 and 16 are crossed.
        let crossed = i & !0x10001 | i >> 16 & 1 | (i & 1) << 16;
        let target = crossed ^ offset;
        rom[target] = source[(i + start) & (source.len() - 1)] ^ mask[target & 7];
    }
}

/// Exchange neighbouring runs of `1 << bit` words.
fn exchange_samples(rom: &mut [u8], bit: u32) {
    let run = 2 << bit;
    // The pin leaves the last pair alone.
    let end = rom.len() - 2 * run;
    for pair in rom[..end].chunks_exact_mut(2 * run) {
        let (first, second) = pair.split_at_mut(run);
        first.swap_with_slice(second);
    }
}

/// Undo the CMC50's address scrambling of the sound program.
pub(super) fn sound(mut rom: Vec<u8>) -> Vec<u8> {
    const ORDERS: [[u8; 16]; 8] = [
        [4, 5, 9, 6, 13, 11, 12, 0, 8, 3, 2, 1, 7, 10, 14, 15],
        [12, 6, 0, 10, 14, 4, 13, 5, 3, 2, 9, 15, 11, 8, 1, 7],
        [9, 12, 11, 13, 5, 2, 0, 4, 1, 15, 7, 10, 3, 14, 6, 8],
        [5, 14, 12, 1, 10, 0, 6, 13, 7, 11, 4, 3, 9, 15, 8, 2],
        [11, 0, 2, 5, 12, 7, 4, 9, 10, 8, 3, 14, 15, 6, 13, 1],
        [13, 10, 5, 8, 1, 12, 14, 6, 2, 9, 0, 7, 4, 3, 15, 11],
        [2, 4, 7, 12, 0, 3, 9, 11, 14, 1, 15, 6, 8, 13, 5, 10],
        [6, 1, 13, 15, 8, 5, 10, 14, 11, 4, 12, 2, 0, 7, 3, 9],
    ];
    rom.resize(SOUND_SIZE, 0);
    let sum = rom[..0x10000]
        .iter()
        .fold(0u16, |sum, &byte| sum.wrapping_add(byte.into()));
    let key = permute(
        sum.into(),
        &[12, 0, 2, 4, 8, 15, 7, 13, 10, 1, 3, 6, 11, 9, 14, 5],
    );
    (0..SOUND_SIZE)
        .map(|i| {
            let mut from = permute((i & 0xffff) ^ key, &ORDERS[i >> 16]);
            from ^= usize::from(tables::SOUND_LOW_BY_MIDDLE[from >> 8]);
            from ^= usize::from(tables::SOUND_MIDDLE_BY_LOW[from & 0xff]) << 8;
            from = permute(
                from,
                &[7, 15, 14, 6, 5, 13, 12, 4, 11, 3, 10, 2, 9, 1, 8, 0],
            );
            rom[i & !0xffff | from]
        })
        .collect()
}

/// Undo the wiring of the sprite chips, given as pairs in socket order. A CMC
/// takes its key from the plain sound program.
pub(super) fn sprites(wiring: Wiring, chips: Vec<Vec<u8>>, sound: &[u8]) -> Vec<Vec<u8>> {
    match wiring {
        Wiring::Direct => chips,
        Wiring::Dedicated => cmc(&tables::CMC50, &dedicated(&chips), cmc_key(sound)),
        Wiring::Planes => pair_planes(&chips),
        Wiring::Exchanged => exchange_sprites(&chips),
        Wiring::Cmc42 => cmc(&tables::CMC42, &chips, cmc_key(sound)),
        Wiring::Cmc50 => cmc(&tables::CMC50, &chips, cmc_key(sound)),
    }
}

/// Undo a JAMMA board's own scrambling of 32-bit words. The largest chips
/// supply whole words and follow each other. Smaller ones share each word.
fn dedicated(chips: &[Vec<u8>]) -> Vec<Vec<u8>> {
    const WIDE: usize = 0x2000000;
    const BLOCK: usize = 1 << 21;
    const ADDRESS: [u8; 21] = [
        4, 11, 14, 8, 12, 16, 0, 10, 19, 3, 6, 2, 7, 13, 1, 17, 9, 20, 15, 18, 5,
    ];
    const DATA: [u8; 32] = [
        9, 13, 19, 0, 23, 15, 3, 5, 4, 12, 17, 30, 18, 21, 11, 6, 27, 10, 26, 28, 20, 2, 14, 29,
        24, 8, 1, 16, 25, 31, 7, 22,
    ];
    let words: Vec<[u8; 4]> = if chips[0].len() == WIDE {
        chips
            .iter()
            .flat_map(|chip| chip.as_chunks().0)
            .copied()
            .collect()
    } else {
        let pairs = chips.as_chunks::<2>().0.iter();
        pairs
            .flat_map(|[a, b]| a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0))
            .map(|(&[a, b], &[c, d])| [a, b, c, d])
            .collect()
    };
    let mut planes = [(); 2].map(|()| Vec::with_capacity(2 * words.len()));
    for at in 0..words.len() {
        let from = at & !(BLOCK - 1) | permute(at & (BLOCK - 1), &ADDRESS) ^ 0x0c8923;
        let word = u32::from_le_bytes(words[from]) ^ 0xe9c42134;
        let [a, b, c, d] = (permute(word as usize, &DATA) as u32).to_le_bytes();
        planes[0].extend([a, c]);
        planes[1].extend([b, d]);
    }
    planes.into()
}

/// A JAMMA board's text layer, which has one more layer of scrambling.
pub(super) fn dedicated_text(planes: &[Vec<u8>]) -> Vec<u8> {
    let plain = |byte| permute(usize::from(byte ^ 0xd2), &[4, 0, 7, 2, 5, 1, 6, 3]) as u8;
    text(planes).into_iter().map(plain).collect()
}

/// Join chips that each hold one bit plane into the usual pairs.
fn pair_planes(chips: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let (pairs, rest) = chips.as_chunks::<2>();
    assert!(
        rest.is_empty() && pairs.len().is_multiple_of(2),
        "expected C chips in fours"
    );
    pairs
        .iter()
        .map(|[a, b]| a.iter().zip(b).flat_map(|(&a, &b)| [a, b]).collect())
        .collect()
}

// All pairs use the stride of the largest before the last.
fn exchange_sprites(chips: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let pairs = chips.as_chunks::<2>().0;
    let (last, rest) = pairs.split_last().expect("expected C pairs");
    let stride = rest.iter().map(|pair| pair[0].len()).max().unwrap_or(0);
    // Two chips, or two and a small pair, leave a gap at the exchanged lines.
    let size = (stride * rest.len() + last[0].len()).max(3 * BANK);
    let mut planes = vec![vec![0; size]; 2];
    for (i, pair) in pairs.iter().enumerate() {
        for (plane, chip) in planes.iter_mut().zip(pair) {
            plane[i * stride..][..chip.len()].copy_from_slice(chip);
        }
    }
    for plane in &mut planes {
        let (low, high) = plane[BANK..3 * BANK].split_at_mut(BANK);
        low.swap_with_slice(high);
    }
    planes
}

/// The game's own part of the CMC key, from the end of its first sound bank.
fn cmc_key(sound: &[u8]) -> u8 {
    let entry = |value: usize, mask: usize| {
        let table = &sound[0xf9a0..];
        let address = u16::from_le_bytes([table[value], table[value + 1]])
            ^ u16::from_be_bytes([table[mask], table[mask + 1]]);
        sound[usize::from(address.rotate_left(1))]
    };
    entry(0x10, 0x04) ^ entry(0x1a, 0x18)
}

/// Undo the scrambling of 32-bit words, two bytes from each chip of a pair.
fn cmc(tables: &Cmc, chips: &[Vec<u8>], key: u8) -> Vec<Vec<u8>> {
    let size: usize = chips.iter().map(Vec::len).sum();
    let words = size / 4;
    // Three pairs decode as two, then the third by itself.
    let whole = 1 << words.ilog2();
    let mut planes = vec![vec![0; size / 2]; 2];
    let source = chips
        .as_chunks::<2>()
        .0
        .iter()
        .flat_map(|[low, high]| low.as_chunks::<2>().0.iter().zip(high.as_chunks::<2>().0));
    let split = |value: usize| (value & 0xff, value >> 8 & 0xff);
    let table = |table: &tables::Table, index: usize| usize::from(table[index & 0xff]);
    for (at, (low, high)) in source.enumerate() {
        let (index, middle) = split(at);
        let index = index ^ table(&tables.low_by_middle, middle);
        let unmask = |pair: [u8; 2], own: &[u8; 256], other: &[u8; 256], by_low: &[u8; 256]| {
            let mixed = by_low[index];
            [
                pair[0] ^ (own[middle] & 0xfe | mixed & 1),
                pair[1] ^ (mixed & 0xfe | other[middle] & 1),
            ]
        };
        let mut outer = [low[0], high[1]];
        if middle & 1 != 0 {
            outer.swap(0, 1);
        }
        let mut inner = [high[0], low[1]];
        if (at >> 16 ^ table(&tables.high_by_middle, middle)) & 1 != 0 {
            inner.swap(0, 1);
        }
        let outer = unmask(outer, &tables.data_03, &tables.data_12, &tables.low_03);
        let inner = unmask(inner, &tables.data_12, &tables.data_03, &tables.low_12);

        let mut to = at ^ table(&tables.low_by_middle, at >> 8);
        to ^= table(&tables.high_by_middle, to >> 8) << 16;
        to ^= table(&tables.high_by_low, to) << 16;
        to = if at < whole {
            to & (whole - 1)
        } else {
            whole | to & (whole / 2 - 1)
        };
        to ^= table(&tables.middle_by_low, to) << 8;
        to ^= table(&tables.middle_by_high, to >> 16) << 8;
        to ^= usize::from(key);
        planes[0][2 * to..][..2].copy_from_slice(&[outer[0], inner[1]]);
        planes[1][2 * to..][..2].copy_from_slice(&[inner[0], outer[1]]);
    }
    planes
}

/// The text layer that a CMC serves from the end of the plain sprite data.
pub(super) fn text(planes: &[Vec<u8>]) -> Vec<u8> {
    let start = planes[0].len() - TEXT_SIZE / 2;
    (0..TEXT_SIZE)
        .map(|i| {
            // Eight rows of four bytes, against four strips of eight rows.
            let row = i & 7;
            let plane = &planes[i >> 4 & 1];
            plane[start + (i >> 5 << 4) + 2 * row + (!i >> 3 & 1)]
        })
        .collect()
}

#[cfg(test)]
mod tests;
