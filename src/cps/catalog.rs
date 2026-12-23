//! Parent identities from FBNeo 88e7f4a5, d_cps1.cpp. See docs/reference.md.

use super::video::Layout;
use crate::media::Member;

#[derive(Clone, Copy)]
pub(super) enum Harness {
    Two,
    TwoFourWay,
    Three,
    Six(u16),
}

#[derive(Clone, Copy)]
pub(super) enum WordOrder {
    Little,
    Big,
}

// CPS-B register routing is independent of the graphics address decoder.
// Offsets are bytes in the 0x800100 register page. Source: SetCpsBId,
// FBNeo 88e7f4a5 cps_config.cpp, with register usage in cps_draw.cpp.
#[derive(Clone, Copy)]
pub(super) struct Chip {
    pub id_port: u16,
    pub board_id: u16,
    pub order: usize,
    pub priority: [usize; 4],
    pub palette: usize,
    pub enable: [u16; 3],
    pub stars: u16,
}

impl Chip {
    pub const B01: Self = Self {
        id_port: 0x100,
        board_id: 0,
        order: 0x66,
        priority: [0x68, 0x6a, 0x6c, 0x6e],
        palette: 0x70,
        enable: [2, 4, 8],
        stars: 0x30,
    };
    pub const B02: Self = Self {
        id_port: 0x160,
        board_id: 2,
        order: 0x6c,
        priority: [0x6a, 0x68, 0x66, 0x64],
        palette: 0x62,
        enable: [2, 4, 8],
        stars: 0,
    };
    pub const B03: Self = Self {
        id_port: 0x100,
        board_id: 0,
        order: 0x70,
        priority: [0x6e, 0x6c, 0x6a, 0x68],
        palette: 0x66,
        enable: [32, 16, 8],
        stars: 0,
    };
    pub const B04: Self = Self {
        id_port: 0x160,
        board_id: 4,
        order: 0x6e,
        priority: [0x66, 0x70, 0x68, 0x72],
        palette: 0x6a,
        enable: [2, 4, 8],
        stars: 0,
    };
    pub const B05: Self = Self {
        id_port: 0x160,
        board_id: 5,
        order: 0x68,
        priority: [0x6a, 0x6c, 0x6e, 0x70],
        palette: 0x72,
        enable: [2, 8, 32],
        stars: 0x14,
    };
    pub const B11: Self = Self {
        id_port: 0x172,
        board_id: 0x401,
        enable: [8, 16, 32],
        stars: 0,
        ..Self::B01
    };
    pub const B12: Self = Self {
        board_id: 0x402,
        ..Self::B02
    };
    pub const B13: Self = Self {
        id_port: 0x16e,
        board_id: 0x403,
        order: 0x62,
        priority: [0x64, 0x66, 0x68, 0x6a],
        palette: 0x6c,
        enable: [32, 2, 4],
        stars: 0,
    };
    pub const B14: Self = Self {
        id_port: 0x15e,
        board_id: 0x404,
        order: 0x52,
        priority: [0x54, 0x56, 0x58, 0x5a],
        palette: 0x5c,
        enable: [8, 32, 16],
        stars: 0,
    };
    pub const B15: Self = Self {
        id_port: 0x14e,
        board_id: 0x405,
        order: 0x42,
        priority: [0x44, 0x46, 0x48, 0x4a],
        palette: 0x4c,
        enable: [4, 2, 32],
        stars: 0,
    };
    pub const B17: Self = Self {
        id_port: 0x148,
        board_id: 0x407,
        order: 0x54,
        priority: [0x52, 0x50, 0x4e, 0x4c],
        palette: 0x4a,
        enable: [8, 0x14, 2],
        stars: 0,
    };
    pub const B18: Self = Self {
        id_port: 0x1d0,
        board_id: 0x408,
        order: 0xdc,
        priority: [0xda, 0xd8, 0xd6, 0xd4],
        palette: 0xd2,
        enable: [16, 8, 2],
        stars: 0,
    };
}

#[derive(Clone, Copy)]
pub(super) struct Wiring {
    pub display: Layout,
    pub chip: Chip,
    pub dip_b: u8,
    pub dip_c: u8,
    pub harness: Harness,
    pub vertical: bool,
}

impl Wiring {
    pub const fn with_kick_port(self, port: u16) -> Self {
        Self {
            harness: Harness::Six(port),
            ..self
        }
    }

    pub const fn with_chip(self, chip: Chip) -> Self {
        Self { chip, ..self }
    }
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

impl Set {
    pub fn required(&self) -> impl Iterator<Item = Member> + '_ {
        self.lanes
            .iter()
            .flatten()
            .copied()
            .chain(self.tail.map(|(member, _)| member))
            .chain(self.tiles.iter().copied())
            .chain([self.sound])
            .chain(self.samples.iter().copied())
    }

    pub fn optional_members(&self) -> impl Iterator<Item = Member> + '_ {
        A_BOARD_PLDS.iter().chain(self.optional).copied()
    }

    // Program chips are frequently shared across regional revisions. Require
    // every populated socket, allowing omissions only for listed PLDs.
    pub fn matches(&self, members: &[Member]) -> bool {
        let required = self.lanes.len() * 2
            + usize::from(self.tail.is_some())
            + self.tiles.len()
            + 1
            + self.samples.len();
        members.len() >= required
            && self.required().all(|m| members.contains(&m))
            && members.len()
                == required
                    + self
                        .optional_members()
                        .filter(|m| members.contains(m))
                        .count()
    }
}

pub(super) const fn pair(high: u32, low: u32) -> [Member; 2] {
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
            chip: Chip::B04,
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
            chip: Chip::B11,
            dip_b: 0x03,
            dip_c: 0x60,
            harness: Harness::Six(0x177),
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
            chip: Chip::B01,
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
            chip: Chip::B01,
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
            chip: Chip::B05,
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
