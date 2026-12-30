//! Translate host controls to active-high contacts. The cabinet, not the
//! frontend, resolves which contacts appear on the currently selected bank.

use super::{Inputs, Panel, Stick};
use retroflux_sdk::{AnalogAxis, AnalogStick, Button, Control, Device};

pub(super) fn sample(
    panel: Panel,
    sticks: &mut [Stick; 4],
    read: impl Fn(u32, Control) -> i16,
) -> Inputs {
    let mut input = Inputs::default();
    for (port, stick) in sticks[..panel.ports()].iter_mut().enumerate() {
        let pressed = |button: Button| u8::from(read(port as u32, button.control()) != 0);
        let mut raw = 0;
        for (bit, id) in [
            Button::Up,
            Button::Down,
            Button::Left,
            Button::Right,
            Button::B,
            Button::A,
            Button::Y,
            Button::X,
        ]
        .into_iter()
        .enumerate()
        {
            raw |= pressed(id) << bit;
        }
        let (players, coins, buttons) = if port < 2 {
            (&mut input.players, &mut input.coins, &mut input.buttons)
        } else {
            (
                &mut input.extra_players,
                &mut input.extra_coins,
                &mut input.extra_buttons,
            )
        };
        let socket = port & 1;
        players[socket] = stick.filter(raw);
        *coins |= pressed(Button::Select) << socket;
        *buttons |= (pressed(Button::Start) | (pressed(Button::L) << 1)) << (socket * 2);
        if socket == 0 {
            *coins |= pressed(Button::R) << 2;
            input.test[port / 2] = pressed(Button::L2) != 0;
        }
    }
    let mouse = |port, id| {
        read(
            port,
            Control {
                device: Device::Mouse,
                index: 0,
                id,
            },
        )
    };
    // Default FBNeo mouse sensitivity is 0x100, clipped to signed 16 bits.
    let movement = |port, axis, stick| {
        mouse(port, axis)
            .saturating_mul(256)
            .saturating_add(speed(stick))
    };
    let analog = |port, axis| read(port, Control::analog(AnalogStick::Left, axis));
    match panel {
        Panel::Paddle => {
            input.axes = [0, 1].map(|port| movement(port, 0, analog(port, AnalogAxis::X)));
        }
        Panel::Trackball => {
            input.axes = [AnalogAxis::X, AnalogAxis::Y].map(|axis| {
                // This panel has no other use for the directions: Y, then X.
                let [back, forward] = match axis {
                    AnalogAxis::X => [Button::Left, Button::Right],
                    AnalogAxis::Y => [Button::Up, Button::Down],
                };
                let stick = if read(0, forward.control()) != 0 {
                    i16::MAX
                } else if read(0, back.control()) != 0 {
                    -i16::MAX
                } else {
                    analog(0, axis)
                };
                movement(0, axis as u32, stick)
            });
            let pair = |i: usize| input.players[i] & 0x30;
            input.players[1] = pair(0)
                | (pair(1) << 2)
                | (u8::from(mouse(0, 2) != 0) << 4)
                | (u8::from(mouse(0, 3) != 0) << 5);
        }
        Panel::Mahjong => {
            for (key, id) in (b'a'..=b's').enumerate() {
                let control = Control {
                    device: Device::Keyboard,
                    index: 0,
                    id: u32::from(id),
                };
                input.rows[key / 7] |= u8::from(read(0, control) != 0) << (key % 7);
            }
        }
        Panel::Gambling => {
            input.coins |= u8::from(read(0, Button::R2.control()) != 0) << 4;
            input.coins |= u8::from(read(0, Button::L3.control()) != 0) << 5;
            input.coins |= u8::from(read(0, Button::R3.control()) != 0) << 7;
        }
        // FBNeo ships these cabinets with one hard DIP on: the mahjong panel,
        // which bpanicdx needs, and four players.
        Panel::NeoTap => input.dips[0] = 4,
        Panel::Ftc1b => input.dips[0] = 2,
        _ => (),
    }
    input
}

/// Movement per frame for a stick held off center (InputMake,
/// GIT_JOYAXIS_FULL): 5% dead zone, then up to four steps a frame.
fn speed(stick: i16) -> i16 {
    let raw = stick >> 5;
    let live = raw.signum() * (raw.abs() - 200).max(0);
    ((i32::from(live) + 824) * 2047 / 1647 - 1024) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sample one panel with the given host contacts held.
    fn hold(panel: Panel, held: &[(u32, Control, i16)]) -> Inputs {
        sample(panel, &mut Default::default(), |port, control| {
            held.iter()
                .find(|(p, c, _)| *p == port && *c == control)
                .map_or(0, |(.., value)| *value)
        })
    }

    fn mouse(id: u32) -> Control {
        Control {
            device: Device::Mouse,
            index: 0,
            id,
        }
    }

    #[test]
    fn hopper_contact_is_independent_of_operator_and_clear_credit() {
        for (id, coins) in [(Button::R2, 0x10), (Button::L3, 0x20), (Button::R3, 0x80)] {
            assert_eq!(hold(Panel::Gambling, &[(0, id.control(), 1)]).coins, coins);
            assert_eq!(hold(Panel::Standard, &[(0, id.control(), 1)]).coins, 0);
        }
    }

    #[test]
    fn mahjong_keys_fill_three_rows_of_seven_contacts() {
        let key = |letter: u8| Control {
            device: Device::Keyboard,
            index: 0,
            id: u32::from(letter),
        };
        for (letter, rows) in [
            (b'a', [1, 0, 0]),
            (b'g', [64, 0, 0]),
            (b'h', [0, 1, 0]),
            (b'n', [0, 64, 0]),
            (b'o', [0, 0, 1]),
            (b's', [0, 0, 16]),
            (b't', [0, 0, 0]),
        ] {
            assert_eq!(hold(Panel::Mahjong, &[(0, key(letter), 1)]).rows, rows);
        }
        assert_eq!(hold(Panel::Standard, &[(0, key(b'a'), 1)]).rows, [0; 3]);
    }

    #[test]
    fn only_the_splitter_panels_have_a_hard_dip_on() {
        for (panel, dips) in [
            (Panel::Standard, [0, 0]),
            (Panel::FourPlayer, [0, 0]),
            (Panel::NeoTap, [4, 0]),
            (Panel::Ftc1b, [2, 0]),
        ] {
            assert_eq!(hold(panel, &[]).dips, dips);
        }
    }

    #[test]
    fn third_and_fourth_sticks_have_separate_contacts() {
        let held = [
            (2, Button::Up.control(), 1),     // up
            (2, Button::Start.control(), 1),  // start
            (3, Button::B.control(), 1),      // A
            (3, Button::L.control(), 1),      // select
            (3, Button::Select.control(), 1), // coin
            (2, Button::L2.control(), 1),     // test
        ];
        let input = hold(Panel::FourPlayer, &held);
        assert_eq!(input.extra_players, [1, 0x10]);
        assert_eq!((input.extra_buttons, input.extra_coins), (0b1001, 2));
        assert_eq!(input.test, [false, true]);
        assert_eq!((input.players, input.buttons, input.coins), ([0; 2], 0, 0));
        let input = hold(Panel::Standard, &held);
        assert_eq!((input.extra_players, input.extra_buttons), ([0; 2], 0));
    }

    #[test]
    fn a_stick_turns_the_ball_or_paddle_at_a_speed_past_its_dead_zone() {
        for (held, moved) in [
            (0, 0),
            (200 << 5, 0),
            (-200 * 32, 0),
            (6500, 3),
            (i16::MAX, 1023),
            (i16::MIN, -1024),
        ] {
            let x = [(0, Control::analog(AnalogStick::Left, AnalogAxis::X), held)];
            assert_eq!(hold(Panel::Trackball, &x).axes, [moved, 0], "{held}");
            assert_eq!(hold(Panel::Paddle, &x).axes, [moved, 0], "{held}");
            assert_eq!(
                hold(
                    Panel::Trackball,
                    &[(0, Control::analog(AnalogStick::Left, AnalogAxis::Y), held)]
                )
                .axes[1],
                moved
            );
            assert_eq!(
                hold(
                    Panel::Paddle,
                    &[(1, Control::analog(AnalogStick::Left, AnalogAxis::X), held)]
                )
                .axes[1],
                moved
            );
        }
        let both = [
            (
                0,
                Control::analog(AnalogStick::Left, AnalogAxis::X),
                i16::MAX,
            ),
            (0, mouse(0), 1),
        ];
        assert_eq!(hold(Panel::Trackball, &both).axes[0], 1023 + 256);
    }

    #[test]
    fn directions_roll_the_ball_at_full_speed_but_leave_paddles_alone() {
        for (id, axes) in [
            (Button::Up, [0, -1024]),
            (Button::Down, [0, 1023]),
            (Button::Left, [-1024, 0]),
            (Button::Right, [1023, 0]),
        ] {
            assert_eq!(hold(Panel::Trackball, &[(0, id.control(), 1)]).axes, axes);
            assert_eq!(hold(Panel::Paddle, &[(0, id.control(), 1)]).axes, [0; 2]);
        }
    }

    #[test]
    fn mouse_motion_saturates_and_trackball_buttons_share_the_second_socket() {
        let held = [
            (0, mouse(0), 1),
            (0, mouse(1), -200),
            (1, mouse(0), 200),
            (0, mouse(2), 1),
            (1, Button::A.control(), 1),
        ];
        assert_eq!(hold(Panel::Paddle, &held).axes, [256, i16::MAX]);
        let input = hold(Panel::Trackball, &held);
        assert_eq!(input.axes, [256, i16::MIN]);
        assert_eq!(input.players[1], 0x90);
        assert_eq!(hold(Panel::Standard, &held).axes, [0; 2]);
    }
}
