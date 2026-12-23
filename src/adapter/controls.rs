//! Translate host controls to active-high contacts. The cabinet, not the
//! frontend, resolves which contacts appear on the currently selected bank.

use super::{Control, Device, Inputs, Panel, Stick, pad};

pub(super) fn sample(
    panel: Panel,
    sticks: &mut [Stick; 4],
    read: impl Fn(u32, Control) -> i16,
) -> Inputs {
    let mut input = Inputs::default();
    for (port, stick) in sticks[..panel.ports()].iter_mut().enumerate() {
        let pressed = |id| u8::from(read(port as u32, pad(id)) != 0);
        let mut raw = 0;
        for (bit, id) in [4, 5, 6, 7, 0, 8, 1, 9].into_iter().enumerate() {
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
        *coins |= pressed(2) << socket;
        *buttons |= (pressed(3) | (pressed(10) << 1)) << (socket * 2);
        if socket == 0 {
            *coins |= pressed(11) << 2;
            input.test[port / 2] = pressed(12) != 0;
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
    let movement = |port, id| mouse(port, id).saturating_mul(256);
    match panel {
        Panel::Paddle => input.axes = [movement(0, 0), movement(1, 0)],
        Panel::Trackball => {
            input.axes = [movement(0, 0), movement(0, 1)];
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
            input.coins |= u8::from(read(0, pad(13)) != 0) << 4;
            input.coins |= u8::from(read(0, pad(14)) != 0) << 5;
            input.coins |= u8::from(read(0, pad(15)) != 0) << 7;
        }
        _ => (),
    }
    input
}

#[test]
fn hopper_contact_is_independent_of_operator_and_clear_credit() {
    let input = sample(Panel::Gambling, &mut Default::default(), |port, control| {
        i16::from(port == 0 && control == pad(15))
    });
    assert_eq!(input.coins, 0x80);
}
