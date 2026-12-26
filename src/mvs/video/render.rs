//! Speculate a single uninterrupted pass. The board retains all live latches
//! and RAM until the rendered inputs are compared at the real display end.
use super::*;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::{Builder, JoinHandle};

// Tiles, text, selectors and the three sprite control tables.
const DISPLAY_WORDS: usize = 0x8400 + sprites::BANKS;

pub(in crate::mvs) struct Renderer {
    pub(in crate::mvs) due: u64,
    worker: Option<Worker>,
    spare: Option<Box<Pass>>,
    busy: bool,
    late: u8,
}

struct Pass {
    gfx: Graphics,
    video: Video,
    clear: u32,
    #[cfg(feature = "profile")]
    rows: [u64; 3],
}

struct Worker {
    send: Option<SyncSender<Box<Pass>>>,
    done: Receiver<Box<Pass>>,
    thread: Option<JoinHandle<()>>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self {
            due: u64::MAX,
            worker: None,
            spare: None,
            busy: false,
            late: 0,
        }
    }
}

impl Renderer {
    #[cfg(test)]
    pub(in crate::mvs) fn running(&self) -> bool {
        self.busy
    }

    pub(in crate::mvs) fn schedule(&mut self, start: u64, video: &Video) {
        if self.late < 3 && !video.line_by_line && !video.empty_slot {
            self.due = start + 80 * LINE;
        }
    }

    pub(in crate::mvs) fn start(&mut self, video: &Video, gfx: &Graphics) {
        self.due = u64::MAX;
        if video.first != 16 || video.empty_slot {
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::new();
        }
        let Some(worker) = &self.worker else { return };
        let mut pass = self.spare.take().unwrap_or_else(|| {
            Box::new(Pass {
                gfx: gfx.clone(),
                video: Video::new(gfx.width),
                clear: 0,
                #[cfg(feature = "profile")]
                rows: [0; 3],
            })
        });
        pass.gfx.clone_from(gfx);
        pass.clear = video.pixels[0];
        let copy = &mut pass.video;
        copy.first = 16;
        copy.sprites.copy_latches(&video.sprites);
        copy.board_text = video.board_text;
        copy.animation = video.animation;
        copy.vram[..DISPLAY_WORDS].copy_from_slice(&video.vram[..DISPLAY_WORDS]);
        copy.converted[..4096]
            .copy_from_slice(&video.converted[video.palette / 2..video.palette / 2 + 4096]);
        self.busy = worker.send.as_ref().unwrap().send(pass).is_ok();
    }

    pub(in crate::mvs) fn cancel(&mut self) {
        self.due = u64::MAX;
        if std::mem::take(&mut self.busy) {
            self.spare = self.worker.as_ref().unwrap().done.recv().ok();
        }
    }

    /// Complete the display. Returns whether the speculative pass was used.
    pub(in crate::mvs) fn finish(&mut self, video: &mut Video, gfx: &Graphics) -> bool {
        // Suppress speculation during sustained late sprite updates.
        self.late = if video.last_change >= video.frame_start + 80 * LINE {
            (self.late + 3).min(12)
        } else {
            self.late.saturating_sub(1)
        };
        let rendered = self.busy;
        self.cancel();
        if rendered && let Some(pass) = &mut self.spare {
            let copy = &mut pass.video;
            if video.first == 16
                && !video.empty_slot
                && copy.board_text == video.board_text
                && copy.animation == video.animation
                && copy.sprites.banks == video.sprites.banks
                && pass.gfx.width == gfx.width
                && pass.gfx.alternate_text == gfx.alternate_text
                && Arc::ptr_eq(&pass.gfx.sprites, &gfx.sprites)
                && Arc::ptr_eq(
                    &pass.gfx.text[usize::from(video.board_text)],
                    &gfx.text[usize::from(video.board_text)],
                )
                && copy.vram[..DISPLAY_WORDS] == video.vram[..DISPLAY_WORDS]
                && copy.converted[..4096]
                    == video.converted[video.palette / 2..video.palette / 2 + 4096]
            {
                video.first = 240;
                video.sprites.copy_latches(&copy.sprites);
                std::mem::swap(&mut video.pixels, &mut copy.pixels);
                #[cfg(feature = "profile")]
                crate::profile::count(|w| {
                    w.video_slices += 1;
                    for (n, hits) in w.sprite_rows.iter_mut().zip(pass.rows) {
                        *n += hits;
                    }
                });
                return true;
            }
        }
        video.finish(gfx);
        false
    }
}

impl Worker {
    fn new() -> Option<Self> {
        let (send, work) = sync_channel::<Box<Pass>>(1);
        let (finished, done) = sync_channel(1);
        let thread = Builder::new()
            .name("mvs-video".into())
            .spawn(move || {
                while let Ok(mut pass) = work.recv() {
                    pass.video.pixels.resize(pass.gfx.width * 224, 0);
                    pass.video.pixels.fill(pass.clear);
                    pass.video.finish(&pass.gfx);
                    #[cfg(feature = "profile")]
                    crate::profile::count(|w| {
                        pass.rows = std::mem::take(&mut w.sprite_rows);
                        w.video_slices = 0;
                    });
                    if finished.send(pass).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            send: Some(send),
            done,
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.send.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speculative_pixels_and_following_chain_match_live_rendering() {
        let blank = vec![0; 0x20000];
        // Only the board font draws tile 1.
        let mut board = blank.clone();
        board[32..64].fill(0xff);
        let mut planes = vec![vec![255; 128]; 2];
        for plane in &mut planes {
            plane[64..].fill(0);
        }
        let gfx = Graphics::new(320, blank.clone(), board.clone(), planes);
        let other = Graphics::new(320, blank, board.clone(), vec![vec![0; 64]; 2]);
        let mut alternate = gfx.clone();
        alternate.alternate_text = true;
        let mut font = gfx.clone();
        font.text[0] = Arc::new(fixed::Fixed::new(board));
        let mut renderer = Renderer::default();
        let mut live = Video::new(320);
        let mut serial = Video::new(320);
        for change in 0..13 {
            let current = match change {
                9 => &other,
                10 => &alternate,
                11 => &font,
                _ => &gfx,
            };
            for video in [&mut live, &mut serial] {
                video.vram[0x8200] = (496 << 7) | 1;
                video.vram[0x8000] = 0x0fff;
                video.vram[0x8400] = 0;
                video.select(0);
                video.vram[1] = 4;
                video.vram[0x7000 + 10 * 32 + 7] = 1;
                video.board_text = false;
                video.animation = 0;
                video.paint(30, 0x80);
                video.begin_frame(&gfx);
            }
            renderer.schedule(0, &live);
            renderer.start(&live, &gfx);
            assert!(renderer.busy);
            for video in [&mut live, &mut serial] {
                match change {
                    1 => video.vram[0x8400] = 16 << 7,
                    2 => video.paint(30, 0xff),
                    3 => {
                        video.raster(&gfx, 45 * LINE);
                        video.paint(30, 0xff);
                    }
                    4 => video.board_text = true,
                    5 => video.set_empty_slot(true),
                    6 => video.select(1),
                    7 => video.animation = 1,
                    8 => video.sprites.banks = 0,
                    // A rewrite that settles on the same values is harmless.
                    12 => {
                        video.vram[0x8400] = 16 << 7;
                        video.vram[0x8400] = 0;
                    }
                    _ => (),
                }
            }
            let adopted = renderer.finish(&mut live, current);
            serial.finish(current);
            assert_eq!(adopted, matches!(change, 0 | 12), "change {change}");
            assert!(live.pixels == serial.pixels, "change {change}");
            for video in [&mut live, &mut serial] {
                video.set_empty_slot(false);
                video.vram[0x8200] = 64;
                video.begin_frame(&gfx);
                video.finish(&gfx);
            }
            assert!(live.pixels == serial.pixels);
        }
    }

    #[test]
    fn late_updates_suspend_speculation_until_enough_quiet_frames_pass() {
        // Each late frame costs three quiet ones, up to a cap of twelve.
        for (late, quiet) in [(0, 0), (1, 1), (2, 4), (3, 7), (4, 10), (9, 10)] {
            let gfx = Graphics::new(
                320,
                vec![0; 0x20000],
                vec![0; 0x20000],
                vec![vec![0; 64]; 2],
            );
            let mut renderer = Renderer::default();
            let mut video = Video::new(320);
            video.last_change = 80 * LINE;
            for _ in 0..late {
                renderer.finish(&mut video, &gfx);
            }
            video.last_change -= 1;
            for _ in 0..quiet {
                renderer.schedule(0, &video);
                assert_eq!(renderer.due, u64::MAX, "{late} late frames");
                renderer.finish(&mut video, &gfx);
            }
            renderer.schedule(0, &video);
            assert_eq!(renderer.due, 80 * LINE, "{late} late frames");
        }
    }

    #[test]
    fn line_mode_empty_slots_and_partial_frames_never_speculate() {
        let gfx = Graphics::new(
            320,
            vec![0; 0x20000],
            vec![0; 0x20000],
            vec![vec![0; 64]; 2],
        );
        let mut renderer = Renderer::default();
        let mut video = Video::new(320);
        video.line_by_line = true;
        renderer.schedule(0, &video);
        assert_eq!(renderer.due, u64::MAX);
        video.line_by_line = false;
        video.set_empty_slot(true);
        renderer.schedule(0, &video);
        assert_eq!(renderer.due, u64::MAX);
        renderer.start(&video, &gfx);
        assert!(!renderer.running());
        video.set_empty_slot(false);
        video.first = 17;
        renderer.start(&video, &gfx);
        assert!(!renderer.running());
    }

    #[test]
    fn a_lost_worker_falls_back_to_live_rendering() {
        let gfx = Graphics::new(
            320,
            vec![0; 0x20000],
            vec![0; 0x20000],
            vec![vec![255; 64]; 2],
        );
        let mut renderer = Renderer::default();
        for lost_before_send in [true, false] {
            let (send, work) = sync_channel(1);
            let (finished, done) = sync_channel(1);
            drop(finished);
            let work = (!lost_before_send).then_some(work);
            renderer.worker = Some(Worker {
                send: Some(send),
                done,
                thread: None,
            });
            let mut live = Video::new(320);
            let mut serial = Video::new(320);
            for video in [&mut live, &mut serial] {
                video.vram[0x8200] = (496 << 7) | 1;
                video.vram[0x8000] = 0x0fff;
                video.paint(30, 0x80);
                video.begin_frame(&gfx);
            }
            renderer.start(&live, &gfx);
            assert_eq!(renderer.running(), !lost_before_send);
            assert!(!renderer.finish(&mut live, &gfx));
            serial.finish(&gfx);
            assert!(live.pixels == serial.pixels);
            assert!(serial.pixels[0] != serial.pixels[16]);
            drop(work);
        }
    }
}
