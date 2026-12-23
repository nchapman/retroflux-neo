use super::*;
use crate::cps::catalog::SETS;

fn set(data: &mut [u8], offset: usize, word: u16) {
    data[offset..offset + 2].copy_from_slice(&word.to_le_bytes());
}

fn graphics() -> ProgramBus {
    ProgramBus {
        set: "fixture",
        audio: Default::default(),
        wiring: SETS[0].wiring,
        pixels: vec![15; 0x400000],
        stars: Vec::new(),
        words: Vec::new(),
    }
}

#[test]
fn raw_planes_are_msb_first_with_pen_fifteen_transparent() {
    let pens = unpack([0x81, 0x41, 0x21, 0x11]);
    assert_eq!(pens, [1, 2, 4, 8, 0, 0, 0, 15]);
    let mut out = [99; 8];
    paint(
        &mut out,
        &pens,
        0,
        32,
        &std::array::from_fn::<_, 16, _>(|i| i as u32),
        0xffff,
    );
    assert_eq!(out, [99, 0, 0, 0, 8, 4, 2, 1]);
}

#[test]
fn bank_select_depends_on_tile_size_and_layer() {
    assert_eq!(Layout::S224B.map(0, 0x21ff), Some(0x21ff00));
    assert_eq!(Layout::S224B.map(0, 0x2200), None);
    assert_eq!(Layout::S224B.map(1, 0x4400), Some(0x220000));
    assert_eq!(Layout::Stf29.map(0, 0x8fff), Some(0x8fff00));
    assert_eq!(Layout::Stf29.map(0, 0x9000), None);
    assert_eq!(Layout::Stf29.map(3, 0x400), Some(0x900000));
    assert_eq!(Layout::Stf29.map(2, 0x2800), Some(0xa80000));
}

#[test]
fn palette_dma_skips_leading_disabled_pages_but_keeps_interior_gaps() {
    let mut v = Video::default();
    set(&mut v.ram, 0, 0xff00);
    set(&mut v.ram, 0x400, 0xf0f0);
    set(&mut v.ram, 0x800, 0x000f);
    v.write(Chip::B11, 0x71, 0b1010);
    v.write(Chip::B11, 0x0a, 0x90);
    assert_eq!(v.palette[PAGE], 0);
    v.write(Chip::B11, 0x0b, 0x03);
    assert_eq!(v.palette[PAGE], 0xff0000);
    assert_eq!(v.palette[2 * PAGE], 0);
    assert_eq!(v.palette[3 * PAGE], 0x55);
    v.ram.fill(0);
    v.write(Chip::B11, 0x0a, 0x93);
    v.write(Chip::B11, 0x0b, 0);
    assert_eq!(v.palette[PAGE], 0xff0000);
}

fn object() -> (Video, ProgramBus) {
    let mut v = Video::default();
    let mut p = graphics();
    p.pixels[..256].fill(1);
    v.palette[1] = 0xff0000;
    set(&mut v.registers, 0, 0x9100);
    set(&mut v.ram, 0x10000, 64);
    set(&mut v.ram, 0x10002, 16);
    set(&mut v.ram, 0x1000e, 0xff00);
    (v, p)
}

#[test]
fn alternate_b_chips_route_dma_layer_enables_and_priority_independently_of_mapping() {
    // Keep the same S224B tile addresses throughout. Each chip must source
    // all three strobes from its own ports, including the high B18 range.
    for (chip, order, enabled, mask, palette) in [
        (Chip::B02, 0x6c, 2, 0x6a, 0x62),
        (Chip::B03, 0x70, 32, 0x6e, 0x66),
        (Chip::B12, 0x6c, 2, 0x6a, 0x62),
        (Chip::B13, 0x62, 32, 0x64, 0x6c),
        (Chip::B14, 0x52, 8, 0x54, 0x5c),
        (Chip::B15, 0x42, 4, 0x44, 0x4c),
        (Chip::B17, 0x54, 8, 0x52, 0x4a),
        (Chip::B18, 0xdc, 16, 0xda, 0xd2),
    ] {
        let (mut v, mut p) = object();
        p.wiring = p.wiring.with_chip(chip);
        set(&mut v.ram, 0x20004, 0xf00f);
        v.write(chip, palette + 1, 2);
        v.write(chip, 0x0a, 0x92);
        v.write(chip, 0x0b, 0);
        set(&mut v.registers, 2, 0x9000);
        set(&mut v.ram, tile_offset(8, 2, 8), 0x4400);
        p.pixels[0x220000] = 2;
        set(&mut v.registers, order, 0x6c0 | enabled);
        v.draw(&p, 1);
        assert_eq!(v.screen[0], 0xff);
        v.draw(&p, 2);
        assert_eq!(v.screen[0], 0xff0000);
        set(&mut v.registers, mask, 1 << 2);
        v.draw(&p, 3);
        assert_eq!(v.screen[0], 0xff);
        set(&mut v.registers, order, 0x6c0);
        v.draw(&p, 4);
        assert_eq!(v.screen[0], 0xff0000);
    }
}

#[test]
fn missing_object_window_blanks_the_list_instead_of_drawing_stale_objects() {
    let (mut v, p) = object();
    v.draw(&p, 1);
    set(&mut v.registers, 0, 0x9300);
    v.draw(&p, 1);
    assert_eq!(v.screen[0], 0);
}

#[test]
fn delayed_objects_cover_only_low_priority_pens_of_the_layer_below() {
    let (mut v, mut p) = object();
    set(&mut v.registers, 0x6e, 0x6c2); // layers 3, 2, 1, objects
    set(&mut v.registers, 0x66, 1 << 2);
    set(&mut v.registers, 2, 0x9000);
    set(&mut v.ram, tile_offset(8, 2, 8), 0x4400);
    p.pixels[0x220000..0x220002].copy_from_slice(&[2, 3]);
    v.palette[PAGE + 2] = 0xff;
    v.palette[PAGE + 3] = 0xff00;
    v.draw(&p, 1);
    assert_eq!(&v.screen[..3], &[0xff, 0xff00, 0]);
    set(&mut v.ram, 0x10006, 0xff00);
    v.draw(&p, 1);
    assert_eq!(&v.screen[..3], &[0xff, 0xff0000, 0xff0000]);
    v.draw(&p, 1);
    assert_eq!(&v.screen[..3], &[0xff, 0xff00, 0]);
}

#[test]
fn middle_scroll_applies_wrapped_row_offsets_before_fetching_a_flipped_tile() {
    let mut v = Video::default();
    let mut p = graphics();
    set(&mut v.registers, 0x6e, 0x2004);
    set(&mut v.registers, 4, 0x9000);
    set(&mut v.registers, 8, 0x9100);
    set(&mut v.registers, 0x20, 1008);
    set(&mut v.registers, 0x22, 1);
    set(&mut v.ram, 0x10000, 16);
    let tile = tile_offset(5, 1, 16);
    set(&mut v.ram, tile, 0x3000);
    set(&mut v.ram, tile + 2, 0x60);
    p.pixels[0x300000..0x300100].fill(1);
    p.pixels[0x3000ff] = 2;
    v.palette[2 * PAGE + 1] = 0xff;
    v.palette[2 * PAGE + 2] = 0xff00;
    v.draw(&p, 1);
    assert_eq!(&v.screen[..2], &[0xff00, 0xff]);
    assert_eq!(v.screen[WIDTH], 0);
    assert_eq!(v.screen[WIDTH + 16], 0xff);
}

#[test]
fn bank_priority_and_mirroring_depend_on_the_graphics_socket() {
    assert_eq!(Layout::Dm620.map(0, 0x1000), Some(0x500000));
    assert_eq!(Layout::Dm620.map(0, 0x2000), Some(0x200000));
    assert_eq!(Layout::Dm620.map(3, 0x1000), Some(0x400000));
    assert_eq!(Layout::Dm620.map(3, 0x1400), Some(0x400000));
    assert_eq!(Layout::Dm620.map(2, 0x4001), Some(0x100));
    assert_eq!(Layout::St24M1.map(1, 0x7000), Some(0x780000));
    assert_eq!(Layout::St24M1.map(3, 0), Some(0x400000));
    assert_eq!(Layout::St24M1.map(0, 0x2500), Some(0x250000));
    assert_eq!(Layout::St24M1.map(2, 0x1fff), None);
    assert_eq!(Layout::Yi24B.map(1, 0x4800), None);
    assert_eq!(Layout::Yi24B.map(2, 0x2400), Some(0x240000));
    assert_eq!(Layout::Yi24B.map(3, 0x400), Some(0x100000));
}

#[test]
fn star_planes_scroll_wrap_and_cycle_through_reversed_palette_groups() {
    let mut p = graphics();
    p.wiring = SETS[3].wiring;
    p.stars = vec![15; 8192];
    p.stars[0] = 0;
    p.stars[4096 + 2 * 256 + 16] = 0x81;
    let mut v = Video::default();
    set(&mut v.registers, 0x18, 448);
    set(&mut v.registers, 0x1a, 240);
    v.palette[4 * PAGE + 1] = 10;
    v.palette[5 * PAGE + 79] = 20;
    v.draw(&p, 224);
    assert_eq!(&v.screen[..2], &[0, 0]);
    set(&mut v.registers, 0x66, 0x10);
    v.draw(&p, 224);
    assert_eq!(&v.screen[..2], &[10, 20]);
    v.draw(&p, 240);
    assert_eq!(&v.screen[..2], &[0, 0]);
}

#[test]
fn b05_uses_spaced_enable_bits_and_a_separate_palette_strobe_mask() {
    let mut v = Video::default();
    let mut p = graphics();
    p.wiring = SETS[4].wiring;
    let chip = p.wiring.chip;
    set(&mut v.ram, 0x10002, 0xf0f0);
    v.write(chip, 0x73, 4);
    v.write(chip, 0x0a, 0x91);
    v.write(chip, 0x0b, 0);
    set(&mut v.registers, 4, 0x9000);
    set(&mut v.ram, tile_offset(4, 1, 16), 0x2400);
    p.pixels[0x240000] = 1;
    set(&mut v.registers, 0x68, 0x2004);
    v.draw(&p, 1);
    assert_eq!(v.screen[0], 0);
    set(&mut v.registers, 0x68, 0x2008);
    v.draw(&p, 1);
    assert_eq!(v.screen[0], 0xff00);
}
