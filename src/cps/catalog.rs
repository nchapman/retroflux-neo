//! Parent identities from FBNeo 88e7f4a5, d_cps1.cpp. See docs/reference.md.

use crate::media::Member;

#[derive(Clone, Copy)]
pub(super) struct Wiring {
    pub display: super::video::Layout,
    pub id_port: u16,
    pub board_id: u16,
    pub dip_b: u8,
    pub kick_harness: bool,
}

pub(super) struct Set {
    pub wiring: Wiring,
    pub id: &'static str,
    // Each pair supplies the high and low bytes of successive 68000 words.
    pub lanes: &'static [[Member; 2]],
    pub little_endian: Option<Member>,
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
            display: super::video::Layout::S224B,
            id_port: 0x160,
            board_id: 0x0004,
            dip_b: 0x0b,
            kick_harness: false,
        },
        lanes: &[pair(0xf9a5ce83, 0x65f11215), pair(0xe1033784, 0x995e968a)],
        little_endian: Some(Member::new(0x80000, 0xc747696e)),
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
            display: super::video::Layout::Stf29,
            id_port: 0x172,
            board_id: 0x0401,
            dip_b: 0x03,
            kick_harness: true,
        },
        lanes: &[
            pair(0xfe39ee33, 0xfb92cd74),
            pair(0x69a0a301, 0x5e22db70),
            pair(0x8bf9f1e5, 0x626ef934),
            pair(0xbb4af315, 0xc02a13eb),
        ],
        little_endian: None,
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
];
