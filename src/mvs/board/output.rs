//! Run the sound board concurrently with the display interval. Until
//! the next bus interaction the Z80 and YM have no shared mutable state
//! with the 68000. At the first interaction, discard the independent
//! result and resume from the exact (possibly overshot) sound checkpoint.

use retroflux_worker::{Mode, Worker};

use super::Sound;

pub(super) struct SoundLane {
    board: Box<Sound>,
    worker: Option<Worker<Job>>,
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
            worker: Some(Worker::new("mvs-sound", Mode::Thread, Job::run)),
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
        if !wait && !self.pending() {
            self.begin(end);
        }
    }

    pub(super) fn at_display(&mut self, end: u64) {
        if self.touched {
            self.start = Start::Display;
        }
        if !self.pending() {
            self.begin(end);
        }
    }

    fn pending(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.pending() != 0)
    }

    fn begin(&mut self, end: u64) {
        debug_assert!(!self.pending());
        // Inline speculation would duplicate work on an intervening access
        // and mix speculative counters into the emulation thread's profile.
        let Some(worker) = self.worker.as_mut().filter(|w| w.threaded()) else {
            return;
        };
        let job = Job {
            board: self.board.clone(),
            end,
            #[cfg(feature = "profile")]
            work: crate::profile::SoundWork::default(),
        };
        if worker.submit(job).is_err() {
            self.worker = None;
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

    fn receive(&mut self) -> Option<Job> {
        let worker = self.worker.as_mut()?;
        if worker.pending() == 0 {
            return None;
        }
        let job = worker.receive().ok();
        if job.is_none() {
            self.worker = None;
        }
        job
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
        assert!(!self.pending());
        &self.board
    }
}

struct Job {
    board: Box<Sound>,
    end: u64,
    #[cfg(feature = "profile")]
    work: crate::profile::SoundWork,
}

impl Job {
    fn run(&mut self) {
        #[cfg(feature = "sample-sound")]
        if crate::SAMPLE_SOUND.load(std::sync::atomic::Ordering::Acquire) {
            profile_window(&mut self.board, self.end);
        } else {
            self.board.finish(self.end);
        }
        #[cfg(not(feature = "sample-sound"))]
        self.board.finish(self.end);
        #[cfg(feature = "profile")]
        {
            self.work = crate::profile::take_sound();
        }
    }
}

// This is the only profile_window symbol in the worker sampling build.
// Keep a frame on the stack through finish, excluding queue waits and pre-roll.
#[cfg(feature = "sample-sound")]
#[inline(never)]
fn profile_window(sound: &mut Sound, end: u64) {
    sound.finish(end);
    std::hint::black_box(sound);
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
    fn unavailable_or_failed_worker_keeps_the_original_roms_and_finishes_serially() {
        for mode in [Mode::Inline, Mode::Thread] {
            let mut lane = SoundLane::new(board());
            lane.worker = Some(Worker::new("fault", mode, |job: &mut Job| {
                job.board.ram_head()[0] = 42;
                panic!("lost speculative sound");
            }));
            lane.begin(FRAME);
            assert_eq!(lane.pending(), mode == Mode::Thread);
            lane.finish(FRAME);
            assert_eq!(lane.worker.is_none(), mode == Mode::Thread);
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
        let worker = lane.worker.as_ref().is_some_and(Worker::threaded);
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
