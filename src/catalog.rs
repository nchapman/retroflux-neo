//! MVS cartridge identities from FBNeo 88e7f4a5, d_neogeo.cpp. See docs/reference.md.

use crate::media::Member;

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
    pub delta: &'static [Member],
}

mod sets;
use sets::SETS;

// Only Europe/Asia v6. Never silently fall back to a different board ROM.
pub(crate) const MVS_EUR: Member = Member::new(0x20000, 0x91b64be3);
pub(crate) const SM1: Member = Member::new(0x20000, 0x94416d67);
pub(crate) const SFIX: Member = Member::new(0x20000, 0xc2ea0cfd);

impl Set {
    fn sockets(&self) -> impl Iterator<Item = Member> {
        self.program
            .iter()
            .chain(self.sprites)
            .chain(self.samples)
            .chain(self.delta)
            .copied()
            .chain([self.fixed, self.sound])
    }
}

// Some cartridges share P1 even though their graphics, sound or later
// program sockets differ. Match the complete self-contained archive.
pub(crate) fn identify(members: &[Member]) -> Result<&'static Set, String> {
    let mut candidates = SETS.iter().filter(|set| {
        members.len() == set.sockets().count() && set.sockets().all(|m| members.contains(&m))
    });
    match (candidates.next(), candidates.next()) {
        (Some(set), None) => Ok(set),
        (None, _) => Err("unsupported or incomplete MVS cartridge".into()),
        _ => Err("ambiguous MVS cartridge".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_cartridges_have_distinct_identities_and_consistent_socket_sizes() {
        for set in SETS {
            let mut members: Vec<_> = set.sockets().collect();
            members.reverse();
            assert_eq!(identify(&members).unwrap().id, set.id);
            for (index, member) in members.iter().enumerate() {
                assert!(!members[..index].contains(member), "{}", set.id);
            }
            assert!(members.len() <= 64);
            assert!(members.iter().map(|m| m.size).sum::<usize>() < 64 * 1024 * 1024);
            assert!(
                members
                    .iter()
                    .all(|m| m.size > 0 && m.size.is_multiple_of(64))
            );
            assert!(set.program.iter().map(|m| m.size).sum::<usize>() <= 0x900000);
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
            members.push(Member::new(1, 0));
            assert!(identify(&members).is_err());
            members.pop();
            members[0] = members[1];
            assert!(identify(&members).is_err());
            members.pop();
            assert!(identify(&members).is_err());
        }
    }
}
