//! Run the sound board concurrently with the display interval. Until
//! the next bus interaction the Z80 and YM have no shared mutable state
//! with the 68000. At the first interaction, discard the independent
//! result and resume from the exact (possibly overshot) sound checkpoint.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::{Builder, JoinHandle};

use super::Sound;

pub(super) struct SoundLane {
    board: Box<Sound>,
    worker: Option<Output>,
    pending: bool,
    // Scheduling hint only: predict the last pre-display interaction.
    touched: bool,
    start: Start,
}

#[derive(Clone, Copy, PartialEq)]
enum Start {
    Frame,
    LineZero,
    Display,
}

impl SoundLane {
    pub(super) fn new(board: Sound) -> Self {
        Self {
            board: Box::new(board),
            worker: Output::new(),
            pending: false,
            touched: false,
            start: Start::Frame,
        }
    }

    pub(super) fn start_frame(&mut self, end: u64) {
        self.touched = false;
        if self.start == Start::Frame {
            self.begin(end);
        }
    }

    pub(super) fn after_blank(&mut self, end: u64) {
        let wait = self.start == Start::Display;
        self.start = if std::mem::take(&mut self.touched) {
            Start::LineZero
        } else {
            Start::Frame
        };
        if !wait && !self.pending {
            self.begin(end);
        }
    }

    pub(super) fn at_display(&mut self, end: u64) {
        if self.touched {
            self.start = Start::Display;
        }
        if !self.pending {
            self.begin(end);
        }
    }

    fn begin(&mut self, end: u64) {
        debug_assert!(!self.pending);
        // Clone only mutable state. Shared ROMs and waveform tables stay
        // available to the serial path even if the worker exits mid-job.
        if let Some(worker) = &self.worker {
            self.pending = worker
                .send
                .as_ref()
                .unwrap()
                .send((self.board.clone(), end))
                .is_ok();
            if !self.pending {
                self.worker = None;
            }
        }
    }

    pub(super) fn access(&mut self) -> &mut Sound {
        self.touched = true;
        // A mapping change can move ROMs to another slot. Join first so
        // that the board owns their buffers exclusively again.
        if let Some(_job) = self.receive() {
            #[cfg(feature = "profile")]
            crate::profile::count(|w| {
                w.discarded_sound += 1;
                w.discarded_steps += _job.work.dispatch;
            });
        }
        &mut self.board
    }

    fn receive(&mut self) -> Option<Completed> {
        if !std::mem::take(&mut self.pending) {
            return None;
        }
        let result = self.worker.as_ref()?.done.recv().ok();
        if result.is_none() {
            self.worker = None;
        }
        result
    }

    pub(super) fn finish(&mut self, end: u64) {
        if let Some(job) = self.receive() {
            #[cfg(feature = "profile")]
            crate::profile::commit_sound(job.work);
            self.board = job.board;
        } else {
            self.board.finish(end);
        }
    }

    pub(super) fn ready(&self) -> &Sound {
        assert!(!self.pending);
        &self.board
    }
}

struct Completed {
    board: Box<Sound>,
    #[cfg(feature = "profile")]
    work: crate::profile::SoundWork,
}

struct Output {
    send: Option<SyncSender<(Box<Sound>, u64)>>,
    done: Receiver<Completed>,
    thread: Option<JoinHandle<()>>,
}

// This is the only profile_window symbol in the worker sampling build.
// Keep a frame on the stack through finish, excluding queue waits and pre-roll.
#[cfg(feature = "sample-sound")]
#[inline(never)]
fn profile_window(sound: &mut Sound, end: u64) {
    sound.finish(end);
    std::hint::black_box(sound);
}

impl Output {
    fn new() -> Option<Self> {
        let (send, work) = sync_channel::<(Box<Sound>, u64)>(1);
        let (finished, done) = sync_channel(1);
        let thread = Builder::new()
            .name("mvs-sound".into())
            .spawn(move || {
                while let Ok((mut sound, end)) = work.recv() {
                    #[cfg(feature = "sample-sound")]
                    if crate::SAMPLE_SOUND.load(std::sync::atomic::Ordering::Acquire) {
                        profile_window(&mut sound, end);
                    } else {
                        sound.finish(end);
                    }
                    #[cfg(not(feature = "sample-sound"))]
                    sound.finish(end);
                    let job = Completed {
                        board: sound,
                        #[cfg(feature = "profile")]
                        work: crate::profile::take_sound(),
                    };
                    if finished.send(job).is_err() {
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

impl Drop for Output {
    fn drop(&mut self) {
        // Close the queue and join before the libretro host unloads the core.
        drop(self.send.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvs::video::FRAME;
    use retroflux_state::Writer;

    fn board() -> Sound {
        // Program ADPCM-A, start timer A and echo commands from the latch.
        let mut rom = Vec::new();
        for (port, reg, value) in [
            (6, 1, 63),
            (6, 8, 0xdf),
            (6, 0x20, 0xff),
            (6, 0, 1),
            (4, 0x24, 255),
            (4, 0x25, 3),
            (4, 0x27, 1),
        ] {
            rom.extend([0x3e, reg, 0xd3, port, 0x3e, value, 0xd3, port + 1]);
        }
        rom.extend([0xdb, 0, 0xd3, 12, 0x18, 0xfa]);
        let mut sound = Sound::with_sample_roms(rom, vec![0x77; 65536], Some(vec![0xff; 256]));
        sound.mount_sm1(vec![0x76]);
        sound
    }

    fn state(sound: &Sound) -> Vec<u8> {
        let mut bytes = vec![0; 65536];
        sound.save(&mut Writer::new(&mut bytes)).unwrap();
        bytes
    }

    #[test]
    fn a_disconnected_worker_keeps_the_original_roms_and_finishes_serially() {
        for accept_job in [false, true] {
            let (send, work) = sync_channel(1);
            let (_, done) = sync_channel(1);
            let thread = if accept_job {
                Some(std::thread::spawn(move || {
                    drop(work.recv());
                }))
            } else {
                drop(work);
                None
            };
            let mut lane = SoundLane {
                board: Box::new(board()),
                worker: Some(Output {
                    send: Some(send),
                    done,
                    thread,
                }),
                pending: false,
                touched: false,
                start: Start::Frame,
            };
            lane.begin(FRAME);
            lane.finish(FRAME);
            assert!(lane.worker.is_none());
            let mut serial = board();
            serial.finish(FRAME);
            assert_eq!(lane.ready().audio(), serial.audio());
            assert!(state(lane.ready()) == state(&serial));
        }
    }

    #[cfg(feature = "profile")]
    #[test]
    fn only_committed_sound_counts_toward_guest_work() {
        use crate::profile::take_mvs;
        use std::collections::BTreeMap;

        let mut lane = SoundLane::new(board());
        let mut serial = board();
        let worker = lane.worker.is_some();
        drop(take_mvs());
        for frame in 0..3 {
            let end = (frame + 1) * FRAME;
            let start = end - FRAME + 1200;
            lane.access().sync(start);
            lane.begin(end);
            if frame == 1 {
                lane.access().sync(start + 300);
            }
            lane.finish(end);
            let mut counts: BTreeMap<_, _> = take_mvs().collect();
            let discarded = worker && frame == 1;
            assert_eq!(counts.remove("sound.discarded"), Some(u64::from(discarded)));
            assert_eq!(
                counts.remove("sound.discarded_steps").unwrap() > 0,
                discarded
            );
            assert!(counts["z80.dispatch"] > 0 && counts["audio.samples"] > 0);

            serial.sync(start);
            if frame == 1 {
                serial.sync(start + 300);
            }
            serial.finish(end);
            let expected: BTreeMap<_, _> = take_mvs()
                .filter(|(key, _)| !key.starts_with("sound.discarded"))
                .collect();
            assert_eq!(counts, expected);
            assert!(take_mvs().all(|(_, n)| n == 0));
        }
    }

    #[test]
    fn changing_command_phases_match_serial_sound_across_restarts() {
        let mut lane = SoundLane::new(board());
        let mut serial = board();
        for (frame, mask) in [0, 1, 1, 3, 2, 2, 0, 7, 4, 0].into_iter().enumerate() {
            let start = frame as u64 * FRAME;
            let end = start + FRAME;
            lane.start_frame(end);
            for (phase, offset) in [(1, 1200), (2, 16000), (4, 64000)] {
                if mask & phase != 0 {
                    let value = frame as u8 + phase;
                    lane.access().command(start + offset, value);
                    serial.command(start + offset, value);
                }
                match phase {
                    1 => lane.after_blank(end),
                    2 => lane.at_display(end),
                    _ => {}
                }
            }
            serial.finish(end);
            lane.finish(end);
            assert_eq!(lane.ready().audio(), serial.audio());
            assert!(state(lane.ready()) == state(&serial), "frame {frame}");
        }
    }

    #[test]
    fn complete_and_interrupted_intervals_match_serial_sound_and_continuation() {
        let mut lane = SoundLane::new(board());
        let mut serial = board();
        for frame in 0..8 {
            let end = (frame + 1) * FRAME;
            let at = end - FRAME / 2;
            if frame == 6 {
                // Hosts that cannot spawn a worker execute the same path.
                lane.worker = None;
            }
            lane.begin(end);
            if frame == 1 || frame == 6 {
                for sound in [lane.access(), &mut serial] {
                    sound.command(at, 0x4a);
                    assert_eq!(sound.reply(at + 512), 0x4a);
                }
            } else if frame == 3 || frame == 4 {
                // A ROM strobe does not sync, unlike the latch. Restoring
                // to the strobe time instead of the checkpoint is incorrect.
                lane.access().select_board_rom(frame == 3);
                serial.select_board_rom(frame == 3);
            } else if frame == 5 {
                lane.access().ram_head()[0] = 42;
                serial.ram_head()[0] = 42;
            }
            serial.finish(end);
            lane.finish(end);
            assert_eq!(lane.ready().audio(), serial.audio());
            assert_eq!(lane.ready().position(), serial.position());
            assert!(state(lane.ready()) == state(&serial), "frame {frame}");
        }
    }
}
