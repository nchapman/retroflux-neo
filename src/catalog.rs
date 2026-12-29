//! MVS cartridge identities from FBNeo 88e7f4a5, d_neogeo.cpp. See docs/reference.md.

use crate::media::Member;
use crate::mvs::Panel;

/// How the program chips appear in the 68000's address space.
#[derive(Clone, Copy)]
pub(crate) enum Placement {
    Linear,
    ExchangeHalves,
    /// The first two chips supply alternate words.
    Interleaved,
    /// The first two chips supply alternate bytes.
    Bytes,
    /// The first chip is inside an SMA and fills the end of the first bank.
    Sma,
}

/// How the sprite chips are wired or scrambled.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wiring {
    Direct,
    /// Two address lines trade places.
    Exchanged,
    /// Scrambled, and holding the text layer. `Cmc50` also scrambles sound.
    Cmc42,
    Cmc50,
    /// A one-game JAMMA board: a CMC50 behind further scrambling.
    Dedicated,
    /// Prototype boards: four chips, each supplying one bit plane.
    Planes,
}

/// Cartridge hardware or scrambling peculiar to a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Board {
    Standard,
    Link,
    FatalFury2,
    Kof98,
    MetalSlugX,
    /// Its coin switches are only wired to the gambling port.
    VLiner,
    Kof99,
    Garou,
    Garouh,
    MetalSlug3,
    MetalSlug3a,
    Kof2000,
    Kof2002,
    Matrimelee,
    MetalSlug4,
    Rotd,
    Pnyaa,
    Samsho5,
    Samsh5sp,
    MetalSlug5,
    Svc,
    Kof2003,
    Kof2003h,
}

pub(crate) struct Set {
    pub id: &'static str,
    pub board: Board,
    pub placement: Placement,
    pub wiring: Wiring,
    /// The controls this game was built for.
    pub panel: Panel,
    pub alternate_text: bool,
    pub width: usize,
    /// Replaces the motherboard's system ROM.
    pub bios: Option<Member>,
    pub program: &'static [Member],
    /// Added chips that take over the start of the program, in order.
    pub overlay: &'static [Member],
    pub fixed: Option<Member>,
    pub sprites: &'static [Member],
    pub sound: Member,
    // Includes the unused Power Spikes II chips on pbobblen.
    // An undumped chip has no CRC and reads as zeros.
    pub samples: &'static [Member],
    pub delta: &'static [Member],
    /// Chips an archive may include, but which aren't emulated.
    pub unused: &'static [Member],
}

/// A cartridge without scrambling or protection.
pub(crate) const PLAIN: Set = Set {
    id: "",
    board: Board::Standard,
    placement: Placement::Linear,
    wiring: Wiring::Direct,
    panel: Panel::Standard,
    alternate_text: false,
    width: 320,
    bios: None,
    program: &[],
    overlay: &[],
    fixed: None,
    sprites: &[],
    sound: Member::new(0, 0),
    samples: &[],
    delta: &[],
    unused: &[],
};

mod sets;
use sets::SETS;

// d_neogeo.cpp neogeoRomDesc: original MVS BIOS positions 0..=14, then the
// Universe BIOS versions that FBNeo runs on MVS hardware, 19..=31. The index
// here is also the snapshot tag, so only ever append.
pub(crate) const SYSTEM_ROMS: [(&str, Member); 28] = [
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
    ("universe-4.0", Member::new(0x20000, 0xa7aab458)),
    ("universe-3.3", Member::new(0x20000, 0x24858466)),
    ("universe-3.2", Member::new(0x20000, 0xa4e8b9b3)),
    ("universe-3.1", Member::new(0x20000, 0x0c58093f)),
    ("universe-3.0", Member::new(0x20000, 0xa97c89a9)),
    ("universe-2.3", Member::new(0x20000, 0x27664eb5)),
    ("universe-2.3-alt", Member::new(0x20000, 0x601720ae)),
    ("universe-2.2", Member::new(0x20000, 0x2d50996a)),
    ("universe-2.1", Member::new(0x20000, 0x8dabf76b)),
    ("universe-2.0", Member::new(0x20000, 0x0c12c2ad)),
    ("universe-1.3", Member::new(0x20000, 0xb24b44a0)),
    ("universe-1.2", Member::new(0x20000, 0x4fa698e9)),
    ("universe-1.2-alt", Member::new(0x20000, 0xe19d3ce9)),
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

/// The chips every neogeo.zip must hold, with FBNeo's names for them. Its
/// other BIOS positions are optional (neogeoRomDesc, BRF_OPT).
pub(crate) const REQUIRED_SYSTEM_ROMS: [(&str, Member); 3] = [
    ("sp-s3.sp1", SYSTEM_ROMS[0].1),
    ("sm1.sm1", SM1),
    ("sfix.sfix", SFIX),
];

// retro_common.cpp neogeo_bioses, in search order.
const BIOS_REGIONS: [&[u8]; 4] = [
    &[0, 1, 2, 11],
    &[3, 4, 5, 6, 7],
    &[8, 9, 10, 12, 13, 14],
    &[15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27],
];

pub(crate) fn is_universe(index: u8) -> bool {
    BIOS_REGIONS[3].contains(&index)
}

/// The BIOS to run when `wanted` may be absent: another from its region if
/// there is one, otherwise the default. FBNeo also starts from its default.
pub(crate) fn available_bios(wanted: u8, members: &[Member]) -> u8 {
    let region = BIOS_REGIONS
        .into_iter()
        .find(|region| region.contains(&wanted));
    std::iter::once(&wanted)
        .chain(region.unwrap_or_default())
        .copied()
        .find(|&index| members.contains(&SYSTEM_ROMS[usize::from(index)].1))
        .unwrap_or(0)
}

impl Set {
    fn sockets(&self) -> impl Iterator<Item = Member> {
        self.program
            .iter()
            .chain(self.sprites)
            .chain(self.samples)
            .chain(self.delta)
            .chain(self.overlay)
            .copied()
            .chain(self.fixed)
            .chain([self.sound])
            .chain(self.bios)
            .filter(|m| m.crc != 0)
    }
}

// Some cartridges share P1 even though their graphics, sound or later
// program sockets differ. Match the complete self-contained archive.
pub(crate) fn identify(members: &[Member]) -> Result<&'static Set, String> {
    // Homebrew can use the same data twice, so count the copies as well.
    let count = |chip| members.iter().filter(|&&m| m == chip).count();
    let mut candidates = SETS.iter().filter(|set| {
        let unused: usize = set.unused.iter().map(|&m| count(m).min(1)).sum();
        members.len() == set.sockets().count() + unused
            && set
                .sockets()
                .all(|m| count(m) == set.sockets().filter(|&n| n == m).count())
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

    /// System ROMs for one BIOS position, running the given 68000 program. The
    /// default BIOS is always present and stops at once if it isn't the one.
    pub(crate) fn firmware(index: usize, program: &[u16]) -> Vec<u8> {
        // SSP 0x0010_ff00, PC 0x00c0_0080, low byte first.
        let mut bios = vec![0x10, 0, 0, 0xff, 0xc0, 0, 0x80, 0];
        bios.resize(0x80, 0);
        bios.extend(program.iter().flat_map(|word| word.to_le_bytes()));
        firmware_with(index, [bios, vec![0x76], vec![0; 64]])
    }

    /// One BIOS position and its sound and text ROM, in chip byte order.
    pub(crate) fn firmware_with(index: usize, [bios, sound, text]: [Vec<u8>; 3]) -> Vec<u8> {
        let mut chips = vec![
            generated(SYSTEM_ROMS[index].1, bios),
            generated(SM1, sound),
            generated(SFIX, text),
        ];
        if index != 0 {
            chips.push(generated(SYSTEM_ROMS[0].1, vec![0xff; 64]));
        }
        fixture(&chips.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    #[test]
    fn an_absent_bios_gives_way_to_its_region_and_then_to_the_default() {
        let run = |wanted: u8, present: &[usize]| {
            let members: Vec<_> = present.iter().map(|&i| SYSTEM_ROMS[i].1).collect();
            available_bios(wanted, &members)
        };
        assert_eq!(run(6, &[0, 3, 6]), 6);
        assert_eq!(run(6, &[0, 5, 4, 8]), 4);
        assert_eq!(run(12, &[0, 11, 14, 13]), 13);
        assert_eq!(run(11, &[0, 2, 3]), 0);
        assert_eq!(run(15, &[0, 27, 20, 1]), 20);
        assert_eq!(run(8, &[0, 1, 3, 15]), 0);
    }

    #[test]
    fn every_bios_belongs_to_exactly_one_region() {
        let mut listed: Vec<_> = BIOS_REGIONS.concat();
        listed.sort_unstable();
        assert!(listed.into_iter().eq(0..SYSTEM_ROMS.len() as u8));
    }

    #[test]
    fn a_chip_used_twice_must_be_present_twice() {
        let set = SETS.iter().find(|set| set.id == "ngfrog").unwrap();
        assert_eq!(set.sprites[2], set.sprites[3]);
        let mut members: Vec<_> = set.sockets().collect();
        assert_eq!(identify(&members).unwrap().id, "ngfrog");
        let copy = members.iter().position(|m| *m == set.sprites[2]).unwrap();
        members[copy] = members[0];
        assert!(identify(&members).is_err());
        members.remove(copy);
        assert!(identify(&members).is_err());
    }

    #[test]
    fn a_second_trackball_bios_does_not_replace_the_default() {
        let set = SETS.iter().find(|set| set.id == "irrmaze").unwrap();
        let alternate = Member::new(0x20000, 0x02bf4426);
        let mut chips = vec![generated(alternate, vec![0x22; 2])];
        chips.extend(set.sockets().map(|m| generated(m, vec![0x11; 2])));
        let game = fixture(&chips.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let bus = crate::mvs::ProgramBus::load(&game, &firmware(0, &[0x4e71])).unwrap();
        assert_eq!(bus.read_word(0), Some(0x1111));

        let mut members: Vec<_> = set.sockets().chain([alternate]).collect();
        members.push(alternate);
        assert!(identify(&members).is_err());
        members.pop();
        members.retain(|&m| Some(m) != set.bios);
        assert!(identify(&members).is_err());
    }

    #[test]
    fn an_undumped_chip_is_neither_required_nor_accepted() {
        let set = SETS.iter().find(|set| set.id == "dragonsh").unwrap();
        assert_eq!(set.samples[0].crc, 0);
        let mut members: Vec<_> = set.sockets().collect();
        assert!(!members.contains(&set.samples[0]));
        assert_eq!(identify(&members).unwrap().id, "dragonsh");
        members.push(set.samples[0]);
        assert!(identify(&members).is_err());
    }

    #[test]
    fn chips_the_board_never_uses_are_optional() {
        let set = SETS.iter().find(|set| !set.unused.is_empty()).unwrap();
        let mut members: Vec<_> = set.sockets().collect();
        assert_eq!(identify(&members).unwrap().id, set.id);
        members.push(set.unused[0]);
        assert_eq!(identify(&members).unwrap().id, set.id);
        members.push(set.unused[0]);
        assert!(identify(&members).is_err());
    }

    #[test]
    fn complete_cartridges_have_distinct_identities_and_consistent_socket_sizes() {
        for set in SETS {
            let mut members: Vec<_> = set.sockets().collect();
            members.reverse();
            assert_eq!(identify(&members).unwrap().id, set.id);
            assert!(members.len() <= 60);
            assert!(members.iter().map(|m| m.size).sum::<usize>() < 128 * 1024 * 1024);
            assert!(
                members
                    .iter()
                    .all(|m| m.size > 0 && m.size.is_multiple_of(64))
            );
            let program = set.program.iter().map(|m| m.size).sum::<usize>();
            assert!(program <= 0x2000000);
            assert!(set.overlay.iter().map(|m| m.size).sum::<usize>() <= program);
            assert!((0x10000..=0x80000).contains(&set.sound.size));
            // Only a CMC can serve text from the sprite chips. Some bootlegs
            // have one and still add a text chip.
            let cmc = matches!(
                set.wiring,
                Wiring::Cmc42 | Wiring::Cmc50 | Wiring::Dedicated
            );
            assert!(set.fixed.is_some() || cmc, "{}", set.id);
            assert_eq!(set.wiring == Wiring::Dedicated, set.bios.is_some() && cmc);
            let planes = set.wiring == Wiring::Planes;
            assert!(!planes || set.sprites.len().is_multiple_of(4));
            assert!(
                set.fixed
                    .is_none_or(|m| matches!(m.size, 0x10000 | 0x20000))
            );
            assert!(matches!(set.width, 304 | 320));
            assert!(set.samples.iter().all(|m| m.size <= set.samples[0].size));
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
            let other = members.iter().rposition(|m| *m != members[0]).unwrap();
            members[0] = members[other];
            assert!(identify(&members).is_err());
            members.pop();
            assert!(identify(&members).is_err());
        }
    }
}
