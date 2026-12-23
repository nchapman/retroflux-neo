# SPDX-License-Identifier: MIT
"""Socket layout selection with generated metadata only."""

import unittest

import mvs_catalog as catalog


class CartridgeTest(unittest.TestCase):
    def setUp(self):
        self.chips = [(1, 0x100000, 1), (2, 0x20000, 2), (3, 0x100000, 3),
                      (3, 0x100000, 4), (4, 0x20000, 5), (5, 0x100000, 6)]
        self.bios = [{'name': 'board', 'merge': 'board'}]
        self.reg = dict(catalog.CALLBACKS, hardware=catalog.BASE, players='2',
                        flags='BDF_GAME_WORKING | BDF_CLONE')
        self.video = {'width': '304', 'height': '224'}

    def select(self):
        rom = [{'size': str(n), 'crc': f'{crc:08x}'} for _, n, crc in self.chips]
        self.media = rom + self.bios
        return catalog.select(self.reg, self.video, self.media, self.chips, self.bios)

    def test_full_clone_identifies_each_region(self):
        self.assertEqual(self.select(), ([(0x100000, 1)], (0x20000, 2),
                                         [(0x100000, 3), (0x100000, 4)],
                                         (0x20000, 5), [(0x100000, 6)], []))
        self.media[0]['crc'] = 'ffffffff'
        self.assertIsNone(catalog.select(self.reg, self.video, self.media, self.chips, self.bios))

    def test_split_samples_preserve_region_order_and_require_safe_strides(self):
        self.chips.extend([(6, 0x80000, 7), (6, 0x80000, 8)])
        self.assertEqual(self.select()[-2:], ([(0x100000, 6)], [(0x80000, 7), (0x80000, 8)]))
        self.chips.append((5, 0x100000, 9))
        self.assertIsNone(self.select())
        self.chips[-1] = (6, 0x100000, 9)
        self.assertIsNone(self.select())

    def test_literal_registration_ignores_bios_and_rejects_ambiguity(self):
        text = '''struct BurnDriver Demo = {
            "parent", NULL, NULL, NULL, "1994", "Title, // not a comment", NULL, "A", "B",
            NULL, NULL, NULL, NULL, BDF_GAME_WORKING, 2, HARDWARE_A | HARDWARE_B, 0, 0,
            NULL, RomInfo, RomName, NULL, NULL, NULL, NULL, Input, DIP,
            Start, Exit, Frame, Draw, Scan, NULL, 256, 320, 240, 4, 3
        };'''
        board = text.replace('BDF_GAME_WORKING', 'BDF_BOARDROM')
        record = catalog.registrations({'parent'}, board + text + text)['parent']
        self.assertEqual(record['hardware'], 'HARDWARE_A | HARDWARE_B')
        self.assertEqual((record['inputs'], record['init'], record['scan']), ('Input', 'Start', 'Scan'))
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            catalog.registrations({'parent'}, text + text.replace('Start', 'OtherStart'))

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
                previous = self.reg[key]
                self.reg[key] = value
                self.assertIsNone(self.select())
                self.reg[key] = previous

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
        for change in ('7 | BRF_SND', '1 | BRF_OPT', 'OTHER'):
            self.assertFalse(dict(catalog.sockets(array.replace('1 | BRF_ESS | BRF_PRG', change))))


if __name__ == '__main__':
    unittest.main()
