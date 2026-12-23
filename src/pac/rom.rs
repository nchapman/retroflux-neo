//! Fixed-ROM sockets from d_pacman.cpp; provenance and terms in pac.rs.
use super::{Boot, Sound, Video, Wiring, sets::SETS};
use crate::media::{Archive, Member};

pub(super) struct Set<'a> {
    pub id: &'static str,
    pub wiring: Wiring,
    pub program: &'a [Member],
    pub graphics: &'a [Member],
    pub proms: [Member; 4],
    pub pld: Option<Member>,
}

pub(super) const fn proms(color: u32, lookup: u32, wave: u32, timing: u32) -> [Member; 4] {
    [
        Member::new(32, color),
        Member::new(256, lookup),
        Member::new(256, wave),
        Member::new(256, timing),
    ]
}

impl Set<'_> {
    fn required(&self) -> impl Iterator<Item = &Member> {
        self.program
            .iter()
            .chain(self.graphics)
            .chain(&self.proms[..3])
    }

    fn optional(&self) -> impl Iterator<Item = Member> {
        std::iter::once(self.proms[3]).chain(self.pld)
    }

    pub(super) fn matches(&self, members: &[Member]) -> bool {
        let optional = self.optional().filter(|m| members.contains(m)).count();
        members.len() == self.program.len() + self.graphics.len() + 3 + optional
            && self.required().all(|socket| members.contains(socket))
    }

    pub(super) fn assemble(&self, archive: &mut Archive<'_>) -> Result<Boot, String> {
        let [color, lookup, wave, _] = self.proms;
        for chip in self.optional() {
            if archive.contains(chip) {
                archive.read(chip)?;
            }
        }
        // DrvLoad follows descriptor order and leaves unpopulated sockets zeroed.
        let mut region = |sockets: &[Member], len| -> Result<Vec<u8>, String> {
            let mut data = Vec::with_capacity(len);
            for &member in sockets {
                data.extend(archive.read(member)?);
            }
            data.resize(len, 0);
            Ok(data)
        };
        let program = region(self.program, self.wiring.map.program_len())?;
        let graphics = region(self.graphics, 0x2000)?;
        let video = Video::new(&graphics, &archive.read(color)?, &archive.read(lookup)?);
        Ok(Boot::new(
            self.id,
            self.wiring,
            program,
            video,
            Sound::new(archive.read(wave)?),
        ))
    }
}

impl Boot {
    pub(crate) fn try_load(archive: &mut Archive<'_>) -> Result<Option<Self>, String> {
        let members = archive.members();
        let mut matches = SETS.iter().filter(|s| s.matches(members));
        match (matches.next(), matches.next()) {
            (None, _) => Ok(None),
            (Some(set), None) => set.assemble(archive).map(Some),
            _ => Err("ambiguous Namco board ZIP".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_complete_layout_is_unique_with_any_subset_of_optional_chips() {
        for set in SETS {
            let size = set.program.iter().map(|m| m.size).sum::<usize>();
            let capacity = set.wiring.map.program_len();
            assert!(size <= capacity && size > capacity - 0x4000);
            assert_eq!(set.graphics.iter().map(|m| m.size).sum::<usize>(), 0x2000);
            let mut sockets: Vec<_> = set.required().copied().collect();
            sockets.reverse();
            let required = sockets.len();
            for mask in 0..(1 << set.optional().count()) {
                sockets.truncate(required);
                for (bit, chip) in set.optional().enumerate() {
                    if mask & (1 << bit) != 0 {
                        sockets.push(chip);
                    }
                }
                for (i, m) in sockets.iter().enumerate() {
                    assert!(!sockets[..i].contains(m));
                }
                let ids: Vec<_> = SETS
                    .iter()
                    .filter(|s| s.matches(&sockets))
                    .map(|s| s.id)
                    .collect();
                assert_eq!(ids, [set.id]);
            }
            sockets.remove(0);
            assert!(!set.matches(&sockets));
        }
    }
}
