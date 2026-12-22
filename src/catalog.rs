//! MVS parent identities from FBNeo 88e7f4a5, d_neogeo.cpp. See docs/reference.md.

use crate::media::{Archive, Member};

#[derive(Clone, Copy)]
pub(crate) enum Placement {
    Linear,
    ExchangeHalves,
}

pub(crate) struct Set {
    pub id: &'static str,
    pub placement: Placement,
    pub program: Member,
    pub sound: Member,
    pub width: usize,
    pub fixed: Member,
    pub sprites: &'static [Member],
    // Includes the unused Power Spikes II chips on pbobblen.
    pub samples: &'static [Member],
}

const SETS: &[Set] = &[
    Set {
        id: "mslug",
        sound: Member::new(0x20000, 0xc28b3253),
        placement: Placement::ExchangeHalves,
        program: Member::new(0x200000, 0x08d8daa5),
        width: 304,
        fixed: Member::new(0x20000, 0x2f55958d),
        sprites: &[
            Member::new(0x400000, 0x72813676),
            Member::new(0x400000, 0x96f62574),
            Member::new(0x400000, 0x5121456a),
            Member::new(0x400000, 0xf4ad59a3),
        ],
        samples: &[
            Member::new(0x400000, 0x23d22ed1),
            Member::new(0x400000, 0x472cf9db),
        ],
    },
    Set {
        id: "pbobblen",
        sound: Member::new(0x20000, 0xf424368a),
        placement: Placement::Linear,
        program: Member::new(0x80000, 0x6102ca14),
        width: 320,
        fixed: Member::new(0x20000, 0x9caae538),
        sprites: &[
            Member::new(0x100000, 0x7f250f76),
            Member::new(0x100000, 0x20912873),
            Member::new(0x100000, 0x4b641ba1),
            Member::new(0x100000, 0x35072596),
            Member::new(0x80000, 0xe89ad494),
            Member::new(0x80000, 0x4b42d7eb),
        ],
        samples: &[
            Member::new(0x100000, 0x2ced86df),
            Member::new(0x100000, 0x970851ab),
            Member::new(0x100000, 0x0840cbc4),
            Member::new(0x80000, 0x0a548948),
        ],
    },
];

// Only Europe/Asia v6. Never silently fall back to a different board ROM.
pub(crate) const MVS_EUR: Member = Member::new(0x20000, 0x91b64be3);
pub(crate) const SM1: Member = Member::new(0x20000, 0x94416d67);
pub(crate) const SFIX: Member = Member::new(0x20000, 0xc2ea0cfd);

pub(crate) fn identify(game: &Archive<'_>) -> Result<&'static Set, String> {
    let mut candidates = SETS.iter().filter(|set| game.contains(set.program));
    match (candidates.next(), candidates.next()) {
        (Some(set), None) => Ok(set),
        (None, _) => Err("unsupported MVS parent program".into()),
        _ => Err("multiple MVS parent programs".into()),
    }
}
