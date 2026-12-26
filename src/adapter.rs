//! MVS adapter for both hosts. FBNeo 88e7f4a5: retro_input.cpp (Classic),
//! joyprocess.h (SOCD 3), libretro.cpp (AV, startup reallocation), neo_run.cpp.

mod controls;
#[cfg(test)]
mod parity;
mod snapshot;

use crate::mvs::{Boot, Card, Inputs, Panel, ProgramBus};
use crate::{
    catalog,
    media::{self, Archive},
};
use retroflux_sdk::{
    AvInfo, Content, Control, CoreError, CoreInfo, CoreOption, Device, Emulator, Firmware,
    FirmwareRequirement, FrameContext, Geometry, InputDescriptor, Step,
};
use std::time::SystemTime;

const BIOS: &str = "neogeo.zip";
const PANEL: &str = "retroflux_ng_panel";
const CARD: &str = "retroflux_ng_card";
const SYSTEM: &str = "retroflux_ng_bios";
const CLOCK: &str = "retroflux_ng_clock";

/// Native MVS emulator and the implementation behind the libretro export.
pub struct Core {
    board: Box<Boot>,
    sticks: [Stick; 4],
    cartridge: bool,
    skip_image: bool,
    verification: bool,
    reset_error: Option<String>,
}

impl Core {
    fn load_zip(
        game: &[u8],
        bios: Option<&[u8]>,
        verification: bool,
        system: u8,
    ) -> Result<Self, CoreError> {
        if let Some(slots) = media::slot_archives(game)? {
            let bios = bios.ok_or("MVS requires neogeo.zip")?;
            let media = slots
                .enumerate()
                .map(|(index, bytes)| {
                    bytes?
                        .map(|zip| {
                            ProgramBus::load_with_bios(&zip, bios, system)
                                .map_err(|e| format!("MVS slot {}: {e}", index + 1))
                        })
                        .transpose()
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Self::start_board(Boot::verification_slots(media)?, verification, true);
        }
        let mut archive = Archive::open(game)?;
        let set = catalog::identify(archive.members())
            .map_err(|_| "unsupported or incomplete MVS cartridge")?;
        let bios = bios.ok_or("MVS requires neogeo.zip")?;
        let program = ProgramBus::load_cartridge(&mut archive, set, bios, system)?;
        Self::start(program, verification, true)
    }

    /// The previous frame's contacts, with directions filtered again from
    /// an empty history.
    fn held_after_reset(&mut self) -> Inputs {
        let mut input = self.board.input();
        self.sticks.iter_mut().for_each(Stick::forget);
        // The trackball panel doesn't wire either stick's directions.
        if self.board.panel() != Panel::Trackball {
            let players = input.players.iter_mut().chain(&mut input.extra_players);
            for (player, stick) in players.zip(&mut self.sticks) {
                *player = stick.filter(stick.contacts);
            }
        }
        input
    }

    fn check_reset(&self) -> Result<(), CoreError> {
        if let Some(error) = &self.reset_error {
            return Err(format!("board reset failed: {error}").into());
        }
        Ok(())
    }

    fn start(program: ProgramBus, verification: bool, cartridge: bool) -> Result<Self, CoreError> {
        Self::start_board(Boot::verification(program), verification, cartridge)
    }

    fn start_board(
        mut board: Boot,
        verification: bool,
        cartridge: bool,
    ) -> Result<Self, CoreError> {
        if !verification {
            // Sample host UTC once, never in the machine's execution loop.
            board.set_utc(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)?
                    .as_secs(),
            )?;
        }
        Ok(Self {
            board: Box::new(board),
            sticks: Default::default(),
            cartridge,
            skip_image: cartridge,
            verification,
            reset_error: None,
        })
    }
}

impl Emulator for Core {
    const INFO: CoreInfo = CoreInfo {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        extensions: &["zip"],
        supports_no_content: true,
    };
    const STATE_BYTES: usize = snapshot::SIZE;
    const ATOMIC_RESTORE: bool = true;

    fn state_bytes(&self) -> usize {
        Self::STATE_BYTES + self.board.extra_state()
    }

    fn serialize(&self, bytes: &mut [u8]) -> Result<(), CoreError> {
        self.check_reset()?;
        self.save(bytes)
    }

    fn unserialize(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.restore(bytes)?;
        self.reset_error = None;
        Ok(())
    }

    const SAVE_RAM_BYTES: usize = 65536;
    // Any repacked neogeo.zip will do. Each chip is checked by size and CRC.
    const FIRMWARE: &'static [FirmwareRequirement] = &[FirmwareRequirement {
        name: BIOS,
        size: media::MAX_FIRMWARE,
        required: false,
    }];
    const FIRMWARE_ARCHIVES: &'static [&'static str] = &[BIOS];
    const FIRMWARE_BESIDE_CONTENT: bool = true;
    const OPTIONS: &'static [CoreOption] = &[
        CoreOption {
            key: CLOCK,
            description: "MVS clock at power-on (reload required)",
            default: "utc",
            values: &["utc", "verification"],
        },
        CoreOption {
            key: CARD,
            description: "MVS memory card (changes save size, reload required)",
            default: "disabled",
            values: &[
                "disabled",
                "normal",
                "normal-protected",
                "1mbit",
                "1mbit-protected",
            ],
        },
        CoreOption {
            key: PANEL,
            description: "MVS controller wiring (gambling changes save size, reload required)",
            default: "auto",
            values: &[
                "auto",
                "standard",
                "paddle",
                "trackball",
                "four-player",
                "mahjong",
                "gambling",
                "neotap",
                "ftc1b",
            ],
        },
        CoreOption {
            key: SYSTEM,
            description: "MVS BIOS (reload required)",
            default: catalog::BIOS_NAMES[0],
            values: &catalog::BIOS_NAMES,
        },
    ];
    const STARTUP_ONLY_OPTIONS: &'static [&'static str] = &[CLOCK, CARD, PANEL, SYSTEM];
    const INPUT_DESCRIPTORS: &'static [InputDescriptor] = &descriptors();

    fn load(content: Content<'_>) -> Result<Self, CoreError> {
        match content {
            Content::None => Self::start(ProgramBus::self_test(), false, false),
            Content::Bytes(game) => Self::load_zip(game, None, false, 0),
        }
    }

    fn load_with_firmware(
        content: Content<'_>,
        options: &[(&str, &str)],
        firmware: Firmware<'_>,
    ) -> Result<Self, CoreError> {
        let verification = options.contains(&(CLOCK, "verification"));
        let card = match options
            .iter()
            .find(|(key, _)| *key == CARD)
            .map(|(_, value)| *value)
        {
            None | Some("disabled") => Card::Absent,
            Some("normal") => Card::Normal,
            Some("normal-protected") => Card::NormalProtected,
            Some("1mbit") => Card::Wide,
            Some("1mbit-protected") => Card::WideProtected,
            _ => return Err("invalid MVS memory card option".into()),
        };
        let system =
            options
                .iter()
                .find(|(key, _)| *key == SYSTEM)
                .map_or(Ok(0), |(_, value)| {
                    catalog::BIOS_NAMES
                        .iter()
                        .position(|name| name == value)
                        .ok_or("invalid MVS BIOS option")
                })?;
        let mut core = match content {
            Content::None => Self::start(ProgramBus::self_test(), verification, false),
            Content::Bytes(game) => {
                Self::load_zip(game, firmware.get(BIOS), verification, system as u8)
            }
        }?;
        let panel = match options
            .iter()
            .find(|(key, _)| *key == PANEL)
            .map(|(_, value)| *value)
        {
            None | Some("auto") => core.board.own_panel(),
            Some("standard") => Panel::Standard,
            Some("paddle") => Panel::Paddle,
            Some("trackball") => Panel::Trackball,
            Some("four-player") => Panel::FourPlayer,
            Some("mahjong") => Panel::Mahjong,
            Some("gambling") => Panel::Gambling,
            Some("neotap") => Panel::NeoTap,
            Some("ftc1b") => Panel::Ftc1b,
            _ => return Err("invalid MVS controller panel".into()),
        };
        core.board.set_panel(panel);
        core.board.mount_card(card);
        Ok(core)
    }

    fn save_ram_bytes(&self) -> usize {
        self.board.storage_bytes()
    }

    fn av_info(&self) -> AvInfo {
        let fps = 59.18;
        AvInfo {
            geometry: Geometry {
                width: self.board.screen().0 as u32,
                height: 224,
                aspect_ratio: Some(4.0 / 3.0),
            },
            frames_per_second: fps,
            sample_rate_hz: fps * 811.0,
        }
    }

    fn system_ram(&self) -> &[u8] {
        self.board.system_ram()
    }

    fn run_frame(&mut self, frame: &mut FrameContext<'_>) -> Result<Step, CoreError> {
        self.check_reset()?;
        let board = &mut self.board;
        let input = controls::sample(board.panel(), &mut self.sticks, |port, control| {
            frame.input(port, control)
        });
        frame.copy_save_ram_into(board.backup())?;
        if board.advance(input)?.watchdog_reset {
            // NeoFrame has already sampled this interval's inputs.
            self.sticks.iter_mut().for_each(Stick::forget);
        }
        frame.copy_save_ram_from(board.backup())?;
        frame.write_audio_pairs(board.audio())?;

        // Reallocation suppresses one image but not the matching PCM block.
        if !std::mem::take(&mut self.skip_image) {
            let (width, pixels) = board.screen();
            frame.present_xrgb8888(pixels, width as u32, 224, width)?;
        }
        Ok(Step::Continue)
    }

    fn reset(&mut self) {
        // FBNeo 88e7f4a5 retro_reset calls ForceFrameStep with drawing disabled
        // and no host callbacks. The SDK reset hook cannot return an error.
        self.board.reset();
        let held = self.held_after_reset();
        self.reset_error = self.board.advance(held).err();
        self.skip_image = self.cartridge;
    }
}

const fn pad(id: u32) -> Control {
    Control {
        device: Device::Joypad,
        index: 0,
        id,
    }
}

const fn descriptors() -> [InputDescriptor; 20] {
    let names = [
        "B", "Y", "Coin", "Start", "Up", "Down", "Left", "Right", "A", "X",
    ];
    let mut result = [InputDescriptor {
        port: 0,
        control: pad(0),
        description: "",
    }; 20];
    let mut i = 0;
    while i < result.len() {
        result[i] = InputDescriptor {
            port: (i / names.len()) as u32,
            control: pad((i % names.len()) as u32),
            description: names[i % names.len()],
        };
        i += 1;
    }
    result
}

#[derive(Clone, Copy, Default)]
struct Stick {
    last_single: u8,
    previous: u8,
    // Unfiltered. Host state like the frontend's own input, so not in snapshots.
    contacts: u8,
}

impl Stick {
    /// Drop the direction history but not what the player is holding.
    fn forget(&mut self) {
        *self = Self {
            contacts: self.contacts,
            ..Self::default()
        };
    }

    fn filter(&mut self, mut raw: u8) -> u8 {
        self.contacts = raw;
        for axis in [3, 12] {
            let direction = raw & axis;
            if direction == axis {
                raw &= !(self.last_single & axis);
            } else if direction != 0 {
                self.last_single = (self.last_single & !axis) | direction;
            }
            // Insert a neutral axis when reversing without releasing first.
            if (raw | self.previous) & axis == axis {
                raw &= !axis;
            }
        }
        self.previous = raw;
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::tests::{cartridge, firmware},
        media::tests::named_fixture,
    };

    #[test]
    fn cartridge_reset_rearms_the_skipped_presentation_and_preserves_it_in_state() {
        let mut core = Core::start(ProgramBus::self_test(), true, true).unwrap();
        core.board.advance(Inputs::default()).unwrap();
        core.skip_image = false;
        core.reset();
        assert!(core.skip_image);
        let mut checkpoint = vec![0; Core::STATE_BYTES];
        core.serialize(&mut checkpoint).unwrap();
        core.skip_image = false;
        core.unserialize(&checkpoint).unwrap();
        assert!(core.skip_image);
    }

    // Copy P1 to work RAM and strobe the watchdog.
    const PROGRAM: [u16; 10] = [
        0x1039, 0x0030, 0, 0x13c0, 0x0010, 1, 0x13c0, 0x0030, 1, 0x60ec,
    ];

    #[test]
    fn a_loaded_cartridge_runs_at_its_native_width_after_one_hidden_image() {
        let game = cartridge("puzzledp");
        assert!(Core::load_zip(&game, None, true, 0).is_err());
        let system = firmware(0, &PROGRAM);
        let mut core = Core::load_zip(&game, Some(&system), true, 0).unwrap();
        assert_eq!(core.board.set(), "puzzledp");
        assert!(core.cartridge && core.skip_image);
        assert_eq!(core.av_info().geometry.width, 304);
        core.board.advance(Inputs::default()).unwrap();
        assert_eq!(core.system_ram()[0], 0xff);

        // A snapshot belongs to the BIOS that produced it.
        let mut saved = vec![0; Core::STATE_BYTES];
        core.serialize(&mut saved).unwrap();
        let mut same = Core::load_zip(&game, Some(&system), true, 0).unwrap();
        same.unserialize(&saved).unwrap();
        let mut copy = vec![0; Core::STATE_BYTES];
        same.serialize(&mut copy).unwrap();
        assert!(copy == saved);
        let mut other = Core::load_zip(&game, Some(&firmware(1, &PROGRAM)), true, 1).unwrap();
        assert!(other.unserialize(&saved).is_err());
    }

    // FBNeo 88e7f4a5 retro_reset does not poll the host again: the hidden
    // frame reads the contacts of the last visible one.
    #[test]
    fn the_hidden_reset_frame_still_sees_the_held_contacts() {
        let system = firmware(0, &PROGRAM);
        let mut core = Core::load_zip(&cartridge("puzzledp"), Some(&system), true, 0).unwrap();
        let held = Inputs {
            players: [core.sticks[0].filter(0x11), 0],
            ..Inputs::default()
        };
        core.board.advance(held).unwrap();
        core.reset();
        assert_eq!(core.system_ram()[0], !0x11);
    }

    #[test]
    fn a_reset_forgets_which_opposing_direction_came_first() {
        let system = firmware(0, &PROGRAM);
        let mut core = Core::load_zip(&cartridge("puzzledp"), Some(&system), true, 0).unwrap();
        let sequence = [1, 3, 3].map(|raw| core.sticks[0].filter(raw));
        assert_eq!(sequence, [1, 0, 2]);
        let held = Inputs {
            players: [sequence[2], 0],
            ..Inputs::default()
        };
        core.board.advance(held).unwrap();
        assert_eq!(core.system_ram()[0], !2);
        core.reset();
        assert_eq!(core.system_ram()[0], !0);
    }

    #[test]
    fn a_slot_container_loads_each_cartridge_on_one_full_width_board() {
        let game = cartridge("puzzledp");
        let system = firmware(0, &PROGRAM);
        let rack = named_fixture([("slot1.zip", game.as_slice()), ("slot3.zip", &game)]);
        let mut core = Core::load_zip(&rack, Some(&system), true, 0).unwrap();
        assert_eq!(core.av_info().geometry.width, 320);
        core.board.advance(Inputs::default()).unwrap();
        assert_eq!(core.system_ram()[0], 0xff);
        let mut saved = vec![0; Core::STATE_BYTES];
        core.serialize(&mut saved).unwrap();
        let mut fresh = Core::load_zip(&rack, Some(&system), true, 0).unwrap();
        fresh.unserialize(&saved).unwrap();
        let mut copy = vec![0; Core::STATE_BYTES];
        fresh.serialize(&mut copy).unwrap();
        assert!(copy == saved);
        // The same cartridge alone is a different machine.
        let mut single = Core::load_zip(&game, Some(&system), true, 0).unwrap();
        assert!(single.unserialize(&saved).is_err());

        assert!(Core::load_zip(&rack, None, true, 0).is_err());
        let bad = named_fixture([("slot1.zip", game.as_slice()), ("slot2.zip", b"no zip")]);
        let error = Core::load_zip(&bad, Some(&system), true, 0).err().unwrap();
        assert!(error.to_string().starts_with("MVS slot 2: "), "{error}");
    }

    #[test]
    fn both_ports_expose_only_the_mvs_controls() {
        let descriptors = Core::INPUT_DESCRIPTORS;
        assert_eq!(descriptors.len(), 20);
        for port in 0..2 {
            for id in 0..10 {
                let descriptor = &descriptors[port * 10 + id];
                assert_eq!(descriptor.port, port as u32);
                assert_eq!(descriptor.control, pad(id as u32));
            }
        }
    }

    #[test]
    fn opposing_directions_resolve_per_axis_without_releasing_buttons() {
        let mut stick = Stick::default();
        let sequence = [0x15, 0x1d, 0x1d, 0x1a, 0x1a, 0x10];
        assert_eq!(
            sequence.map(|raw| stick.filter(raw)),
            [0x15, 0x11, 0x19, 0x18, 0x1a, 0x10]
        );
    }
}
