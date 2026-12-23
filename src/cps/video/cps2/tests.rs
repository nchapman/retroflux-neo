use super::*;

fn set(bytes: &mut [u8], offset: usize, word: u16) {
    bytes[offset..offset + 2].copy_from_slice(&word.to_le_bytes());
}

fn tile_map(start: u8, layer: usize, base: u16) -> Raster {
    let mut registers = [0; 256];
    set(&mut registers, layer * 2, base);
    set(&mut registers, 0x66, ((layer as u16) << 12) | (1 << layer));
    Raster { start, registers }
}

#[test]
fn page_dma_aligns_source_and_retains_skipped_colors() {
    let mut ram = [0; 0x30000];
    let mut reg = [0; 256];
    let mut palette = Palette::default();
    set(&mut reg, 10, 0x9007);
    set(&mut ram, 0x400, 0xff00);
    set(&mut ram, 0xc00, 0xf00f);
    reg[0x70] = 0b1010;
    palette.transfer(&ram, &reg);
    assert_eq!(palette.colors()[PAGE], 0xff0000);
    assert_eq!(palette.colors()[3 * PAGE], 255);
    set(&mut reg, 10, 0x9300);
    reg[0x70] = 1;
    palette.transfer(&ram, &reg);
    assert_eq!(palette.colors()[0], 0xff0000);
    assert_eq!(palette.colors()[3 * PAGE], 255);
}

#[test]
fn split_lines_select_independent_maps_and_flips() {
    let mut ram = [0; 0x30000];
    let mut pens = vec![1; 512];
    pens[128..].fill(2);
    pens[135] = 3;
    for entry in ram[0x4000..0x8000].as_chunks_mut::<4>().0 {
        set(entry, 0, 1);
        set(entry, 2, 32);
    }
    let palette = std::array::from_fn(|i| i as u32);
    let raster = [tile_map(0, 1, 0x9000), tile_map(104, 1, 0x9040)];
    let frame = Frame {
        ram: &ram,
        output: &[0; 16],
        objects: &[0; 8192],
        raster: &raster,
        palette: &palette,
    };
    let mut display = Display::default();
    let screen = display.compose(&pens, &frame).unwrap();
    assert_eq!(screen[104 * WIDTH - 1], 513);
    assert_eq!(&screen[104 * WIDTH..104 * WIDTH + 2], &[515, 514]);
    assert_eq!(screen[HEIGHT * WIDTH - 1], 514);
}

#[test]
fn object_order_precedes_priority_and_the_scroll_wins_ties() {
    let mut data = [0; 8192];
    // High-level object first, then a lower one covering a subset.
    for (i, words) in [
        [0xe004, 5, 1, 1],
        [0x400c, 5, 2, 2],
        [0, 0x8000, 0, 0],
        [0xe01c, 5, 1, 1],
    ]
    .iter()
    .enumerate()
    {
        for (j, &v) in words.iter().enumerate() {
            set(&mut data, 8 * i + 2 * j, v);
        }
    }
    let mut reg = [0; 16];
    reg[9] = 4;
    reg[11] = 5;
    reg[5] = 0x20;
    let mut pens = vec![1; 1024];
    pens[256..512].fill(2);
    pens[512..768].fill(3);
    pens[512] = 15;
    let raster = [tile_map(0, 1, 0x9000)];
    let palette = std::array::from_fn(|i| i as u32);
    let frame = Frame {
        ram: &[0; 0x30000],
        output: &reg,
        objects: &data,
        raster: &raster,
        palette: &palette,
    };
    let mut display = Display::default();
    assert_eq!(display.compose(&pens, &frame).unwrap()[0], 513);
    let invalid = Frame {
        raster: &[],
        objects: &[0; 8192],
        ..frame
    };
    assert!(display.compose(&pens, &invalid).is_err());
    let screen = display.compose(&pens, &frame).unwrap();
    assert_eq!(screen[0], 18);
    assert_eq!(screen[8], 18);
    assert_eq!(screen[9], 513);
    assert_eq!(screen[24], 513);
    let mut lower = reg;
    lower[5] = 0x10;
    let screen = display
        .compose(
            &pens,
            &Frame {
                output: &lower,
                ..frame
            },
        )
        .unwrap();
    assert_eq!(screen[9], 35);
}

#[test]
fn topmost_instance_of_each_plane_caps_priorities_below() {
    // bottom to top: 1, 2, 1, 3. The higher 1 is disabled but caps 2.
    let order = (1 << 6) | (2 << 8) | (1 << 10) | (3 << 12) | 4;
    assert_eq!(
        layers(order, 0x4720),
        [Some((3, 4)), Some((1, 2)), Some((2, 2)), None]
    );
}
