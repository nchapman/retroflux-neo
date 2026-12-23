# SPDX-License-Identifier: MIT
"""Synthetic metadata tests; no FBNeo checkout or games required."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import arcade_inventory as tool


DAT = b'''<datafile>
  <game name="parent" romof="board" sourcefile="demo/board.cpp">
    <rom size="32" crc="012345ab"/><driver status="good"/>
  </game>
  <game name="child" cloneof="parent" romof="parent" sampleof="sounds">
    <rom size="32" crc="012345ab"/><sample/><disk/><driver status="preliminary"/>
  </game>
  <game name="board" isbios="yes"/>
</datafile>'''
LABELS = b'''| name   | title    | hardware |
| parent | A | B    | Test     |
| child  | B        | Test     |
| parent | Other    | Test     |
'''
PARENT = ('parent', 32, 0x012345ab)


class InventoryTest(unittest.TestCase):
    @patch('subprocess.check_output', return_value=b'wrong\n')
    def test_wrong_revision_stops_before_metadata(self, git):
        with self.assertRaisesRegex(ValueError, tool.PIN):
            tool.upstream(Path('checkout'))
        git.assert_called_once()

    def test_separate_bios_and_clone_without_inheriting_support(self):
        result = tool.inventory(DAT, LABELS, [PARENT])
        board, child, parent = result['entries']
        self.assertEqual(result['counts'], dict(entries=3, bios=1, drivers=2, parents=1,
                         clones=1, catalogued=1, missing=1, cloneof=1, romof=2, sampleof=1))
        self.assertEqual(result['families']['Test'], {'catalogued': 1, 'missing': 1})
        self.assertEqual(board['rust_catalog'], 'dependency')
        self.assertIsNone(board['family'])
        self.assertEqual(child['rust_catalog'], 'missing')
        self.assertEqual(child['upstream_status'], 'preliminary')
        self.assertEqual(child['cloneof'], parent['name'])
        self.assertEqual(child['romof'], parent['name'])
        self.assertEqual(parent['romof'], board['name'])
        self.assertEqual(child['sampleof'], 'sounds')
        self.assertEqual(result['external_sample_sets'], ['sounds'])
        self.assertEqual((child['disks'], child['samples']), (1, 1))
        self.assertEqual(parent['program_member'], {'size': 32, 'crc': '012345ab'})

    def test_reject_inconsistent_metadata(self):
        for entries in [[PARENT, PARENT], [('board', 32, 0)], [('unknown', 32, 0)],
                        [('parent', 32, 0)], [('parent', 31, PARENT[2])]]:
            with self.subTest(entries=entries), self.assertRaises(ValueError):
                tool.inventory(DAT, LABELS, entries)
        with self.assertRaisesRegex(ValueError, 'unresolved romof'):
            tool.inventory(DAT.replace(b'romof="board"', b'romof="other"'), LABELS, [])
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            tool.inventory(DAT.replace(b'name="board"', b'name="parent"'), LABELS, [])

    def test_catalog_export(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / 'catalog.tsv'
            path.write_text('parent\t32\t012345AB\n')
            self.assertEqual(list(tool.catalog_entries(path)), [PARENT])
            path.write_text('parent\n')
            with self.assertRaisesRegex(ValueError, 'line 1'):
                list(tool.catalog_entries(path))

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
        self.assertEqual(list(tool.rust_entries(table, 'mvs')), [PARENT])
        cps = '[Member::new(0x20, high), Member::new(0x20, low)]\n' + table.replace(
            'program: &[Member::new(0x20, 0x012345ab)', 'lanes: &[pair(0x012345ab, 0xffffffff)')
        self.assertEqual(list(tool.rust_entries(cps, 'cps1')), [PARENT])
        for changed in [table.replace('program:', 'unknown:'), table.replace('];', '    OTHER,\n];')]:
            with self.assertRaisesRegex(ValueError, '--catalog'):
                list(tool.rust_entries(changed, 'mvs'))


if __name__ == '__main__':
    unittest.main()
