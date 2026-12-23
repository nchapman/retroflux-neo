//! Multiplexed controller sockets, following FBNeo 88e7f4a5 neo_run.cpp
//! (NeoStandardInputs, NeoFrame, ReadInput1/2/3, WriteIO1, NeoScan).

use retroflux_sdk::CoreError;
use retroflux_state::{Reader, Writer};

/// Wiring attached to the two physical controller ports.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Panel {
    /// Two independent joysticks.
    #[default]
    Standard = 0,
    /// Joysticks multiplexed with rotary encoders.
    Paddle = 1,
    /// One trackball, two button pairs.
    Trackball = 2,
    /// Second bank selected by the coin lockout strobes.
    FourPlayer = 3,
    /// Three seven-contact rows on the first socket.
    Mahjong = 4,
    /// Operator switches replace the slot detection lines.
    Gambling = 5,
    /// Independent pair selectors on each port.
    NeoTap = 6,
    /// NEO-FTC1B JAMMA splitter with shared pair select.
    Ftc1b = 7,
}

impl Panel {
    pub(crate) fn ports(self) -> usize {
        if matches!(self, Self::FourPlayer | Self::NeoTap | Self::Ftc1b) {
            4
        } else {
            2
        }
    }
}

/// Active-high contacts sampled once per frame, after direction filtering.
#[derive(Clone, Copy, Default)]
pub struct Inputs {
    /// Up, down, left, right, A, B, C, D from bit 0 to bit 7, per player.
    pub players: [u8; 2],
    /// Start and select for P1 followed by start and select for P2.
    pub buttons: u8,
    /// Coin 1 and 2, service and auxiliary switches.
    pub coins: u8,
    /// P3 and P4 joystick wires in the same order as P1 and P2.
    pub extra_players: [u8; 2],
    /// Start/select pairs for P3 and P4.
    pub extra_buttons: u8,
    /// Secondary coin and service switches.
    pub extra_coins: u8,
    /// Diagnostic button per cabinet bank.
    pub test: [bool; 2],
    /// Hard DIP contacts per bank.
    pub dips: [u8; 2],
    /// Signed relative movement in 1/256 steps (two paddles or X/Y).
    pub axes: [i16; 2],
    /// Mahjong rows A–G, H–N and action keys.
    pub rows: [u8; 3],
}

#[derive(Default)]
pub(super) struct Cabinet {
    pub panel: Panel,
    select: u8,
    second: bool,
    // Only the low 16 bits can affect subsequent high-byte reads.
    position: [u16; 2],
    // NeoFrame latches the high bytes before testing the watchdog.
    sampled: [u8; 2],
}

impl Cabinet {
    pub fn reset(&mut self) {
        *self = Self {
            panel: self.panel,
            ..Self::default()
        };
    }

    pub fn watchdog_reset(&mut self) {
        let sampled = self.sampled;
        self.reset();
        self.sampled = sampled;
    }

    pub fn sample(&mut self, input: &Inputs) {
        for (position, delta) in self.position.iter_mut().zip(input.axes) {
            *position = match self.panel {
                Panel::Paddle => position.wrapping_sub(delta as u16),
                Panel::Trackball => position.wrapping_add_signed(delta),
                _ => return,
            };
        }
        self.sampled = self.position.map(|p| (p >> 8) as u8);
    }

    pub fn write(&mut self, port: u8, value: u8) {
        match port {
            1 => self.select = value,
            0x61 | 0xe1 if self.panel == Panel::FourPlayer => self.second = port == 0xe1,
            _ => (),
        }
    }

    fn selector(&self, port: usize) -> u8 {
        (self.select >> (port * 3)) & 7
    }

    pub fn stick(&self, input: &Inputs, port: usize) -> u8 {
        let selector = self.selector(port);
        let primary = input.players[port];
        let extra = input.extra_players[port];
        let active = match self.panel {
            Panel::Paddle if selector == 0 => self.sampled[port],
            Panel::Trackball if port == 0 && selector < 2 => self.sampled[selector as usize],
            Panel::Trackball if port == 0 => {
                let [x, y] = input.axes;
                u8::from(y < -40)
                    | (u8::from(y > 40) << 1)
                    | (u8::from(x < -40) << 2)
                    | (u8::from(x > 40) << 3)
                    | (input.players[1] & 0x30)
                    | (primary & 0xc0)
            }
            Panel::Mahjong if port == 0 && selector.is_power_of_two() => {
                input.rows[selector.trailing_zeros() as usize] & 0x7f
            }
            Panel::FourPlayer if self.second => extra,
            Panel::NeoTap if selector & 3 == 2 => extra,
            Panel::Ftc1b => {
                let pair = self.select & 1;
                let echo = if self.select & 4 != 0 {
                    0x10 << pair
                } else {
                    0
                };
                (if pair == 0 { primary } else { extra }) | echo
            }
            _ => primary,
        };
        !active
    }

    pub fn buttons(&self, input: &Inputs, card: u8) -> u8 {
        let first = input.buttons & 15;
        let second = input.extra_buttons & 15;
        let active = match self.panel {
            Panel::FourPlayer if self.second => second,
            Panel::NeoTap => {
                let mut bits = card;
                for port in 0..2 {
                    let selector = self.selector(port);
                    let pair = if selector & 3 == 2 { second } else { first };
                    bits |= pair & (3 << (2 * port));
                    if selector & 4 != 0 {
                        bits |= 2 << (2 * port);
                    }
                }
                bits
            }
            Panel::Ftc1b => card | (if self.select & 1 == 0 { first } else { second } & 5),
            _ => card | first,
        };
        !active
    }

    pub fn coins(&self, input: &Inputs, slots: usize) -> u8 {
        let active = if self.second {
            input.extra_coins
        } else if self.panel == Panel::Gambling {
            input.coins
        } else {
            (input.coins & !0x20) | if slots == 6 { 0 } else { 0x20 }
        };
        !active & 0x3f
    }

    pub fn switches(&self, input: &Inputs, offset: u8, slots: usize) -> u8 {
        let bank = usize::from(self.second);
        match offset {
            1 => !input.dips[bank],
            0x81 => {
                let slot = slots <= 2 && !self.second && self.panel != Panel::Gambling;
                !((u8::from(slot) << 6) | (u8::from(input.test[bank]) << 7))
            }
            _ => 0xff,
        }
    }

    pub fn save(&self, w: &mut Writer<'_>) -> retroflux_state::Result<()> {
        w.write(&(self.panel as u8))?;
        w.write(&self.select)?;
        w.write(&self.second)?;
        w.write(&self.position)
    }

    pub fn decode(&self, r: &mut Reader<'_>) -> Result<Self, CoreError> {
        let panel = self.panel;
        if r.read::<u8>()? != panel as u8 {
            return Err("MVS controller wiring mismatch".into());
        }
        let select = r.read()?;
        let second = r.read()?;
        let position = r.read()?;
        if (second && panel != Panel::FourPlayer)
            || (position != [0; 2] && !matches!(panel, Panel::Paddle | Panel::Trackball))
        {
            return Err("invalid MVS controller latch".into());
        }
        Ok(Self {
            panel,
            select,
            second,
            position,
            sampled: position.map(|p| (p >> 8) as u8),
        })
    }
}
