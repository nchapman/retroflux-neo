//! Parent identities from FBNeo 88e7f4a5, d_cps1.cpp. See docs/reference.md.

use super::video::Layout;
use crate::media::Member;

#[derive(Clone, Copy)]
pub(super) enum Harness {
    Two,
    TwoFourWay,
    Three,
    Six,
}

#[derive(Clone, Copy)]
pub(super) enum WordOrder {
    Little,
    Big,
}

#[derive(Clone, Copy)]
pub(super) struct Wiring {
    pub display: Layout,
    pub id_port: u16,
    pub board_id: u16,
    pub dip_b: u8,
    pub dip_c: u8,
    pub harness: Harness,
    pub vertical: bool,
}

pub(super) struct Set {
    pub wiring: Wiring,
    pub id: &'static str,
    // Each pair supplies the high and low bytes of successive 68000 words.
    pub lanes: &'static [[Member; 2]],
    pub tail: Option<(Member, WordOrder)>,
    pub tiles: &'static [Member],
    // Z80 code and OKI samples.
    pub sound: Member,
    pub samples: &'static [Member],
    pub optional: &'static [Member],
}

const fn pair(high: u32, low: u32) -> [Member; 2] {
    [Member::new(0x20000, high), Member::new(0x20000, low)]
}

pub(super) const A_BOARD_PLDS: &[Member] = &[
    Member::new(0x117, 0xeb122de7),
    Member::new(0x117, 0x59c7ee3b),
    Member::new(0x117, 0xf1129744),
    Member::new(0x117, 0x41dc73b9),
    Member::new(0x117, 0x84f4b2fe),
];

pub(super) const SETS: &[Set] = &[
    // Final Fight (World, set 1): CPS-B-04, S224B.
    Set {
        id: "ffight",
        wiring: Wiring {
            display: Layout::S224B,
            id_port: 0x160,
            board_id: 0x0004,
            dip_b: 0x0b,
            dip_c: 0x60,
            harness: Harness::Three,
            vertical: false,
        },
        lanes: &[pair(0xf9a5ce83, 0x65f11215), pair(0xe1033784, 0x995e968a)],
        tail: Some((Member::new(0x80000, 0xc747696e), WordOrder::Little)),
        tiles: &[
            Member::new(0x80000, 0x9c284108),
            Member::new(0x80000, 0xa7584dfb),
            Member::new(0x80000, 0x0b605e44),
            Member::new(0x80000, 0x52291cd2),
        ],
        sound: Member::new(0x10000, 0xb8367eb5),
        samples: &[
            Member::new(0x20000, 0x375c66e7),
            Member::new(0x20000, 0x1ef137f9),
        ],
        optional: &[
            Member::new(0x117, 0xcdc4413e),
            Member::new(0x117, 0x3abc0700),
        ],
    },
    // Street Fighter II: The World Warrior (World 910522): CPS-B-11, STF29.
    Set {
        id: "sf2",
        wiring: Wiring {
            display: Layout::Stf29,
            id_port: 0x172,
            board_id: 0x0401,
            dip_b: 0x03,
            dip_c: 0x60,
            harness: Harness::Six,
            vertical: false,
        },
        lanes: &[
            pair(0xfe39ee33, 0xfb92cd74),
            pair(0x69a0a301, 0x5e22db70),
            pair(0x8bf9f1e5, 0x626ef934),
            pair(0xbb4af315, 0xc02a13eb),
        ],
        tail: None,
        tiles: &[
            Member::new(0x80000, 0x22c9cc8e),
            Member::new(0x80000, 0x57213be8),
            Member::new(0x80000, 0xba529b4f),
            Member::new(0x80000, 0x4b1b33a8),
            Member::new(0x80000, 0x2c7e2229),
            Member::new(0x80000, 0xb5548f17),
            Member::new(0x80000, 0x14b84312),
            Member::new(0x80000, 0x5e9cd89a),
            Member::new(0x80000, 0x994bfa58),
            Member::new(0x80000, 0x3e66ad9d),
            Member::new(0x80000, 0xc1befaa8),
            Member::new(0x80000, 0x0627c831),
        ],
        sound: Member::new(0x10000, 0xa4823a1b),
        samples: &[
            Member::new(0x20000, 0x7f162009),
            Member::new(0x20000, 0xbeade53f),
        ],
        optional: &[
            Member::new(0x117, 0x043309c5),
            Member::new(0x117, 0x3abc0700),
            Member::new(0x117, 0x0fbd9270),
        ],
    },
    // CPS-B-01 with a high-byte-first word ROM and two byte-wide graphics banks.
    Set {
        id: "ghouls",
        wiring: Wiring {
            display: Layout::Dm620,
            id_port: 0x100,
            board_id: 0,
            dip_b: 0,
            dip_c: 0,
            harness: Harness::TwoFourWay,
            vertical: false,
        },
        lanes: &[pair(0x166a58a2, 0x7ac8407a), pair(0xf734b2be, 0x03d3e714)],
        tail: Some((Member::new(0x80000, 0x3ea1b0f2), WordOrder::Big)),
        tiles: &[
            Member::new(0x80000, 0x0ba9c0b0),
            Member::new(0x80000, 0x5d760ab9),
            Member::new(0x80000, 0x4ba90b59),
            Member::new(0x80000, 0x4bdee9de),
            Member::new(0x10000, 0xae24bb19),
            Member::new(0x10000, 0xd34e271a),
            Member::new(0x10000, 0x3f70dd37),
            Member::new(0x10000, 0x7e69e2e6),
            Member::new(0x10000, 0x37c9b6c6),
            Member::new(0x10000, 0x2f1345b4),
            Member::new(0x10000, 0x3c2a212a),
            Member::new(0x10000, 0x889aac05),
            Member::new(0x10000, 0xbcc0f28c),
            Member::new(0x10000, 0x2a40166a),
            Member::new(0x10000, 0x20f85c03),
            Member::new(0x10000, 0x8426144b),
            Member::new(0x10000, 0xda088d61),
            Member::new(0x10000, 0x17e11df0),
            Member::new(0x10000, 0xf187ba1c),
            Member::new(0x10000, 0x29f79c78),
        ],
        sound: Member::new(0x10000, 0x3692f6e5),
        samples: &[],
        optional: &[
            Member::new(0x117, 0xf6e5f727),
            Member::new(0x117, 0xad52b90c),
        ],
    },
    // CPS-B-01, with star data on the first graphics bank.
    Set {
        id: "strider",
        wiring: Wiring {
            display: Layout::St24M1,
            id_port: 0x100,
            board_id: 0,
            dip_b: 0,
            dip_c: 0,
            harness: Harness::Three,
            vertical: false,
        },
        lanes: &[pair(0xda997474, 0x5463aaa3), pair(0xd20786db, 0x21aa2863)],
        tail: Some((Member::new(0x80000, 0x9b3cfc08), WordOrder::Little)),
        tiles: &[
            Member::new(0x80000, 0x4eee9aea),
            Member::new(0x80000, 0x2d7f21e4),
            Member::new(0x80000, 0x7705aa46),
            Member::new(0x80000, 0x5b18b722),
            Member::new(0x80000, 0x005f000b),
            Member::new(0x80000, 0xb9441519),
            Member::new(0x80000, 0xb7d04e8b),
            Member::new(0x80000, 0x6b4713b4),
        ],
        sound: Member::new(0x10000, 0x2ed403bc),
        samples: &[
            Member::new(0x20000, 0x4386bc80),
            Member::new(0x20000, 0x444536d7),
        ],
        optional: &[
            Member::new(0x117, 0xa80d357e),
            Member::new(0x117, 0xad52b90c),
        ],
    },
    // CPS-B-05, portrait monitor.
    Set {
        id: "1941",
        wiring: Wiring {
            display: Layout::Yi24B,
            id_port: 0x160,
            board_id: 5,
            dip_b: 0,
            dip_c: 0x60,
            harness: Harness::Two,
            vertical: true,
        },
        lanes: &[pair(0x4249ec61, 0xddbee5eb), pair(0x584e88e5, 0x3cfc31d0)],
        tail: Some((Member::new(0x80000, 0x4e9648ca), WordOrder::Little)),
        tiles: &[
            Member::new(0x80000, 0x01d1cb11),
            Member::new(0x80000, 0xaeaa3509),
            Member::new(0x80000, 0xff77985a),
            Member::new(0x80000, 0x983be58f),
        ],
        sound: Member::new(0x10000, 0x0f9d8527),
        samples: &[
            Member::new(0x20000, 0xd1f15aeb),
            Member::new(0x20000, 0x15aec3a6),
        ],
        optional: &[
            Member::new(0x117, 0x3004dcdf),
            Member::new(0x117, 0x3abc0700),
        ],
    },
];
