//! Replay generated programs whose results came from the pinned FBNeo core.
//!
//! These cover hardware that recorded play doesn't reach. The fixtures hold
//! generated code and CRC-32 checksums, never ROM data. `mise run probe`
//! compares both cores directly and `tools/fbneo-probe` writes the fixtures.

use super::*;
use crate::catalog::tests::{cartridge_with, firmware_with};
use crate::media::tests::crc32;
use retroflux_test_host::TestHost;

/// The shipped adapter, except that it accepts a generated system ROM.
struct Generated(Core);

impl Emulator for Generated {
    const INFO: CoreInfo = Core::INFO;
    const STATE_BYTES: usize = Core::STATE_BYTES;
    const ATOMIC_RESTORE: bool = Core::ATOMIC_RESTORE;
    const SAVE_RAM_BYTES: usize = Core::SAVE_RAM_BYTES;
    const OPTIONS: &'static [CoreOption] = Core::OPTIONS;
    const STARTUP_ONLY_OPTIONS: &'static [&'static str] = Core::STARTUP_ONLY_OPTIONS;
    const FIRMWARE: &'static [FirmwareRequirement] = &[FirmwareRequirement {
        name: BIOS,
        size: 393_502,
        required: true,
    }];

    fn load(content: Content<'_>) -> Result<Self, CoreError> {
        Core::load(content).map(Self)
    }

    fn load_with_firmware(
        content: Content<'_>,
        options: &[(&str, &str)],
        firmware: Firmware<'_>,
    ) -> Result<Self, CoreError> {
        Core::load_with_firmware(content, options, firmware).map(Self)
    }

    fn save_ram_bytes(&self) -> usize {
        self.0.save_ram_bytes()
    }

    fn av_info(&self) -> AvInfo {
        self.0.av_info()
    }

    fn system_ram(&self) -> &[u8] {
        self.0.system_ram()
    }

    fn run_frame(&mut self, frame: &mut FrameContext<'_>) -> Result<Step, CoreError> {
        self.0.run_frame(frame)
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn serialize(&self, bytes: &mut [u8]) -> Result<(), CoreError> {
        self.0.serialize(bytes)
    }

    fn unserialize(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.0.unserialize(bytes)
    }
}

#[derive(Default)]
struct Case<'a> {
    game: &'a str,
    panel: &'a str,
    bios: &'a str,
    card: &'a str,
    reset: Option<usize>,
    chips: Vec<(&'a str, Vec<u8>)>,
    channels: Vec<&'a str>,
    /// One checksum per channel and frame. None is a hidden image.
    frames: Vec<Vec<Option<u32>>>,
}

impl<'a> Case<'a> {
    fn parse(text: &'a str) -> Self {
        let mut case = Self::default();
        let mut lines = text.lines().filter(|line| !line.starts_with('#'));
        for line in lines.by_ref() {
            let (key, value) = line.split_once(' ').unwrap();
            match key {
                "game" => case.game = value,
                "panel" => case.panel = value,
                "bios" => case.bios = value,
                "card" => case.card = value,
                "reset" => case.reset = Some(value.parse().unwrap()),
                "chip" => case.chips.push((value, Vec::new())),
                "frames" => {
                    case.channels = value.split(' ').collect();
                    break;
                }
                _ => {
                    let chip = &mut case.chips.last_mut().unwrap().1;
                    chip.resize(usize::from_str_radix(key, 16).unwrap(), 0);
                    let (digits, rest) = value.as_bytes().as_chunks::<2>();
                    assert!(rest.is_empty());
                    chip.extend(digits.iter().map(|pair| {
                        u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()
                    }));
                }
            }
        }
        case.frames = lines
            .map(|line| {
                line.split(' ')
                    .map(|sum| (sum != "-").then(|| u32::from_str_radix(sum, 16).unwrap()))
                    .collect()
            })
            .collect();
        assert!(!case.frames.is_empty());
        let complete = |sums: &Vec<_>| sums.len() == case.channels.len();
        assert!(case.frames.iter().all(complete), "a frame lacks a channel");
        case
    }

    fn chip(&self, name: &str) -> Option<&[u8]> {
        self.chips
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, bytes)| bytes.as_slice())
    }

    fn load(&self) -> TestHost<Generated> {
        let sound = self.chip("sound").unwrap();
        let game = cartridge_with(self.game, |index, last, size| match (index, last) {
            (0, _) => swapped(self.chip("cart").unwrap()),
            (_, true) => padded(sound, size),
            _ => noise(index as u32 + 1, size),
        });
        let index = catalog::BIOS_NAMES
            .iter()
            .position(|name| *name == self.bios)
            .unwrap();
        let system = firmware_with(
            index,
            [
                swapped(self.chip("bios").unwrap()),
                padded(self.chip("system_sound").unwrap_or(sound), 0x1fffc),
                noise(100, 0x1fff0),
            ],
        );
        TestHost::load_with_firmware(
            Content::Bytes(&game),
            &[
                (CLOCK, "verification"),
                (PANEL, self.panel),
                (CARD, self.card),
                (SYSTEM, self.bios),
            ],
            &[(BIOS, &system)],
        )
        .unwrap()
    }

    /// Run one frame and compare every recorded channel.
    fn step(&self, host: &mut TestHost<Generated>, frame: usize) {
        if self.reset == Some(frame) {
            host.reset().unwrap();
        }
        let shown = host.video.presentations();
        let heard = host.audio.samples().len();
        host.input.push(contacts(frame as u32, self.panel));
        host.run_frames(1).unwrap();
        for (channel, expected) in self.channels.iter().zip(&self.frames[frame]) {
            let actual = match *channel {
                "video" => (host.video.presentations() != shown)
                    .then(|| crc32(host.video.last_frame().unwrap().data)),
                "audio" => {
                    let pairs = host.audio.samples()[heard..].iter();
                    let bytes: Vec<_> = pairs
                        .flat_map(|s| [s.left.to_le_bytes(), s.right.to_le_bytes()])
                        .flatten()
                        .collect();
                    Some(crc32(&bytes))
                }
                "ram" => Some(crc32(host.session().system_ram())),
                other => panic!("unknown channel {other}"),
            };
            assert_eq!(
                actual, *expected,
                "{channel} differs from FBNeo at frame {frame}"
            );
        }
    }
}

fn swapped(words: &[u8]) -> Vec<u8> {
    let (pairs, rest) = words.as_chunks::<2>();
    assert!(rest.is_empty());
    pairs.iter().flat_map(|[high, low]| [*low, *high]).collect()
}

// The next functions repeat tools/fbneo-probe/media.py.

fn noise(seed: u32, size: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e3779b9) | 1;
    let block: [u8; 4096] = std::array::from_fn(|_| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x as u8
    });
    block.into_iter().cycle().take(size).collect()
}

fn padded(data: &[u8], size: usize) -> Vec<u8> {
    let mut chip = noise(50, size);
    chip[..data.len()].copy_from_slice(data);
    chip
}

fn hashed(value: u32) -> u32 {
    value.wrapping_mul(0x9e3779b1) >> 22
}

type Contacts = std::collections::HashMap<(u32, Control), i16>;

fn contacts(frame: u32, panel: &str) -> Contacts {
    let wired = match panel {
        "trackball" => 0x00c,
        "paddle" => 0x1ff,
        _ => 0x3ff,
    };
    let mut held = Contacts::new();
    for port in 0..4 {
        let buttons = hashed(frame * 8 + port + 1) & wired;
        for id in 0..10 {
            held.insert((port, pad(id)), (buttons >> id & 1) as i16);
        }
        if !matches!(panel, "gambling" | "trackball") {
            let select = hashed(0x10000 + frame * 8 + port) & 1;
            held.insert((port, pad(10)), select as i16);
        }
    }
    for port in 0..2 {
        for axis in 0..2 {
            let control = Control {
                device: Device::Mouse,
                index: 0,
                id: axis,
            };
            let steps = (hashed(frame * 8 + 5 + port * 2 + axis) >> 3) as i16 - 64;
            held.insert((port, control), steps);
        }
    }
    held
}

fn replay(text: &str) {
    let case = Case::parse(text);
    let mut host = case.load();
    for frame in 0..case.frames.len() {
        case.step(&mut host, frame);
    }
}

/// Continue in a new machine from battery RAM and a state saved near halfway.
fn replay_across_a_restore(text: &str) {
    let case = Case::parse(text);
    let middle = case.frames.len() / 2 - 1;
    // Held contacts belong to the host, so a new one needs a frame to poll them.
    assert_ne!(case.reset, Some(middle));
    let mut first = case.load();
    for frame in 0..middle {
        case.step(&mut first, frame);
    }
    let battery = first.save_ram().unwrap();
    let state = first.capture_state().unwrap();
    let mut second = case.load();
    second.restore_save_ram(&battery).unwrap();
    second.restore_state(&state).unwrap();
    for frame in middle..case.frames.len() {
        case.step(&mut second, frame);
    }
}

macro_rules! programs {
    ($($name:ident: $file:literal,)+) => {
        mod matches_fbneo {
            $(#[test]
            fn $name() {
                super::replay(include_str!(concat!("parity/", $file, ".txt")));
            })+
        }

        mod matches_fbneo_after_a_restore {
            $(#[test]
            fn $name() {
                super::replay_across_a_restore(include_str!(concat!("parity/", $file, ".txt")));
            })+
        }

        #[test]
        fn every_fixture_has_a_test() {
            let mut files: Vec<_> = std::fs::read_dir(
                concat!(env!("CARGO_MANIFEST_DIR"), "/src/adapter/parity"),
            )
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
            files.sort();
            let mut tested = vec![$(concat!($file, ".txt")),+];
            tested.sort_unstable();
            assert_eq!(files, tested);
        }
    };
}

programs! {
    sound_registers_timers_and_samples: "sound",
    calendar_commands_and_rollovers: "calendar",
    sprites_text_and_raster_interrupts: "video",
    full_width_boards: "widths",
    memory_map_reads_and_writes: "bus",
    region_boundaries_at_odd_addresses: "edges",
    memory_card_reads_and_writes: "card",
    m68k_data_operations: "arithmetic",
    m68k_exceptions_and_privilege: "system",
    z80_data_operations: "z80",
    z80_interrupts_and_block_io: "interrupts",
    host_reset_with_contacts_held: "reset",
    watchdog_reset: "watchdog",
    another_bios_position: "firmware",
    standard_panel: "panel-standard",
    paddle_panel: "panel-paddle",
    trackball_panel: "panel-trackball",
    mahjong_panel: "panel-mahjong",
    gambling_panel: "panel-gambling",
    ftc1b_panel: "panel-ftc1b",
    four_player_panel: "panel-four-player",
    neotap_panel: "panel-neotap",
}
