//! MVS, standard CPS-1 and Namco maze-board adapter for both hosts. FBNeo 88e7f4a5: retro_input.cpp (Classic),
//! joyprocess.h (SOCD 3), libretro.cpp (AV, startup reallocation), neo_run.cpp.

mod snapshot;

use crate::mvs::{Boot, Inputs, ProgramBus};
use crate::{catalog, cps, media::Archive, pac};
use retroflux_sdk::{
    AvInfo, Content, Control, CoreError, CoreInfo, CoreOption, Device, Emulator, Firmware,
    FirmwareRequirement, FrameContext, Geometry, InputDescriptor, Step,
};
use std::time::SystemTime;

const BIOS: &str = "neogeo.zip";
const CLOCK: &str = "retroflux_neo_clock";
enum Board {
    Mvs(Box<Boot>),
    Cps(Box<cps::Boot>),
    Pac(Box<pac::Boot>),
}

/// Native arcade emulator and the implementation behind the libretro export.
pub struct Core {
    board: Board,
    sticks: [Stick; 2],
    cartridge: bool,
    skip_image: bool,
    verification: bool,
    reset_error: Option<String>,
}

impl Core {
    fn load_zip(game: &[u8], bios: Option<&[u8]>, verification: bool) -> Result<Self, CoreError> {
        let mut archive = Archive::open(game)?;
        if let Some(program) = cps::ProgramBus::try_load(&mut archive)? {
            program.reset_fetch()?;
            return Ok(Self::from_cps(cps::Boot::new(program)));
        }
        if let Some(board) = pac::Boot::try_load(&mut archive)? {
            return Ok(Self::standalone(Board::Pac(Box::new(board))));
        }
        let set = catalog::identify(archive.members())
            .map_err(|_| "unsupported or incomplete arcade set")?;
        let bios = bios.ok_or("MVS requires neogeo.zip")?;
        let program = ProgramBus::load_cartridge(&mut archive, set, bios)?;
        Self::start(program, verification, true)
    }

    fn from_cps(board: cps::Boot) -> Self {
        Self::standalone(Board::Cps(Box::new(board)))
    }

    fn standalone(board: Board) -> Self {
        Self {
            board,
            sticks: Default::default(),
            cartridge: false,
            skip_image: true,
            verification: false,
            reset_error: None,
        }
    }

    fn check_reset(&self) -> Result<(), CoreError> {
        if let Some(error) = &self.reset_error {
            return Err(format!("board reset failed: {error}").into());
        }
        Ok(())
    }

    fn start(program: ProgramBus, verification: bool, cartridge: bool) -> Result<Self, CoreError> {
        let mut board = Boot::verification(program);
        if !verification {
            // Sample host UTC once, never in the machine's execution loop.
            board.set_utc(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)?
                    .as_secs(),
            )?;
        }
        Ok(Self {
            board: Board::Mvs(Box::new(board)),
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
    const FIRMWARE: &'static [FirmwareRequirement] = &[FirmwareRequirement {
        name: BIOS,
        size: 1_950_045,
        required: false,
    }];
    const FIRMWARE_BLAKE3: &'static [(&'static str, [u8; 32])] = &[(
        BIOS,
        [
            0xc5, 0x5f, 0x62, 0x37, 0x23, 0x96, 0x57, 0x7b, 0x15, 0xf9, 0x87, 0xf3, 0x0a, 0x28,
            0xb1, 0x01, 0xdd, 0x94, 0xc0, 0x7e, 0x6c, 0x48, 0xfd, 0x58, 0x25, 0x13, 0x08, 0x70,
            0x22, 0x51, 0x6c, 0x41,
        ],
    )];
    const OPTIONS: &'static [CoreOption] = &[CoreOption {
        key: CLOCK,
        description: "MVS clock at power-on (reload required)",
        default: "utc",
        values: &["utc", "verification"],
    }];
    const STARTUP_ONLY_OPTIONS: &'static [&'static str] = &[CLOCK];
    const INPUT_DESCRIPTORS: &'static [InputDescriptor] = &descriptors();

    fn load(content: Content<'_>) -> Result<Self, CoreError> {
        match content {
            Content::None => Self::start(ProgramBus::self_test(), false, false),
            Content::Bytes(game) => Self::load_zip(game, None, false),
        }
    }

    fn load_with_firmware(
        content: Content<'_>,
        options: &[(&str, &str)],
        firmware: Firmware<'_>,
    ) -> Result<Self, CoreError> {
        let verification = options.contains(&(CLOCK, "verification"));
        match content {
            Content::None => Self::start(ProgramBus::self_test(), verification, false),
            Content::Bytes(game) => Self::load_zip(game, firmware.get(BIOS), verification),
        }
    }

    fn save_ram_bytes(&self) -> usize {
        match self.board {
            Board::Mvs(_) => Self::SAVE_RAM_BYTES,
            Board::Cps(_) | Board::Pac(_) => 0,
        }
    }

    fn state_bytes(&self) -> usize {
        match self.board {
            Board::Mvs(_) => Self::STATE_BYTES,
            Board::Cps(_) => snapshot::CPS_SIZE,
            Board::Pac(_) => snapshot::PAC_SIZE,
        }
    }

    fn av_info(&self) -> AvInfo {
        // BurnDrvGetFullSize returns the unrotated raster. BurnDrvGetAspect
        // describes the monitor, even when the host cannot apply rotation.
        let (width, fps, pairs, vertical) = match &self.board {
            Board::Mvs(board) => (board.screen().0, 59.18, 811.0, false),
            Board::Cps(board) => (384, 59.63, 805.0, board.is_vertical()),
            Board::Pac(_) => (288, 60.0, 800.0, true),
        };
        AvInfo {
            geometry: Geometry {
                width: width as u32,
                height: 224,
                aspect_ratio: Some(if vertical { 3.0 / 4.0 } else { 4.0 / 3.0 }),
            },
            frames_per_second: fps,
            sample_rate_hz: fps * pairs,
        }
    }

    fn system_ram(&self) -> &[u8] {
        match &self.board {
            Board::Mvs(board) => board.system_ram(),
            Board::Cps(board) => board.system_ram(),
            Board::Pac(board) => board.system_ram(),
        }
    }

    fn run_frame(&mut self, frame: &mut FrameContext<'_>) -> Result<Step, CoreError> {
        self.check_reset()?;
        let sticks = &mut self.sticks;
        let (width, pixels) = match &mut self.board {
            Board::Mvs(board) => {
                let mut input = Inputs::default();
                for (port, stick) in sticks.iter_mut().enumerate() {
                    let pressed = |id| u8::from(frame.input(port as u32, pad(id)) != 0);
                    let mut raw = 0;
                    for (bit, id) in [4, 5, 6, 7, 0, 8, 1, 9].into_iter().enumerate() {
                        raw |= pressed(id) << bit;
                    }
                    input.players[port] = stick.filter(raw);
                    input.coins |= pressed(2) << port;
                    input.buttons |= pressed(3) << (port * 2);
                }
                frame.copy_save_ram_into(board.backup())?;
                if board.advance(input)?.watchdog_reset {
                    // NeoFrame has already sampled this interval's inputs.
                    *sticks = Default::default();
                }
                frame.copy_save_ram_from(board.backup())?;
                frame.write_audio_pairs(board.audio())?;

                board.screen()
            }
            Board::Pac(board) => {
                board.advance(maze_contacts(|port, id| frame.input(port, pad(id)) != 0))?;
                frame.write_audio_pairs(board.audio())?;
                (288, board.screen())
            }
            Board::Cps(board) => {
                let input = cabinet(sticks, board.kick_harness(), |port, id| {
                    frame.input(port, pad(id)) != 0
                });
                board.advance(input)?;
                frame.write_audio_pairs(board.audio())?;
                (384, board.screen())
            }
        };
        // Reallocation suppresses one image but not the matching PCM block.
        if !std::mem::take(&mut self.skip_image) {
            frame.present_xrgb8888(pixels, width as u32, 224, width)?;
        }
        Ok(Step::Continue)
    }

    fn reset(&mut self) {
        self.sticks = Default::default();
        // FBNeo 88e7f4a5 retro_reset calls ForceFrameStep with drawing disabled
        // and no host callbacks. The SDK reset hook cannot return an error.
        self.reset_error = match &mut self.board {
            Board::Mvs(board) => {
                board.reset();
                board.advance(Inputs::default()).err()
            }
            Board::Cps(board) => board.reset().err(),
            Board::Pac(board) => {
                board.reset();
                board.advance(Default::default()).err()
            }
        };
        self.skip_image = self.cartridge || !matches!(self.board, Board::Mvs(_));
    }
}

// DrvFrame handles these contacts with ProcessJoystick, not the
// eight-way SOCD filter used by MVS and CPS. Preserve simultaneous presses.
fn maze_contacts(read: impl Fn(u32, u32) -> bool) -> pac::Inputs {
    let mut input = pac::Inputs::default();
    for (port, player) in input.players.iter_mut().enumerate() {
        for (bit, id) in [4, 5, 6, 7, 2, 3].into_iter().enumerate() {
            *player |= u8::from(read(port as u32, id)) << bit;
        }
        // Classic button 1. Panels without a fire contact ignore it.
        *player |= u8::from(read(port as u32, 0)) << 7;
    }
    input
}

fn cabinet(sticks: &mut [Stick; 2], harness: bool, read: impl Fn(u32, u32) -> bool) -> cps::Inputs {
    let mut input = cps::Inputs::default();
    for (i, stick) in sticks.iter_mut().enumerate() {
        let pressed = |id| u8::from(read(i as u32, id));
        let directions = pressed(7) | pressed(6) << 1 | pressed(5) << 2 | pressed(4) << 3;
        let row = |a, b, c| pressed(a) | pressed(b) << 1 | pressed(c) << 2;
        let fire = if harness {
            input.kicks[i] = if pressed(13) != 0 { 7 } else { row(0, 8, 11) };
            if pressed(12) != 0 { 7 } else { row(1, 9, 10) }
        } else {
            row(0, 8, 1)
        };
        input.players[i] = stick.filter(directions) | fire << 4;
        input.buttons |= (pressed(2) | pressed(3) << 4) << i;
    }
    input
}

const fn pad(id: u32) -> Control {
    Control {
        device: Device::Joypad,
        index: 0,
        id,
    }
}

const fn descriptors() -> [InputDescriptor; 28] {
    let names = [
        "B", "Y", "Coin", "Start", "Up", "Down", "Left", "Right", "A", "X", "L", "R", "L2", "R2",
    ];
    let mut result = [InputDescriptor {
        port: 0,
        control: pad(0),
        description: "",
    }; 28];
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

#[derive(Default)]
struct Stick {
    last_single: u8,
    previous: u8,
}

impl Stick {
    fn filter(&mut self, mut raw: u8) -> u8 {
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

    #[test]
    fn cartridge_reset_rearms_the_skipped_presentation_and_preserves_it_in_state() {
        let mut core = Core::start(ProgramBus::self_test(), true, true).unwrap();
        let Board::Mvs(board) = &mut core.board else {
            unreachable!()
        };
        board.advance(Inputs::default()).unwrap();
        core.skip_image = false;
        core.reset();
        assert!(core.skip_image);
        let mut checkpoint = vec![0; Core::STATE_BYTES];
        core.serialize(&mut checkpoint).unwrap();
        core.skip_image = false;
        core.unserialize(&checkpoint).unwrap();
        assert!(core.skip_image);
    }

    #[test]
    fn portrait_monitor_changes_aspect_not_the_native_raster() {
        let landscape = Core::from_cps(cps::test_board(0)).av_info();
        let portrait = Core::from_cps(cps::test_board(4)).av_info();
        assert_eq!(landscape.geometry.aspect_ratio, Some(4.0 / 3.0));
        assert_eq!(portrait.geometry.aspect_ratio, Some(3.0 / 4.0));
        assert_eq!(
            (portrait.geometry.width, portrait.geometry.height),
            (384, 224)
        );
    }

    #[test]
    fn maze_cabinet_leaves_diagonals_and_reversals_to_the_board() {
        let input = maze_contacts(|port, id| match port {
            0 => matches!(id, 0 | 2 | 4 | 6 | 7),
            _ => matches!(id, 3 | 5 | 7 | 8),
        });
        assert_eq!(input.players, [0x9d, 0x2a]);
    }

    #[test]
    fn classic_three_button_and_kick_harness_wiring_are_distinct() {
        let read = |port, id| match port {
            0 => matches!(id, 0 | 2 | 4 | 7 | 9 | 11),
            _ => matches!(id, 1 | 3 | 5 | 6 | 8 | 10),
        };
        let plain = cabinet(&mut Default::default(), false, read);
        assert_eq!(plain.players, [0x19, 0x66]);
        assert_eq!(plain.buttons, 0x21);
        assert_eq!(plain.kicks, [0, 0]);
        let six = cabinet(&mut Default::default(), true, read);
        assert_eq!(six.players, [0x29, 0x56]);
        assert_eq!(six.kicks, [5, 2]);
        assert_eq!(six.buttons, 0x21);
        let triples = cabinet(&mut Default::default(), true, |p, id| id == 12 + p);
        assert_eq!(triples.players, [0x70, 0]);
        assert_eq!(triples.kicks, [0, 7]);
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
