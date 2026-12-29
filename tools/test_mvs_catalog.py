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
                        init='NeoInit', exit='NeoExit', scan='NeoScan',
                        inputs='neogeoInputInfo', dips='neogeoDIPInfo',
                        flags='BDF_GAME_WORKING | BDF_CLONE')
        self.video = {'width': '304', 'height': '224'}

    def select(self):
        self.media = [dict(size=str(n), **({'crc': f'{crc:08x}'} if crc else {}))
                      for _, n, crc in self.chips] + self.bios
        return self.layout()

    def layout(self, name='demo', **options):
        return catalog.select(name, self.video, self.media, self.chips, self.bios, **options)

    def wiring(self, name='demo', **changes):
        return catalog.wiring(name, dict(self.reg, **changes))

    def test_full_clone_identifies_each_region(self):
        self.assertEqual(self.select(), dict(
            program=[(0x100000, 1)], overlay=[], fixed=[(0x20000, 2)],
            sprites=[(0x100000, 3), (0x100000, 4)], sound=[(0x20000, 5)],
            samples=[(0x100000, 6)], delta=[], unused=[]))
        self.media[0]['crc'] = 'ffffffff'
        self.assertIsNone(self.layout())

    def test_only_a_game_with_its_own_bios_may_omit_the_shared_one(self):
        self.select()
        self.media = self.media[:-1]
        self.assertIsNone(self.layout())
        self.assertIsNotNone(self.layout('irrmaze'))

    def test_chips_the_board_never_uses_are_listed_unless_undumped(self):
        self.chips += [(0, 0x2000, 7), (0, 0x200, 0)]
        self.assertEqual(self.select()['unused'], [(0x2000, 7)])

    def test_text_and_samples_can_be_absent(self):
        self.chips = [chip for chip in self.chips if chip[0] not in (2, 5)]
        layout = self.select()
        self.assertEqual((layout['fixed'], layout['samples']), ([], []))

    def test_an_sma_program_counts_as_program(self):
        self.chips.insert(0, (9, 0x40000, 7))
        self.assertEqual(self.select()['program'], [(0x40000, 7), (0x100000, 1)])

    def test_split_samples_preserve_region_order_and_require_safe_strides(self):
        self.chips.extend([(6, 0x80000, 7), (6, 0x80000, 8)])
        layout = self.select()
        self.assertEqual((layout['samples'], layout['delta']),
                         ([(0x100000, 6)], [(0x80000, 7), (0x80000, 8)]))
        self.chips.append((6, 0x100000, 9))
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
        for index, size in [(0, 0), (0, catalog.MAX_PROGRAM + 64), (1, 64), (2, 65), (4, 64),
                            (5, 0x8000000), (5, 65)]:
            with self.subTest(index=index, size=size):
                previous = self.chips[index]
                self.chips[index] = (previous[0], size, previous[2])
                self.assertIsNone(self.select())
                self.chips[index] = previous
        self.chips.extend((5, 64, crc) for crc in range(7, 66))
        self.assertIsNone(self.select())

    def test_chips_loaded_again_go_over_the_program(self):
        self.chips += [(1, 0x20000, 7), (1, 0x20000, 8)]
        self.select()
        layout = self.layout(overlays=2)
        self.assertEqual((layout['program'], layout['overlay']),
                         ([(0x100000, 1)], [(0x20000, 7), (0x20000, 8)]))
        self.chips[-1] = (1, 0x200000, 8)
        self.select()
        self.assertIsNone(self.layout(overlays=2))

    def test_a_chip_after_a_gap_in_its_role_is_never_used(self):
        self.chips.append((1, 0x20000, 7))
        layout = self.select()
        self.assertEqual((layout['program'], layout['unused']), ([(0x100000, 1)], [(0x20000, 7)]))

    def test_each_board_feature_becomes_a_field(self):
        self.assertEqual(self.wiring(), {})
        for flags, fields in [
                ('SWAPP', {'placement': 'Placement::ExchangeHalves'}),
                ('SWAPC | HARDWARE_SNK_ALTERNATE_TEXT',
                 {'wiring': 'Wiring::Exchanged', 'alternate_text': 'true'}),
                ('CMC50 | HARDWARE_SNK_ENCRYPTED_M1', {'wiring': 'Wiring::Cmc50'}),
                ('TRACKBALL', {'panel': 'Panel::Trackball'})]:
            with self.subTest(flags=flags):
                hardware = f'{catalog.BASE} | HARDWARE_SNK_{flags}'
                self.assertEqual(self.wiring(hardware=hardware), fields)
        self.assertEqual(self.wiring(init='garouInit'), {'board': 'Board::Garou'})
        self.assertEqual(self.wiring(init='BurningfpInit'), {'placement': 'Placement::Bytes'})
        self.assertEqual(self.wiring(init='aof2aInit'), {})

    def test_a_dedicated_board_needs_its_encryption(self):
        board = f'{catalog.CARTRIDGE} | {catalog.DEDICATED}'
        encrypted = board + ' | HARDWARE_SNK_CMC50 | HARDWARE_SNK_ENCRYPTED_M1'
        self.assertEqual(self.wiring(hardware=encrypted), {'wiring': 'Wiring::Dedicated'})
        self.assertIsNone(self.wiring(hardware=board))
        self.assertIsNone(self.wiring(hardware=f'{encrypted} | {catalog.SYSTEM}'))

    def test_reject_unmodeled_profiles(self):
        sound = catalog.BASE + ' | HARDWARE_SNK_'
        for key, value in [('hardware', catalog.BASE + ' | OTHER'), ('inputs', 'Analog'),
                           ('hardware', 'HARDWARE_PREFIX_CARTRIDGE'),
                           ('hardware', sound + 'CMC50'), ('hardware', sound + 'ENCRYPTED_M1'),
                           ('hardware', sound + 'SWAPC | HARDWARE_SNK_CMC42'),
                           ('dips', 'Home'), ('init', 'OtherInit'), ('exit', 'OtherExit'),
                           ('scan', 'OtherScan'), ('players', '4'), ('flags', 'BDF_CLONE')]:
            with self.subTest(field=key, value=value):
                self.assertIsNone(self.wiring(**{key: value}))

    def test_unofficial_games_need_a_comparison_first(self):
        flags = 'BDF_GAME_WORKING | BDF_HOMEBREW'
        self.assertIsNone(self.wiring(flags=flags))
        self.assertEqual(self.wiring('neopong', flags=flags), {})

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
        self.assertEqual(dict(catalog.sockets(array.replace('1 | BRF_ESS | BRF_PRG', '0 | BRF_OPT'))),
                         {'testRomInfo': [(0, 0x20000, 0xaabbccdd)]})
        for change in ('7 | BRF_SND', '1 | BRF_OPT', 'OTHER'):
            self.assertFalse(dict(catalog.sockets(array.replace('1 | BRF_ESS | BRF_PRG', change))))

    def test_shared_chip_lists_need_a_comparison_first(self):
        source = '\n'.join([
            '#define PROGRAM \\',
            '    { "a", 0x20000, 0xaabbccdd, 1 | BRF_ESS | BRF_PRG }, /* program */',
            '#define ALL PROGRAM',
            'static struct BurnRomInfo %sRomDesc[] = {',
            '    ALL',
            '};'])
        self.assertFalse(dict(catalog.sockets(source % 'demo')))
        self.assertEqual(dict(catalog.sockets(source % 'mslug2t')),
                         {'mslug2tRomInfo': [(1, 0x20000, 0xaabbccdd)]})


if __name__ == '__main__':
    unittest.main()
