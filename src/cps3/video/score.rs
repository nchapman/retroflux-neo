//! Fixed 8x8 overlay after full-screen zoom. Each changed row offset
//! redraws a whole glyph row, not just the current scanline.

use super::{Frame, HEIGHT, WIDTH};

pub(super) fn overlay(frame: &Frame<'_>, pixels: &mut [u16]) -> Result<(), &'static str> {
    let bank = if frame.score_bank & 0x0100_0000 == 0 {
        0x800
    } else {
        0
    };
    let mut last = 0;
    for line in 0..HEIGHT {
        let scroll = (frame.score[0x1000 + ((line + 511) & 511)] >> 16) as i32;
        if line % 8 != 0 && scroll == last {
            continue;
        }
        last = scroll;
        let row = bank + (line / 8) * 64;
        for (column, &entry) in frame.score[row..row + 64].iter().enumerate() {
            let tile = (entry as usize >> 16) & 511;
            let x = column as i32 * 8 - scroll;
            if tile == 0 || !(-7..=WIDTH as i32 - 8).contains(&x) {
                continue;
            }
            let base = usize::from(frame.score_page) * 512 + ((entry as usize >> 1) & 31) * 16;
            let palette = frame
                .colors
                .get(base..base + 16)
                .ok_or("score palette outside color RAM")?;
            let glyph = &frame.score[0x2000 + tile * 16..];
            let flip_x = if entry & 128 != 0 { 7 } else { 0 };
            let flip_y = if entry & 64 != 0 { 7 } else { 0 };
            for ty in 0..8 {
                let y = (line & !7) + (ty ^ flip_y);
                for tx in 0..8 {
                    // Only the low byte of each 16-bit word is connected.
                    let shift = 16 - ((tx & 2) * 8) + (tx & 1) * 4;
                    let pen = ((glyph[ty * 2 + tx / 4] >> shift) & 15) as usize;
                    let dest = (y * WIDTH + (tx ^ flip_x)) as i32 + x;
                    if pen != 0 && dest >= 0 {
                        pixels[dest as usize] = palette[pen];
                    }
                }
            }
        }
    }
    Ok(())
}
