# SPDX-License-Identifier: MIT
"""MVS inventory tests; no FBNeo checkout or games required."""

import unittest
from unittest.mock import patch

import mvs_inventory as tool


DAT = b'''<datafile>
  <game name="parent" sourcefile="neogeo/d_neogeo.cpp">
    <rom size="32" crc="012345ab"/><rom size="32" crc="ffffffff"/>
  </game>
  <game name="child" cloneof="parent" sourcefile="neogeo/d_neogeo.cpp"/>
  <game name="home" cloneof="parent" sourcefile="neogeo/d_neogeo.cpp">
    <rom size="32" crc="012345ab"/>
  </game>
  <game name="board" isbios="yes" sourcefile="neogeo/d_neogeo.cpp"/>
  <game name="other" sourcefile="other.cpp"/>
</datafile>'''
LABELS = b'''| name   | title    | hardware    |
| parent | A | B    | Neo Geo MVS |
| child  | B        | Neo Geo MVS |
| parent | Other    | Neo Geo MVS |
| home   | Home     | Neo Geo AES |
| board  | BIOS     | Neo Geo MVS |
| other  | Other    | Other       |
'''
PARENT = ('parent', 32, 0x012345ab)


class InventoryTest(unittest.TestCase):
    @patch('subprocess.check_output', return_value=b'wrong\n')
    def test_wrong_revision_stops_before_metadata(self, git):
        with self.assertRaisesRegex(ValueError, tool.PIN):
            tool.upstream('checkout', 'gamelist.txt')
        git.assert_called_once()

    def test_count_each_driver_once_without_inheriting_parent_coverage(self):
        result = tool.inventory(DAT, LABELS, [PARENT, ('home', 32, 0x012345ab)])
        self.assertEqual(result['Neo Geo MVS'], {
            'parents': dict(total=1, catalogued=1, missing=0),
            'clones': dict(total=1, catalogued=0, missing=1),
            'total': dict(total=2, catalogued=1, missing=1),
        })
        self.assertEqual(result['Other labels catalogued'], {'home': 'Neo Geo AES'})

    def test_reject_inconsistent_metadata(self):
        for entries in [[PARENT, PARENT], [('board', 32, 0)], [('unknown', 32, 0)],
                        [('parent', 32, 0xffffffff)], [('parent', 31, PARENT[2])]]:
            with self.subTest(entries=entries), self.assertRaises(ValueError):
                tool.inventory(DAT, LABELS, entries)
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            tool.inventory(DAT.replace(b'name="board"', b'name="parent"'), LABELS, [])
        with self.assertRaisesRegex(ValueError, 'conflicting'):
            tool.inventory(DAT, LABELS.replace(b'Geo MVS', b'Geo AES', 1), [])

    def test_committed_program_identities(self):
        keys = list(tool.rust_entries(tool.CATALOG.read_text(encoding='utf-8')))
        self.assertEqual(len({name for name, _, _ in keys}), 241)
        self.assertIn(('mslug', 0x200000, 0x08d8daa5), keys)

    def test_rust_program_key_not_arbitrary_id_or_crc(self):
        table = '''const SETS: &[Set] = &[
    Set {
        id: "parent",
        sound: Member::new(0x20, 0xffffffff),
        program: &[Member::new(0x20, 0x012345ab)],
    },
];
// id: "irrelevant",
'''
        self.assertEqual(list(tool.rust_entries(table)), [PARENT])
        for changed in [table.replace('program:', 'unknown:'), table.replace('];', '    OTHER,\n];')]:
            with self.assertRaisesRegex(ValueError, 'layout'):
                list(tool.rust_entries(changed))


if __name__ == '__main__':
    unittest.main()
