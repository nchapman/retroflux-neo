//! StandardMap sockets from d_pacman.cpp; provenance and terms in pac.rs.
use super::{Boot, Sound, Video, sets::SETS};
use crate::media::{Archive, Member};

pub(super) struct Set<'a> {
    pub id: &'static str,
    pub program: &'a [Member],
    pub graphics: &'a [Member],
    pub proms: [Member; 4],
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

    pub(super) fn matches(&self, members: &[Member]) -> bool {
        let optional = members.contains(&self.proms[3]);
        members.len() == self.program.len() + self.graphics.len() + 3 + usize::from(optional)
            && self.required().all(|socket| members.contains(socket))
    }

    pub(super) fn assemble(&self, archive: &mut Archive<'_>) -> Result<Boot, String> {
        let [color, lookup, wave, timing] = self.proms;
        if archive.contains(timing) {
            archive.read(timing)?;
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
        let program = region(self.program, 0x4000)?;
        let graphics = region(self.graphics, 0x2000)?;
        let video = Video::new(&graphics, &archive.read(color)?, &archive.read(lookup)?);
        Ok(Boot::new(
            self.id,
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
    fn every_complete_layout_is_unique_with_or_without_timing_prom() {
        for set in SETS {
            assert!(set.program.iter().map(|m| m.size).sum::<usize>() <= 0x4000);
            assert_eq!(set.graphics.iter().map(|m| m.size).sum::<usize>(), 0x2000);
            let mut sockets: Vec<_> = set.required().copied().collect();
            sockets.reverse();
            for timing in [false, true] {
                if timing {
                    sockets.push(set.proms[3]);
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
