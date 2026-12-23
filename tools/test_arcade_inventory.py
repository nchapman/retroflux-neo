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

    @patch('subprocess.check_output', return_value=b'abc blob 3\none\ndef blob 4\ntwo!\n')
    def test_batch_reader_leaves_absent_paths_unresolved(self, git):
        sources = list(tool.driver_sources('checkout', {'b.cpp', None, 'a.cpp'}))
        self.assertEqual(sources, [('a.cpp', 'one'), ('b.cpp', 'two!')])
        self.assertNotIn(b'None', git.call_args.kwargs['input'])

    def test_registration_identity_and_dependency_fields(self):
        text = '''struct BurnDriver Demo = {
            "parent", NULL, NULL, NULL, "1994", "Title, // not a comment", NULL, "A", "B",
            NULL, NULL, NULL, NULL, BDF_GAME_WORKING, 2, HARDWARE_A | HARDWARE_B, 0, 0,
            NULL, RomInfo, RomName, NULL, NULL, NULL, NULL, Input, DIP,
            Start, Exit, Frame, Draw, Scan, NULL, 256, 320, 240, 4, 3
        };'''
        result = tool.inventory(DAT, LABELS, [])
        other = text.replace('BDF_GAME_WORKING', 'BDF_BOARDROM')
        tool.attach_sources(result, [('demo/board.cpp', other + text + text)])
        parent = result['entries'][-1]
        self.assertEqual(parent['media']['rom'], [{'size': '32', 'crc': '012345ab'}])
        record = parent['registration']
        self.assertEqual(record['hardware'], 'HARDWARE_A | HARDWARE_B')
        self.assertEqual((record['inputs'], record['init'], record['scan']), ('Input', 'Start', 'Scan'))
        self.assertEqual(result['unresolved_registrations'], ['board', 'child'])
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            tool.attach_sources(result, [('demo/board.cpp', text.replace('Start', 'OtherStart'))])

    def test_variant_groups_do_not_transfer_catalog_coverage(self):
        result = tool.inventory(DAT, LABELS, [PARENT])
        board, child, parent = result['entries']
        child['sourcefile'] = parent['sourcefile']
        for row in (child, parent, board):
            row['registration'] = dict.fromkeys(tool.FIELDS, 'Demo')
        tool.attach_variants(result)
        group, = result['variants']
        self.assertEqual(group['drivers'], ['child', 'parent'])
        self.assertEqual(group['coverage'], {'missing': 1, 'catalogued': 1})
        child['registration']['inputs'] = 'Other'
        tool.attach_variants(result)
        self.assertEqual(result['counts']['registration_variants'], 2)
        self.assertEqual(result['counts']['variants_without_catalog'], 1)

    def test_bios_and_external_sample_chains_stop_at_dependencies(self):
        result = tool.inventory(DAT, LABELS, [])
        tool.attach_media_chains(result)
        board, child, parent = result['entries']
        self.assertEqual(child['romof_chain'], ['parent', 'board'])
        self.assertEqual(child['sampleof_chain'], ['sounds'])
        self.assertEqual(result['counts']['drivers_with_bios_dependency'], 2)
        board['romof'] = 'child'
        with self.assertRaisesRegex(ValueError, 'cyclic romof'):
            tool.attach_media_chains(result)

    def test_include_closure_handles_cycles_search_order_and_conditional_branches(self):
        dirs = tool.include_dirs('CORE_DIR := $(MAIN_FBNEO_DIR)/cpu\n'
                                 'INCLUDE_DIRS := $(CORE_DIR) \\\n $(MAIN_FBNEO_DIR)/other')
        self.assertEqual(dirs, ['src/cpu', 'src/other'])
        files = {'src/drv/a.cpp', 'src/drv/b.h', 'src/cpu/b.h', 'src/cpu/c.h'}
        source = '''/* #include "unused.h" */
        #include "b.h"
        #include <b.h>
        #if FEATURE
        #include "missing.h"
        #endif
        #include HEADER
        '''
        root = 'src/drv/a.cpp'
        graph = {root: tool.include_edges(root, source, files, dirs),
                 'src/drv/b.h': {'includes': ['src/cpu/c.h']},
                 'src/cpu/b.h': {'includes': []},
                 'src/cpu/c.h': {'includes': [root]}}
        self.assertEqual(graph[root]['includes'], ['src/cpu/b.h', 'src/drv/b.h'])
        self.assertEqual(graph[root]['unresolved'], ['"missing.h"', 'HEADER'])
        self.assertEqual(tool.reachable(root, graph), sorted(files - {root}))
        with self.assertRaisesRegex(ValueError, 'unsupported'):
            tool.include_dirs('INCLUDE_DIRS := $(UNKNOWN_DIR)')

    def test_reject_inconsistent_metadata(self):
        for entries in [[PARENT, PARENT], [('board', 32, 0)], [('unknown', 32, 0)],
                        [('parent', 32, 0)], [('parent', 31, PARENT[2])]]:
            with self.subTest(entries=entries), self.assertRaises(ValueError):
                tool.inventory(DAT, LABELS, entries)
        with self.assertRaisesRegex(ValueError, 'unresolved romof'):
            tool.inventory(DAT.replace(b'romof="board"', b'romof="other"'), LABELS, [])
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            tool.inventory(DAT.replace(b'name="board"', b'name="parent"'), LABELS, [])

    def test_namco_adapter_follows_first_program_socket_and_declared_size(self):
        table = '''const fn small(crc: u32) -> Member {
    Member::new(2048, crc)
}
pub(super) const SETS: &[Set] = &[
    Set {
        id: "parent",
        program: &[small(0x012345ab), large(0xfedcba98)],
    },
];'''
        self.assertEqual(list(tool.rust_entries(table, 'pac')), [('parent', 2048, PARENT[2])])
        with self.assertRaisesRegex(ValueError, '--catalog'):
            list(tool.rust_entries(table.replace('small(0x', 'other(0x'), 'pac'))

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
