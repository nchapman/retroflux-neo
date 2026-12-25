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

// d_neogeo.cpp neoMVSRomDesc, original MVS BIOS positions 0..14.
// The index is also the snapshot tag. Never substitute a different ROM.
pub(crate) const SYSTEM_ROMS: [(&str, Member); 15] = [
    ("asia-europe-v6", Member::new(0x20000, 0x91b64be3)),
    ("asia-europe-v5", Member::new(0x20000, 0x9036d879)),
    ("asia-europe-v3", Member::new(0x20000, 0xc7f2fa45)),
    ("usa-v5-2", Member::new(0x20000, 0xe72943de)),
    ("usa-v5-4", Member::new(0x20000, 0x62f021f4)),
    ("usa-v5-6", Member::new(0x20000, 0x2723a5b5)),
    ("usa-u4", Member::new(0x20000, 0x1179a30f)),
    ("usa-u3", Member::new(0x20000, 0x2025b7a2)),
    ("japan-v6", Member::new(0x20000, 0xf0e8f27d)),
    ("japan-v5", Member::new(0x20000, 0xacede59c)),
    ("japan-v3", Member::new(0x20000, 0x9fb0abe4)),
    ("mv1c-asia", Member::new(0x80000, 0x03cc9f6a)),
    ("mv1c-japan", Member::new(0x80000, 0x486cb450)),
    ("japan-j3", Member::new(0x20000, 0xdff6d41f)),
    ("japan-j3-alt", Member::new(0x20000, 0xfbc6d469)),
];

pub(crate) const BIOS_NAMES: [&str; SYSTEM_ROMS.len()] = {
    let mut names = [""; SYSTEM_ROMS.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = SYSTEM_ROMS[i].0;
        i += 1;
    }
    names
};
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
pub(crate) mod tests {
    use super::*;
    use crate::media::tests::{fixture, generated};

    /// A complete generated cartridge. Each socket is filled with its position
    /// in program, sprite, sample, delta, fixed, sound order, starting at one.
    pub(crate) fn cartridge(id: &str) -> Vec<u8> {
        cartridge_with(id, |index, _, size| vec![index as u8 + 1; size])
    }

    /// A complete generated cartridge. `fill` receives each socket's position
    /// in the order above, whether it is the last, and the bytes it can hold.
    pub(crate) fn cartridge_with(
        id: &str,
        fill: impl Fn(usize, bool, usize) -> Vec<u8>,
    ) -> Vec<u8> {
        let set = SETS.iter().find(|set| set.id == id).unwrap();
        let last = set.sockets().count() - 1;
        let chips: Vec<_> = set
            .sockets()
            .enumerate()
            .map(|(index, member)| generated(member, fill(index, index == last, member.size - 4)))
            .collect();
        fixture(&chips.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    /// System ROMs for one BIOS position, running the given 68000 program.
    pub(crate) fn firmware(index: usize, program: &[u16]) -> Vec<u8> {
        // SSP 0x0010_ff00, PC 0x00c0_0080, low byte first.
        let mut bios = vec![0x10, 0, 0, 0xff, 0xc0, 0, 0x80, 0];
        bios.resize(0x80, 0);
        bios.extend(program.iter().flat_map(|word| word.to_le_bytes()));
        firmware_with(index, [bios, vec![0x76], vec![0; 64]])
    }

    /// One BIOS position and its sound and text ROM, in chip byte order.
    pub(crate) fn firmware_with(index: usize, [bios, sound, text]: [Vec<u8>; 3]) -> Vec<u8> {
        fixture(&[
            &generated(SYSTEM_ROMS[index].1, bios),
            &generated(SM1, sound),
            &generated(SFIX, text),
        ])
    }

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
            // No entry has Delta-T chips yet; this guards the first one.
            assert!(set.delta.iter().all(|m| m.size == set.delta[0].size));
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
