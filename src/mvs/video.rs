//! MVS register file and raster events at 100% CPU speed. See FBNeo 88e7f4a5,
//! neo_run.cpp (NeoFrame, NeoIRQUpdate, video handlers) and neo_palette.cpp.

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

use std::sync::Arc;
mod fixed;
mod render;
pub(super) use render::Renderer;
mod sprites;

#[derive(Clone)]
pub(super) struct Graphics {
    pub(super) width: usize,
    pub(super) alternate_text: bool,
    raster_adjust: u8,
    line_by_line: bool,
    pub(super) limit_sprites: bool,
    text: [Arc<fixed::Fixed>; 2],
    sprites: Arc<sprites::Sprites>,
}

impl Graphics {
    pub(super) fn swap_board_text(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.text[1], &mut other.text[1]);
    }

    pub(super) fn configure(&mut self, set: &str) {
        self.line_by_line = matches!(set, "moshougi" | "neodrift" | "zedblade");
        self.raster_adjust = if set == "spinmast" { 3 } else { 0 };
        // No current catalog entry uses NeoSpriteCalcLimit (not even bstars2).
        self.limit_sprites = false;
    }

    pub(super) fn new(width: usize, game: Vec<u8>, board: Vec<u8>, chips: Vec<Vec<u8>>) -> Self {
        Self {
            width,
            alternate_text: false,
            raster_adjust: 0,
            line_by_line: false,
            limit_sprites: false,
            text: [
                Arc::new(fixed::Fixed::new(game)),
                Arc::new(fixed::Fixed::new(board)),
            ],
            sprites: Arc::new(sprites::Sprites::new(chips)),
        }
    }
}

pub(super) const LINE: u64 = 768;
pub(super) const FRAME: u64 = 264 * LINE;
const NO_IRQ: i32 = i32::MAX;

pub(super) struct Video {
    vram: Vec<u16>,
    address: u16,
    modulo: u16,
    colors: Vec<u8>,
    converted: Vec<u32>,
    refresh: bool,
    pub(super) pixels: Vec<u32>,
    first: usize,
    sprites: sprites::State,
    // In line mode NeoFrame only accepts deadlines at or beyond the
    // entry timer, then strictly later than the last delivered IRQ.
    last_irq: Option<i32>,
    pub(super) line_by_line: bool,
    pub(super) dirty: bool,
    next_line: Option<u64>,
    palette: usize,
    empty_slot: bool,
    pub(super) board_text: bool,
    dark: bool,
    control: u16,
    interval: u32,
    // Signed frame-relative cycles, as in NeoFrame. An overflowing
    // autoload can be negative (overdue) until the next frame boundary.
    frame_start: u64,
    last_change: u64,
    timer: i32,
    // Transient: a run segment ends before every frame-boundary save.
    wait_segment: bool,
    pending: u8,
    pub(super) level: u8,
    delay: u16,
    animation: u16,
}

impl Video {
    registers!(
        address, modulo, board_text, dark, control, interval, pending, level, delay, animation
    );

    pub(super) fn save_extra(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.sprites.save(w)
    }

    pub(super) fn load_extra(&mut self, r: &mut Reader<'_>) -> Result<(), CoreError> {
        self.sprites.load(r)
    }

    pub(super) fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        self.save_registers(w)?;
        w.write(&(self.palette != 0))?;
        w.write(&self.deadline().unwrap_or(u64::MAX))?;
        w.bytes(&self.colors)?;
        for word in &self.vram {
            w.write(word)?;
        }
        Ok(())
    }

    pub(super) fn load(r: &mut Reader<'_>, width: usize, start: u64) -> Result<Self, CoreError> {
        let mut video = Self::new(width);
        video.load_registers(r)?;
        video.select(usize::from(r.read::<bool>()?));
        let due = r.read::<u64>()?;
        if video.delay > 255
            || video.interval > 0x7fffffff
            || !matches!((video.pending, video.level), (0, 0) | (4 | 6, 1))
            || (due != u64::MAX && !(start..start + NO_IRQ as u64).contains(&due))
        {
            return Err("invalid MVS video boundary".into());
        }
        video.frame_start = start;
        if due != u64::MAX {
            video.timer = (due - start) as i32;
        }
        r.bytes_into(&mut video.colors)?;
        for word in &mut video.vram {
            *word = r.read()?;
        }
        // begin() reconstructs the palette before any visible scanline.
        video.refresh = true;
        Ok(video)
    }
}

impl Video {
    pub(super) fn new(width: usize) -> Self {
        Self {
            vram: vec![0; 0x10000],
            address: 0,
            modulo: 0,
            colors: vec![0; 0x4000],
            converted: vec![0; 8192],
            refresh: false,
            pixels: vec![0; width * 224],
            first: 16,
            sprites: sprites::State::default(),
            last_irq: None,
            line_by_line: false,
            dirty: false,
            next_line: None,
            palette: 0,
            empty_slot: false,
            board_text: false,
            dark: false,
            control: 4 << 8,
            interval: 0,
            frame_start: 0,
            last_change: 0,
            timer: NO_IRQ,
            wait_segment: false,
            pending: 0,
            level: 0,
            delay: 0,
            animation: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.remap();
        self.next_line = None;
        self.last_irq = None;
        self.dirty = false;
        self.address = 0;
        self.modulo = 0;
        self.palette = 0;
        self.board_text = false;
        self.control = 4 << 8;
        self.interval = 0;
        self.timer = NO_IRQ;
        self.wait_segment = false;
        self.pending = 0;
        self.level = 0;
        self.delay = 0;
        self.animation = 0;
    }

    pub(super) fn select(&mut self, bank: usize) {
        self.palette = bank * 0x2000;
    }

    pub(super) fn color(&self, addr: usize) -> u8 {
        // Only the first 8 KiB page is remapped on bank changes.
        let base = if addr < 0x402000 { self.palette } else { 0 };
        self.colors[base + (addr & 0x1fff)]
    }

    pub(super) fn after_palette(&self, addr: u32) -> u16 {
        // RAMIndex: palette 0, palette 1, then graphics RAM.
        if addr == 0x401ffe && self.palette != 0 {
            self.vram[0]
        } else {
            u16::from_be_bytes([self.colors[0x2000], self.colors[0x2001]])
        }
    }

    pub(super) fn paint(&mut self, addr: usize, value: u8) {
        // Unlike reads, NeoPalWriteByte/Word use the selected bank throughout
        // the entire 4 MiB write aperture, including the high mirrors.
        let index = self.palette + (addr & 0x1fff);
        if self.colors[index] != value {
            self.colors[index] = value;
            let word = index & !1;
            self.converted[index / 2] = fixed::color(
                u16::from_be_bytes([self.colors[word], self.colors[word + 1]]),
                self.dark,
            );
        }
    }

    pub(super) fn shadow(&mut self, dark: bool) {
        // A repeated strobe cannot invalidate any additional pens. Never
        // clear a pending rebuild: intervening writes use the live latch.
        self.refresh |= self.dark != dark;
        self.dark = dark;
    }

    pub(super) fn set_empty_slot(&mut self, empty: bool) {
        self.empty_slot = empty;
    }

    pub(super) fn remap(&mut self) {
        // NeoMapActiveCartridge returns before clearing selectors for an
        // empty socket, including when reset remaps the current slot.
        if !self.empty_slot {
            self.vram[0x7500..0x7600].fill(0);
        }
    }

    pub(super) fn begin_frame(&mut self, gfx: &Graphics) {
        self.line_by_line = gfx.line_by_line;
        self.begin();
        if gfx.limit_sprites && !self.empty_slot {
            self.sprites.banks = self.sprites.bank_limit(&self.vram);
        }
    }

    // The board clears before the visible portion, but sprite fetches use
    // live video memory and the palette active at each raster boundary.
    pub(super) fn begin(&mut self) {
        self.wait_segment = false;
        self.sprites.banks = sprites::BANKS;
        self.next_line = self.line_by_line.then_some(0);
        self.last_irq = self.line_by_line.then(|| self.timer.wrapping_sub(1));
        self.dirty = false;
        if std::mem::take(&mut self.refresh) {
            for (color, &bytes) in self
                .converted
                .iter_mut()
                .zip(self.colors.as_chunks::<2>().0)
            {
                *color = fixed::color(u16::from_be_bytes(bytes), self.dark);
            }
        }
        self.pixels.fill(self.converted[self.palette / 2 + 0xfff]);
        self.first = 16;
    }

    fn draw_to(&mut self, gfx: &Graphics, end: usize) {
        if end <= self.first {
            return;
        }
        let first = std::mem::replace(&mut self.first, end);
        if self.empty_slot {
            return;
        }
        let bank = self.palette / 2;
        #[cfg(feature = "profile")]
        crate::profile::count(|w| w.video_slices += 1);
        gfx.sprites.draw(
            &mut self.pixels,
            &mut self.sprites,
            first..end,
            &self.vram,
            self.animation,
            &self.converted[bank..bank + 4096],
        );
    }

    pub(super) fn raster(&mut self, gfx: &Graphics, at: u64) {
        let line = ((at / LINE + 248) % 264) as usize;
        let write_slice = self.next_line.is_some() && std::mem::take(&mut self.dirty);
        let lag = if write_slice { 6 } else { 5 };
        self.draw_to(
            gfx,
            (line + usize::from(gfx.raster_adjust))
                .saturating_sub(lag)
                .min(240),
        );
    }

    pub(super) fn finish(&mut self, gfx: &Graphics) {
        self.draw_to(gfx, 240);
        if self.empty_slot && !self.board_text {
            return;
        }
        let bank = self.palette / 2;
        gfx.text[usize::from(self.board_text)].draw(
            &mut self.pixels,
            gfx.width,
            &self.vram,
            &self.converted[bank..bank + 4096],
            gfx.alternate_text && !self.board_text,
        );
    }

    pub(super) fn read(&self, at: u64, addr: u32) -> u16 {
        match addr & 6 {
            4 => self.modulo,
            6 => {
                let line = (at / LINE + 248) % 264;
                ((line + 248) as u16) << 7 | (self.animation & 7)
            }
            _ => self.vram[self.address as usize],
        }
    }

    pub(super) fn segment_end(&self, until: u64) -> u64 {
        self.next_line.map_or(until, |line| line.min(until))
    }

    pub(super) fn deadline(&self) -> Option<u64> {
        (self.timer != NO_IRQ).then(|| {
            self.frame_start
                .saturating_add_signed(i64::from(self.timer))
        })
    }

    // SekRunAdjust is called on the enable edge or a relative reload,
    // not on every write of an already enabled control register.
    pub(super) fn adjusts_run(&self, addr: u32, value: u16) -> bool {
        match addr & 14 {
            6 => self.control & 0x10 == 0 && value & 0x10 != 0,
            10 => self.control & 0x20 != 0,
            _ => false,
        }
    }

    pub(super) fn write(&mut self, at: u64, addr: u32, value: u16) {
        match addr & 14 {
            0 => self.address = value,
            2 => {
                if self.vram[self.address as usize] != value {
                    self.last_change = at;
                    self.vram[self.address as usize] = value;
                }
                self.dirty = true;
                // Auto-increment wraps inside the selected bank, even backwards.
                self.address =
                    (self.address & 0x8000) | (self.address.wrapping_add(self.modulo) & 0x7fff);
            }
            4 => self.modulo = value,
            6 => {
                // Enabling an overdue timer ends the current CPU timeslice.
                if self.control & 0x10 == 0 && value & 0x10 != 0 {
                    self.wait_segment = false;
                }
                self.control = value;
            }
            8 => self.interval = self.interval & 0xffff | u32::from(value & 0x7fff) << 16,
            10 => {
                self.interval = self.interval & 0xffff0000 | u32::from(value);
                if self.control & 0x20 != 0 {
                    let now = (at - self.frame_start) as i32;
                    let due = now.wrapping_add(self.irq_cycles(8));
                    self.timer = if due < 0 { NO_IRQ } else { due };
                    self.wait_segment = false;
                }
            }
            12 => {
                self.pending &= !(value as u8);
                self.level = if self.pending & 4 != 0 {
                    1
                } else {
                    self.pending
                };
            }
            _ => {}
        }
    }

    fn irq_cycles(&self, offset: u64) -> i32 {
        ((u64::from(self.interval) + offset) * 2).min(NO_IRQ as u64) as i32
    }

    // True requests a sprite slice (an IRQ or, in line mode, a write).
    pub(super) fn poll(&mut self, at: u64) -> bool {
        let boundary = self.next_line.is_some_and(|next| at >= next);
        if boundary {
            self.next_line = Some((at / LINE + 1) * LINE);
            self.wait_segment = false;
        }
        let now = (at - self.frame_start) as i32;
        if !self.wait_segment && self.timer <= now {
            // Even a masked deadline ends NeoSekRun. Consume pending writes
            // once at that stop, not after each subsequent instruction.
            if self.control & 0x10 == 0 || self.last_irq.is_some_and(|last| self.timer <= last) {
                self.wait_segment = true;
                return self.next_line.is_some() && self.dirty;
            }
            if self.next_line.is_some() {
                self.last_irq = Some(self.timer);
            }
            self.pending |= 2;
            self.level = 2;
            if self.control & 0x80 != 0 {
                self.timer = self.timer.wrapping_add(self.irq_cycles(1));
            }
            self.dirty = false;
            // NeoFrame runs straight to the segment boundary if the timer
            // is still overdue. Keep the deadline for the next segment,
            // rather than issuing an IRQ on every instruction or losing it.
            self.wait_segment = self.timer <= now;
            return true;
        }
        boundary && self.dirty
    }

    pub(super) fn line_zero(&mut self) {
        self.wait_segment = false;
        if self.control & 8 == 0 {
            self.delay += 1;
            if self.delay > self.control >> 8 {
                self.delay = 0;
                self.animation = self.animation.wrapping_add(1);
            }
        }
    }

    pub(super) fn vblank(&mut self, at: u64) {
        self.next_line = None;
        self.last_irq = None;
        self.pending |= 4;
        self.level = 1;
        self.wait_segment = false;
        // Vblank only replaces an existing deadline on a valid conversion.
        let reload = self.irq_cycles(0);
        if self.control & 0x40 != 0 && reload != NO_IRQ {
            self.timer = reload;
        } else if self.timer != NO_IRQ {
            self.timer = self.timer.wrapping_sub(FRAME as i32);
            if self.timer < 0 {
                self.timer = NO_IRQ;
            }
        }
        self.frame_start = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vblank_load_uses_pixel_periods_and_rejects_stale_saved_deadlines() {
        let mut video = Video::new(320);
        video.write(0, 6, 0x50);
        video.write(0, 8, 0x8000); // high bit is not part of the interval
        video.write(0, 10, 10);
        video.vblank(FRAME);
        assert!(!video.poll(FRAME + 19));
        assert!(video.poll(FRAME + 20));
        video.write(FRAME + 20, 12, 2);
        // This first-frame deadline cannot be loaded one frame later.
        let mut bytes = vec![0; 0x25000];
        video.save(&mut Writer::new(&mut bytes)).unwrap();
        assert!(Video::load(&mut Reader::new(&bytes), 320, FRAME).is_ok());
        assert!(Video::load(&mut Reader::new(&bytes), 320, 2 * FRAME).is_err());
    }

    #[test]
    fn shadow_rebuild_waits_for_clear_but_changed_pens_use_the_new_latch() {
        let mut video = Video::new(320);
        for bank in [0, 1] {
            video.select(bank);
            video.paint(0x1ffe, 0x80);
        }
        video.begin();
        video.shadow(true);
        video.paint(0x1ffe, 0x80); // same data, no reconversion
        assert_eq!(video.converted[0x1fff], 0x040404);
        video.paint(0x1fff, 1);
        assert_eq!(video.converted[0x1fff], fixed::color(0x8001, true));
        assert_eq!(video.pixels[0], 0x040404);
        video.select(0);
        video.begin();
        assert_eq!(video.pixels[0], 0x020202);
    }

    #[test]
    fn animation_freeze_retains_divider_phase_and_reset_restores_default_speed() {
        let mut video = Video::new(320);
        video.write(0, 6, 0x100);
        video.line_zero();
        video.write(0, 6, 0x108);
        for _ in 0..8 {
            video.line_zero();
        }
        assert_eq!(video.read(0, 6) & 7, 0);
        video.write(0, 6, 0x100);
        video.line_zero();
        assert_eq!(video.read(0, 6) & 7, 1);
        video.reset();
        for _ in 0..4 {
            video.line_zero();
            assert_eq!(video.read(0, 6) & 7, 0);
        }
        video.line_zero();
        assert_eq!(video.read(0, 6) & 7, 1);
    }

    #[test]
    fn alternate_text_uses_absolute_columns_and_board_text_bypasses_banking() {
        let mut raw = vec![0; 0x80000];
        for (i, bank) in raw.as_chunks_mut::<0x20000>().0.iter_mut().enumerate() {
            bank[16] = 1 + i as u8;
        }
        let mut board = vec![0; 0x20000];
        board[16] = 5;
        let mut gfx = Graphics::new(304, raw, board, vec![vec![0; 64]; 2]);
        gfx.alternate_text = true;
        let mut video = Video::new(304);
        video.vram[0x7501] = 0x0301; // columns 1 and 5: banks 0 and 2
        video.vram[0x7521] = 0x0800; // column 6: bank 1
        video.converted[..6].copy_from_slice(&[0, 1, 2, 3, 4, 5]);
        video.begin();
        video.finish(&gfx);
        assert_eq!(
            [video.pixels[0], video.pixels[32], video.pixels[40]],
            [1, 3, 2]
        );
        assert_eq!(video.pixels[8 * 304], 4);
        video.board_text = true;
        video.begin();
        video.finish(&gfx);
        assert_eq!(video.pixels[0], 5);
    }

    #[test]
    fn display_profiles_are_reapplied_after_restore_and_do_not_leak() {
        let blank = vec![0; 0x20000];
        let mut gfx = Graphics::new(320, blank.clone(), blank, vec![vec![0; 64]; 2]);
        let mut bytes = vec![0; 0x25000];
        Video::new(320).save(&mut Writer::new(&mut bytes)).unwrap();
        for set in ["moshougi", "neodrift", "zedblade"] {
            let mut video = Video::load(&mut Reader::new(&bytes), 320, 0).unwrap();
            gfx.configure(set);
            video.begin_frame(&gfx);
            assert!(!video.poll(40 * LINE));
            video.write(40 * LINE + 4, 2, 0);
            assert!(video.poll(41 * LINE));
            video.raster(&gfx, 41 * LINE);
            assert_eq!(video.first, 19);
        }
        for (set, end) in [("spinmast", 23), ("bstars2", 20)] {
            let mut video = Video::new(320);
            gfx.configure(set);
            video.begin_frame(&gfx);
            assert_eq!(video.sprites.banks, sprites::BANKS);
            video.write(40 * LINE + 4, 2, 0);
            assert!(!video.poll(41 * LINE));
            video.raster(&gfx, 41 * LINE);
            assert_eq!(video.first, end);
        }
    }

    #[test]
    fn bank_cutoff_is_latched_before_the_first_slice_not_recomputed_per_line() {
        let blank = vec![0; 0x20000];
        let mut gfx = Graphics::new(320, blank.clone(), blank, vec![vec![255; 64]; 2]);
        gfx.limit_sprites = true;
        let mut video = Video::new(320);
        video.paint(30, 0x80);
        // One full-height anchor with 95 chained columns consumes every
        // line's budget, even though all 96 columns are off the right edge.
        video.vram[0x8200] = 32;
        video.vram[0x8400] = 320 << 7;
        video.vram[0x8201..0x8260].fill(64);
        video.vram[0x8260] = (496 << 7) | 1;
        video.vram[0x8060] = 255;
        video.begin_frame(&gfx);
        assert_eq!(video.sprites.banks, 96);
        video.raster(&gfx, 45 * LINE);
        video.write(45 * LINE, 0, 0x825f);
        video.write(45 * LINE, 2, 0);
        video.finish(&gfx);
        assert_eq!(video.pixels[8 * 320], 0);
        video.begin_frame(&gfx);
        assert_eq!(video.sprites.banks, 97);
        video.finish(&gfx);
        assert_eq!(video.pixels[8 * 320], 0x040404);
    }

    #[test]
    fn line_mode_rejects_deadlines_before_the_display_entry_timer() {
        for initial in [NO_IRQ, (60 * LINE) as i32] {
            let mut video = Video::new(320);
            video.line_by_line = true;
            video.timer = initial;
            video.begin();
            assert!(!video.poll(40 * LINE));
            video.write(41 * LINE, 6, 0x30);
            video.write(41 * LINE, 10, 0);
            assert!(!video.poll(41 * LINE + 16));
            assert!(!video.poll(42 * LINE));
            assert_eq!(video.level, 0);
        }
    }

    #[test]
    fn masked_deadline_ends_a_line_segment_once_without_an_irq() {
        let mut video = Video::new(320);
        video.line_by_line = true;
        let start = 40 * LINE;
        video.write(start - 16, 6, 0x20);
        video.write(start - 16, 10, 50);
        video.begin();
        assert!(!video.poll(start));
        video.write(start + 8, 2, 1);
        assert!(!video.poll(start + 99));
        assert!(video.poll(start + 100));
        assert_eq!(video.level, 0);
        video.write(start + 104, 2, 2);
        assert!(!video.poll(start + 108));
        assert!(video.poll(start + LINE));
    }

    #[test]
    fn line_rendering_latches_vram_writes_at_the_next_line_not_status_reads() {
        let blank = vec![0; 0x20000];
        let mut gfx = Graphics::new(320, blank.clone(), blank, vec![vec![0; 64]; 2]);
        let mut video = Video::new(320);
        video.line_by_line = true;
        video.write(40 * LINE - 16, 6, 0x30);
        video.write(40 * LINE - 16, 10, 2 * LINE as u16);
        video.begin();
        assert!(!video.poll(40 * LINE));
        video.read(40 * LINE + 8, 6);
        assert!(!video.poll(41 * LINE));
        video.write(41 * LINE + 4, 2, 0x1000);
        assert!(!video.poll(42 * LINE - 1));
        assert!(video.poll(42 * LINE));
        video.raster(&gfx, 42 * LINE);
        assert_eq!(video.first, 20); // line 26 minus six
        assert_eq!(video.level, 0);
        assert!(!video.poll(43 * LINE));
        gfx.raster_adjust = 3;
        video.write(44 * LINE - 16, 2, 0x2000); // IRQ takes precedence
        assert!(video.poll(44 * LINE));
        video.raster(&gfx, 44 * LINE);
        assert_eq!(video.first, 26); // line 28 minus five plus three
        assert_eq!(video.level, 2);
        assert!(!video.poll(45 * LINE));
    }

    #[test]
    fn overdue_raster_reasserts_only_at_the_next_run_segment() {
        let mut video = Video::new(320);
        video.write(0, 6, 0x30);
        video.write(0, 10, 2);
        assert!(video.poll(20));
        video.write(24, 12, 2);
        assert!(!video.poll(28));
        video.line_zero();
        assert!(video.poll(16 * LINE));
        video.write(16 * LINE, 12, 2);
        video.begin();
        assert!(video.poll(40 * LINE));
        assert!(!video.poll(41 * LINE));
        video.vblank(FRAME);
        assert!(!video.poll(FRAME));
    }

    #[test]
    fn late_autoload_uses_deadline_not_poll_time_and_does_not_spin() {
        let mut video = Video::new(320);
        video.write(0, 6, 0xb0);
        video.write(0, 10, 2);
        assert!(video.poll(24)); // due at 20, reload at 26
        assert!(!video.poll(25));
        assert!(video.poll(34)); // due at 26, reload already overdue at 32
        assert!(!video.poll(38));
        video.write(40, 10, 0); // reprogramming shortens the segment
        assert!(video.poll(56));
    }

    #[test]
    fn relative_irq_deadline_must_fit_signed_frame_cycles() {
        let mut video = Video::new(320);
        video.write(FRAME + 32, 6, 0x30);
        video.write(FRAME + 32, 8, 0x3fff);
        video.write(FRAME + 32, 10, 0xfff0);
        assert_eq!(video.deadline(), None);
    }

    #[test]
    fn saturated_vblank_interval_preserves_existing_future_deadline_across_restore() {
        let mut video = Video::new(320);
        video.write(FRAME - 16, 6, 0x30);
        video.write(FRAME - 16, 10, 8);
        video.write(FRAME - 12, 6, 0x50);
        video.write(FRAME - 8, 8, 0xc000);
        video.vblank(FRAME);
        let mut bytes = vec![0; 0x25000];
        video.save(&mut Writer::new(&mut bytes)).unwrap();
        let mut restored = Video::load(&mut Reader::new(&bytes), 320, FRAME).unwrap();
        for v in [&mut video, &mut restored] {
            assert!(!v.poll(FRAME + 15));
            assert!(v.poll(FRAME + 16));
            assert_eq!(v.level, 2);
            v.write(FRAME + 20, 12, 2);
            assert_eq!(v.level, 1);
        }
    }

    #[test]
    fn empty_slot_reset_preserves_text_commands_until_populated_remap() {
        let mut video = Video::new(320);
        video.write(0, 0, 0x7500);
        video.write(0, 2, 0x0200);
        video.set_empty_slot(true);
        video.reset();
        video.write(0, 0, 0x7500);
        assert_eq!(video.read(0, 2), 0x0200);
        video.set_empty_slot(false);
        video.remap();
        assert_eq!(video.read(0, 2), 0);
    }

    #[test]
    fn empty_slot_skips_game_layers_without_redrawing_finished_slices_or_hiding_sfix() {
        let mut game = vec![0; 0x20000];
        game[16] = 1;
        let mut board = vec![0; 0x20000];
        board[16] = 2;
        let mut gfx = Graphics::new(320, game, board, vec![vec![255; 64]; 2]);
        let mut video = Video::new(320);
        video.paint(2, 0x80);
        video.paint(4, 0xff);
        video.paint(5, 0xff);
        video.paint(30, 0x80);
        video.vram[0x8000] = 0xfff;
        video.vram[0x8200] = (496 << 7) | 1;
        video.begin_frame(&gfx);
        video.set_empty_slot(true);
        video.raster(&gfx, 45 * LINE);
        video.set_empty_slot(false);
        video.finish(&gfx);
        assert_eq!(&video.pixels[..2], &[0x040404, 0]);
        assert_eq!(video.pixels[8 * 320 + 1], 0x040404);
        video.begin_frame(&gfx);
        video.set_empty_slot(true);
        video.finish(&gfx);
        assert!(video.pixels.iter().all(|&p| p == 0));
        video.begin_frame(&gfx);
        video.board_text = true;
        let blank = vec![0; 0x20000];
        let mut next = Graphics::new(320, blank.clone(), blank, vec![vec![0; 64]; 2]);
        gfx.swap_board_text(&mut next);
        video.finish(&next);
        assert_eq!(&video.pixels[..2], &[0xffffff, 0]);
    }

    #[test]
    fn first_chain_inherits_last_draw_even_across_reset_and_clipped_anchor() {
        let blank = vec![0; 0x20000];
        let gfx = Graphics::new(320, blank.clone(), blank, vec![vec![255; 64]; 2]);
        let mut video = Video::new(320);
        video.paint(30, 0x80);
        video.vram[0x8000 + 380] = 0x3ff;
        video.vram[0x8200 + 380] = (496 << 7) | 1;
        video.vram[0x8400 + 380] = 508 << 7;
        video.vram[0x8200] = 64;
        video.begin_frame(&gfx);
        video.raster(&gfx, 45 * LINE);
        video.finish(&gfx);
        assert_eq!(video.pixels[0], 0);
        assert_eq!(video.pixels[8 * 320], 0x040404);
        video.vblank(FRAME);
        let mut bytes = vec![0; 0x25000];
        let mut writer = Writer::new(&mut bytes);
        video.save(&mut writer).unwrap();
        video.save_extra(&mut writer).unwrap();
        let mut reader = Reader::new(&bytes);
        let mut restored = Video::load(&mut reader, 320, FRAME).unwrap();
        restored.load_extra(&mut reader).unwrap();
        video.reset();
        for v in [&mut video, &mut restored] {
            v.begin_frame(&gfx);
            v.finish(&gfx);
            assert_eq!(v.pixels[0], 0x040404);
            assert_eq!(v.pixels[15 * 320], 0x040404);
            assert_eq!(v.pixels[16 * 320], 0);
        }
    }

    #[test]
    fn sprite_tail_accepts_zero_padding_and_rejects_invalid_chain_registers() {
        let mut video = Video::new(320);
        video.load_extra(&mut Reader::new(&[0; 9])).unwrap();
        for (offset, value) in [(5, 2), (6, 16), (8, 64)] {
            let mut bytes = [0; 9];
            bytes[offset] = value;
            assert!(video.load_extra(&mut Reader::new(&bytes)).is_err());
        }
    }

    #[test]
    fn overflowed_autoload_remains_overdue_and_wraps_again_next_segment() {
        let mut video = Video::new(320);
        video.write(0, 6, 0xb0);
        video.write(0, 10, 0); // due at 16
        video.write(4, 8, 0x4000); // conversion saturates at INT_MAX
        assert!(video.poll(16));
        assert!(!video.poll(20));
        video.line_zero();
        assert!(video.poll(16 * LINE));
        video.begin();
        assert!(video.poll(40 * LINE));
        video.vblank(FRAME);
        // Subtracting the frame from INT_MIN + 13 wraps positive.
        assert_eq!(video.deadline(), Some(0x8000_000d));
        let mut bytes = vec![0; 0x25000];
        video.save(&mut Writer::new(&mut bytes)).unwrap();
        let restored = Video::load(&mut Reader::new(&bytes), 320, FRAME).unwrap();
        assert_eq!(restored.deadline(), video.deadline());
    }

    #[test]
    fn raster_keeps_finished_sprite_lines_but_draws_text_only_at_the_end() {
        let blank = vec![0; 0x20000];
        let mut board = blank.clone();
        board[16] = 2; // top left of tile zero
        let gfx = Graphics::new(320, blank, board, vec![vec![255; 64]; 2]);
        let mut video = Video::new(320);
        video.vram[0x8200] = (496 << 7) | 1;
        video.vram[0x8000] = 0x0fff;
        video.paint(30, 0x80);
        video.begin();
        // Physical line 29, latched through line 23 (8 visible rows).
        video.raster(&gfx, 45 * LINE);
        video.select(1);
        video.paint(30, 0xff);
        video.paint(31, 0xff);
        video.board_text = true;
        video.finish(&gfx);
        assert_eq!(video.pixels[0], 0);
        assert_eq!(video.pixels[1], 0x040404);
        assert_eq!(video.pixels[7 * 320], 0x040404);
        assert_eq!(video.pixels[8 * 320 + 1], 0xffffff);
        assert_eq!(video.pixels[16 * 320 + 1], 0);
    }
}
