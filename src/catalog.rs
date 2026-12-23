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
    pub program: &'static [Member],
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
        program: &[Member::new(0x200000, 0x08d8daa5)],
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
        program: &[Member::new(0x80000, 0x6102ca14)],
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
    Set {
        id: "wjammers",
        sound: Member::new(0x20000, 0x52c23cfc),
        placement: Placement::Linear,
        program: &[Member::new(0x100000, 0x6692c140)],
        width: 304,
        fixed: Member::new(0x20000, 0x074b5723),
        sprites: &[
            Member::new(0x100000, 0xc7650204),
            Member::new(0x100000, 0xd9f3e71d),
            Member::new(0x100000, 0x40986386),
            Member::new(0x100000, 0x715e15ff),
        ],
        samples: &[
            Member::new(0x100000, 0xce8b3698),
            Member::new(0x100000, 0x659f9b96),
            Member::new(0x100000, 0x39f73061),
            Member::new(0x100000, 0x5dee7963),
        ],
    },
    Set {
        id: "samsho2",
        sound: Member::new(0x20000, 0x56675098),
        placement: Placement::ExchangeHalves,
        program: &[Member::new(0x200000, 0x22368892)],
        width: 320,
        fixed: Member::new(0x20000, 0x64a5cd66),
        sprites: &[
            Member::new(0x200000, 0x86cd307c),
            Member::new(0x200000, 0xcdfcc4ca),
            Member::new(0x200000, 0x7a63ccc7),
            Member::new(0x200000, 0x751025ce),
            Member::new(0x200000, 0x20d3a475),
            Member::new(0x200000, 0xae4c0a88),
            Member::new(0x200000, 0x2df3cbcf),
            Member::new(0x200000, 0x1ffc6dfa),
        ],
        samples: &[
            Member::new(0x200000, 0x37703f91),
            Member::new(0x200000, 0x0142bde8),
            Member::new(0x200000, 0xd07fa5ca),
            Member::new(0x100000, 0x24aab4bb),
        ],
    },
    Set {
        id: "blazstar",
        sound: Member::new(0x20000, 0xd31a3aea),
        placement: Placement::Linear,
        program: &[
            Member::new(0x100000, 0x183682f8),
            Member::new(0x200000, 0x9a9f4154),
        ],
        width: 304,
        fixed: Member::new(0x20000, 0xd56cb498),
        sprites: &[
            Member::new(0x400000, 0x84f6d584),
            Member::new(0x400000, 0x05a0cb22),
            Member::new(0x400000, 0x5fb69c9e),
            Member::new(0x400000, 0x0be028c4),
            Member::new(0x400000, 0x74bae5f8),
            Member::new(0x400000, 0x4e0700d2),
            Member::new(0x400000, 0x010ff4fd),
            Member::new(0x400000, 0xdb60460e),
        ],
        samples: &[
            Member::new(0x400000, 0x1b8d5bf7),
            Member::new(0x400000, 0x74cf0a70),
        ],
    },
];

// Only Europe/Asia v6. Never silently fall back to a different board ROM.
pub(crate) const MVS_EUR: Member = Member::new(0x20000, 0x91b64be3);
pub(crate) const SM1: Member = Member::new(0x20000, 0x94416d67);
pub(crate) const SFIX: Member = Member::new(0x20000, 0xc2ea0cfd);

pub(crate) fn identify(game: &Archive<'_>) -> Result<&'static Set, String> {
    let mut candidates = SETS.iter().filter(|set| game.contains(set.program[0]));
    match (candidates.next(), candidates.next()) {
        (Some(set), None) => Ok(set),
        (None, _) => Err("unsupported MVS parent program".into()),
        _ => Err("multiple MVS parent programs".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_parents_have_distinct_members_and_consistent_socket_sizes() {
        for set in SETS {
            let mut members = vec![set.sound, set.fixed];
            members.extend_from_slice(set.program);
            members.extend_from_slice(set.sprites);
            members.extend_from_slice(set.samples);
            for (index, member) in members.iter().enumerate() {
                assert!(!members[..index].contains(member), "{}", set.id);
            }
            assert_eq!(set.sound.size, 0x20000);
            assert_eq!(set.fixed.size, 0x20000);
            assert!(matches!(set.width, 304 | 320));
            assert!(set.samples.iter().all(|m| m.size <= set.samples[0].size));
            let (pairs, rest) = set.sprites.as_chunks::<2>();
            assert!(rest.is_empty() && !pairs.is_empty());
            for [a, b] in pairs {
                assert_eq!(a.size, b.size);
                assert!(a.size.is_multiple_of(64));
            }
            for other in SETS {
                if set.id != other.id {
                    assert!(!members.contains(&other.program[0]));
                }
            }
        }
    }
}
