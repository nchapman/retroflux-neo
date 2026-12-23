use super::*;
use crate::cps3::Devices;

const SPRITES: u32 = 0x0400_0000;
const REGISTERS: u32 = 0x040c_0000;
const STROBE: u32 = REGISTERS + 0x82;
const SCORE: u32 = 0x0504_0000;

fn long(d: &mut Devices<'_>, base: u32, index: u32, value: u32) {
    let address = base + index * 4;
    for (port, word) in [(address, (value >> 16) as u16), (address + 2, value as u16)] {
        assert_eq!(d.write_word(port, word), Ok(None));
    }
}

fn latch(d: &mut Devices<'_>) {
    assert_eq!(d.write_word(STROBE, 9), Ok(None));
    assert_eq!(d.write_word(STROBE, 8), Ok(None));
}

fn scene(d: &mut Devices<'_>) {
    for i in 0..131072 {
        d.write_word(0x0408_0000 + i * 2, ((i * 67) ^ (i >> 7)) as u16)
            .unwrap();
    }
    let pen = |i: u32| ((i * 5 + (i >> 4) * 17 + (i >> 8) * 3) & 63) as u8;
    for i in (0..128 * 256).step_by(2) {
        d.write_word(0x0410_0000 + i, u16::from_be_bytes([pen(i), pen(i + 1)]))
            .unwrap();
    }
    for (index, value) in [
        (27, 64),
        (1, 0x30005),
        (8, 0x13000b),
        (9, 0xc000),
        (10, 0x18100000),
    ] {
        long(d, REGISTERS, index, value);
    }
    for i in 0..4096 {
        long(
            d,
            SPRITES,
            0x4000 + i,
            ((i % 64) << 17) | ((i * 47) & 0x1bff),
        );
    }
    for i in 0..1024 {
        long(d, SPRITES, 0x6000 + i, ((i * 3) % 79) << 16);
    }

    // Two strips of a line-scrolled map, then an object with two
    // different shadow types. Second group overrides depth, flips and page.
    for (offset, record) in [
        (0, [0x10050200, 0, 0]),
        (4, [0x10010210, 0, 0x7a4f0000]),
        (8, [0x80000000, 0, 0]),
        (0x800, [0, 1000, 0x7f000004]),
        (0x804, [0, 872, 0x7f000004]),
        (0x808, [0x00800801, 0x78035c, 0x3752000b]),
        (0x80c, [0x00901600, 0x82035a, 0x3031000a]),
        (0x810, [0x00a00401, 0x77035f, 0x200f0005]),
        (0x840, [0x00c00002, 0x0403e5, 0x1f27000f]),
    ] {
        for (i, value) in record.into_iter().enumerate() {
            long(d, SPRITES, offset + i as u32, value);
        }
    }
}

fn check(d: &Devices<'_>, display: &mut Display, expected: u32) {
    let pixels = d.draw(display).unwrap();
    assert_eq!(pixels.len(), 384 * 224);
    let hash = pixels.iter().fold(0u32, |h, &pixel| {
        (h ^ (h >> 15))
            .wrapping_mul(16777619)
            .wrapping_add(u32::from(pixel))
    });
    assert_eq!(hash, expected);
}

#[test]
fn buffered_objects_live_maps_and_score_match_pinned_draw() {
    let mut d = Devices::new(&[]);
    let mut display = Display::default();
    scene(&mut d);
    // Isolated DrvCps3Draw, default DIP, all layers, RGB565.
    d.write_word(STROBE, 8).unwrap();
    check(&d, &mut display, 0);
    latch(&mut d);
    check(&d, &mut display, 0x4190c4cd);
    long(&mut d, REGISTERS, 1, 0x230013);
    long(&mut d, SPRITES, 0x809, 0xf00381);
    check(&d, &mut display, 0x4190c4cd);
    long(&mut d, REGISTERS, 8, 0x42004f);
    long(&mut d, REGISTERS, 27, 83);
    check(&d, &mut display, 0x5808fcf4);
    latch(&mut d);
    check(&d, &mut display, 0xa50a97bf);

    for i in 0..16 {
        long(&mut d, SCORE, 0x2010 + i, 0x310052 + i * 0xa000b);
    }
    for i in 0..4 {
        long(&mut d, SCORE, 0x900 + i * 5, 0x1003e + i * 64);
    }
    for i in [0x101f, 0x1020] {
        long(&mut d, SCORE, i, 4 << 16);
    }
    d.write_word(0x0505_0024, 0x33).unwrap();
    check(&d, &mut display, 0x835a2dda);
    d.write_word(0x0505_0020, 0x100).unwrap();
    long(&mut d, REGISTERS, 27, 160);
    check(&d, &mut display, 0x5d2f699c);
    long(&mut d, REGISTERS, 27, 0);
    check(&d, &mut display, 0xf2d90f37);
}

#[test]
fn mapped_longwords_use_high_half_first_and_clear_on_reset() {
    let mut d = Devices::new(&[]);
    for a in [SPRITES + 0x7fffc, SCORE + 0xfffc] {
        long(&mut d, a, 0, 0x1234abcd);
        assert_eq!(d.read_word(a), 0x1234);
        assert_eq!(d.read_word(a + 2), 0xabcd);
    }
    d.reset();
    for a in [SPRITES + 0x7fffc, SCORE + 0xfffc] {
        assert_eq!([d.read_word(a), d.read_word(a + 2)], [0, 0]);
    }
}

#[test]
fn invalid_lists_and_unsupported_layouts_fail_without_indexing_past_ram() {
    let mut d = Devices::new(&[]);
    let mut display = Display::default();
    long(&mut d, SPRITES, 0, 0x00117ff0);
    d.write_word(STROBE, 9).unwrap();
    assert_eq!(d.write_word(STROBE, 8), Err("sprite DMA outside RAM"));
    assert_eq!(d.draw(&mut display), Err("sprite list outside RAM"));
    d.reset();
    long(&mut d, REGISTERS, 25, 0x02650000);
    assert!(d.draw(&mut display).is_err());
    d.reset();
    let mut frame = d.video.frame(d.characters.bytes(), d.colors());
    frame.list = &[];
    assert!(display.draw(&frame).is_err());
}

#[test]
fn reject_character_and_map_overruns() {
    let mut d = Devices::new(&[]);
    let mut display = Display::default();
    scene(&mut d);
    long(&mut d, SPRITES, 0x808, 0xfffe0000);
    latch(&mut d);
    assert_eq!(
        d.draw(&mut display),
        Err("sprite tile outside character RAM")
    );
    long(&mut d, REGISTERS, 10, 0x007f0000);
    long(&mut d, REGISTERS, 8, 0x100);
    assert_eq!(d.draw(&mut display), Err("tile map outside sprite RAM"));
}
