# SPDX-License-Identifier: MIT
"""Socket layout selection with generated metadata only."""

import unittest

import mvs_catalog as catalog


class CartridgeTest(unittest.TestCase):
    def setUp(self):
        self.chips = [(1, 0x100000, 1), (2, 0x20000, 2), (3, 0x100000, 3),
                      (3, 0x100000, 4), (4, 0x20000, 5), (5, 0x100000, 6)]
        self.bios = [{'name': 'board', 'merge': 'board'}]
        self.row = dict(registration=dict(catalog.CALLBACKS, hardware=catalog.BASE,
                                         players='2', flags='BDF_GAME_WORKING | BDF_CLONE'),
                        video={'width': '304', 'height': '224'})

    def select(self):
        rom = [{'size': str(n), 'crc': f'{crc:08x}'} for _, n, crc in self.chips]
        self.row['media'] = {'rom': rom + self.bios}
        return catalog.select(self.row, self.chips, self.bios)

    def test_full_clone_identifies_each_region(self):
        self.assertEqual(self.select(), ([(0x100000, 1)], (0x20000, 2),
                                         [(0x100000, 3), (0x100000, 4)],
                                         (0x20000, 5), [(0x100000, 6)]))
        self.row['media']['rom'][0]['crc'] = 'ffffffff'
        self.assertIsNone(catalog.select(self.row, self.chips, self.bios))

    def test_catalog_inventory_reads_all_committed_program_identities(self):
        path = catalog.arcade.ROOT / 'src/catalog/sets.rs'
        keys = list(catalog.arcade.rust_entries(path.read_text(), 'mvs'))
        self.assertEqual(len({name for name, _, _ in keys}), 130)
        self.assertIn(('mslug', 0x200000, 0x08d8daa5), keys)

    def test_reject_unsafe_lengths_and_counts(self):
        for index, size in [(0, 0), (0, 0x900040), (1, 64), (2, 65), (4, 64),
                            (5, 0x4000000), (5, 65)]:
            with self.subTest(index=index, size=size):
                previous = self.chips[index]
                self.chips[index] = (previous[0], size, previous[2])
                self.assertIsNone(self.select())
                self.chips[index] = previous
        self.chips.extend((5, 64, crc) for crc in range(7, 66))
        self.assertIsNone(self.select())

    def test_reject_unmodeled_profiles(self):
        for key, value in [('hardware', catalog.BASE + ' | OTHER'), ('inputs', 'Analog'),
                           ('dips', 'Home'), ('init', 'OtherInit'), ('players', '4')]:
            with self.subTest(field=key):
                previous = self.row['registration'][key]
                self.row['registration'][key] = value
                self.assertIsNone(self.select())
                self.row['registration'][key] = previous

    def test_reject_unmatched_pair_and_overlapping_sample_sockets(self):
        self.chips.append((5, 0x200000, 7))
        self.assertIsNone(self.select())
        self.chips.pop()
        self.chips.pop(3)
        self.assertIsNone(self.select())

    def test_skip_nonliteral_arrays_and_unsupported_chip_roles(self):
        array = '''static struct BurnRomInfo testRomDesc[] = {
            { "a", 0x20000, 0xaabbccdd, 1 | BRF_ESS | BRF_PRG }, // program
        };'''
        self.assertEqual(dict(catalog.sockets(array)), {'testRomInfo': [(1, 0x20000, 0xaabbccdd)]})
        for change in ('6 | BRF_SND', '1 | BRF_OPT', 'OTHER'):
            self.assertFalse(dict(catalog.sockets(array.replace('1 | BRF_ESS | BRF_PRG', change))))


if __name__ == '__main__':
    unittest.main()
