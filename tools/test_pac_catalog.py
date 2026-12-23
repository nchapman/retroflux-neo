# SPDX-License-Identifier: MIT
"""Pac-Man catalog selection with synthetic registrations and socket identities."""

import unittest

import pac_catalog as catalog


DRIVER = '''struct BurnDriver BurnDrvtest = {
    "test", NULL, NULL, NULL, "1980", "Title", NULL, "Maker", "System",
    NULL, NULL, NULL, NULL,
    BDF_GAME_WORKING | BDF_ORIENTATION_VERTICAL | BDF_ORIENTATION_FLIPPED,
    1, HARDWARE_PACMAN, GBF_ACTION, 0,
    NULL, testRomInfo, testRomName, NULL, NULL, NULL, NULL, DrvInputInfo, TestDIPInfo,
    puckmanInit, DrvExit, DrvFrame, DrvDraw, DrvScan, &DrvRecalc, 0x200,
    224, 288, 3, 4
};'''
TABLES = '''static INT32 puckmanInit() { return DrvInit(StandardMap, NULL, PACMAN); }
static struct BurnInputInfo DrvInputList[] = {
    {"Start", BIT_DIGITAL, DrvJoy2 + 5, "start"},
    // {"Unused", BIT_DIGITAL, DrvJoy2 + 6, "unused"},
    {"A", BIT_DIPSWITCH, DrvDips + 2, "dip"},
    {"B", BIT_DIPSWITCH, DrvDips + 0, "dip"},
};
static struct BurnDIPInfo TestDIPList[] = {
    {0x01, 0xff, 0x3f, 0x31, NULL},
    {0x02, 0xff, 0xff, 0xef, NULL},
    {0x01, 0x01, 0x03, 0x02, "Alternate"},
};'''
PROGRAM = '1 | BRF_ESS | BRF_PRG'


class CatalogTest(unittest.TestCase):
    def setUp(self):
        self.chips = [(8192, PROGRAM), (8192, PROGRAM), (8192, '2 | BRF_GRA'),
                      (32, '3 | BRF_GRA'), (256, '3 | BRF_GRA'), (256, '4 | BRF_SND'),
                      (256, '0 | BRF_SND | BRF_OPT')]

    def fixture(self):
        roms, entries = [], []
        for i, (size, role) in enumerate(self.chips, 1):
            entries.append(f'{{"chip{i}", {size:#x}, {i:#x}, {role}}},')
            roms.append(dict(name=f'chip{i}', size=str(size), crc=f'{i:08x}'))
        text = TABLES + 'static struct BurnRomInfo testRomDesc[] = {\n' + '\n'.join(entries) + '\n};'
        row = dict(name='test', sourcefile=catalog.SOURCE, upstream_status='good',
                   video=dict(type='raster', orientation='vertical', width='224', height='288',
                              aspectx='3', aspecty='4'), media=dict(rom=roms, disk=[], sample=[]))
        return text + DRIVER, row

    def test_contact_indices_and_socket_order(self):
        text, row = self.fixture()
        self.assertEqual(list(catalog.select(text, [row])), [
            ('test', ('Standard', 'Maze', (0xef, 0, 0x31, 0)),
             ([(8192, 1), (8192, 2)], [(8192, 3)], (4, 5, 6, 7), None))])

    def test_second_window_can_be_partly_populated(self):
        self.chips.insert(2, (2048, PROGRAM))
        text, row = self.fixture()
        self.assertFalse(list(catalog.select(text, [row])))
        for init, function, board, panel in [('lizwizInit', 'WoodpekMap', 'Extended', 'Fire'),
                                             ('mspacmanbInit', 'MspacmanbMap', 'Daughter', 'Maze')]:
            changed = text.replace('puckmanInit', init).replace('StandardMap', function)
            if panel == 'Fire':
                changed = changed.replace('DrvInput', 'lizwizInput')
            (_, wiring, (program, _, _, _)), = catalog.select(changed, [row])
            self.assertEqual(wiring[:2], (board, panel))
            self.assertEqual(program[-1], (2048, 3))

    def test_fixed_daughterboard_preserves_optional_pld_identity(self):
        self.chips.insert(2, (8192, PROGRAM))
        self.chips.append((235, '0 | BRF_OPT'))
        text, row = self.fixture()
        text = text.replace('puckmanInit', 'mspacmanbInit').replace('StandardMap', 'MspacmanbMap')
        (_, _, layout), = catalog.select(text, [row])
        self.assertEqual(layout[-1], (235, 9))

    def test_reject_unmodeled_wiring_or_nonliteral_rows(self):
        text, row = self.fixture()
        for old, new in [('StandardMap', 'WoodpekMap'), ('NULL, PACMAN', 'decode, PACMAN'),
                         ('DrvInputInfo', 'eyesInputInfo'), ('DrvDraw', 'OtherDraw'),
                         ('0x01, 0xff', '0x00, 0xff'), ('DrvDips + 2', 'DrvDips + 4'),
                         ('0xef', 'DEFAULT'), ('"chip2"', 'CHIP_NAME'), ('0x31', '0x41')]:
            with self.subTest(change=new):
                self.assertFalse(list(catalog.select(text.replace(old, new), [row])))

    def test_reject_mismatch_or_unordered_dat(self):
        for field, value in [('name', 'other'), ('size', '4096'), ('crc', 'deadbeef')]:
            text, row = self.fixture()
            row['media']['rom'][0][field] = value
            self.assertFalse(list(catalog.select(text, [row])))
        text, row = self.fixture()
        row['media']['rom'].reverse()
        self.assertFalse(list(catalog.select(text, [row])))

    def test_reject_extra_media_wrong_roles_sizes_and_window_crossings(self):
        original = self.chips
        for chips in [original + [(235, '0 | BRF_OPT')], original[:-1],
                      original[:-2] + original[-2:][::-1], original[:2] + [(4096, '2 | BRF_GRA')] + original[3:],
                      [(8192, PROGRAM)] * 5 + original[2:], [(4096, PROGRAM)] + original]:
            with self.subTest(chips=chips):
                self.chips = chips
                text, row = self.fixture()
                text = text.replace('puckmanInit', 'lizwizInit').replace('StandardMap', 'WoodpekMap')
                self.assertFalse(list(catalog.select(text, [row])))

    def test_reject_duplicate_chips_registrations_and_archive_matches(self):
        text, row = self.fixture()
        self.assertFalse(list(catalog.select(text + DRIVER, [row])))
        alias = DRIVER.replace('"test"', '"alias"')
        self.assertFalse(list(catalog.select(text + alias, [row, dict(row, name='alias')])))
        row['media']['rom'][1]['crc'] = '00000001'
        self.assertFalse(list(catalog.select(text.replace('0x2, 1 |', '0x1, 1 |'), [row])))

    def test_committed_profiles(self):
        rust = (catalog.arcade.ROOT / 'src/pac/sets.rs').read_text()
        self.assertEqual(rust.count('id: "'), 61)
        self.assertEqual(rust.count('wiring: Wiring::STANDARD,'), 37)
        self.assertEqual(rust.count('map: Map::Extended,'), 4)
        self.assertEqual(rust.count('map: Map::Daughter,'), 12)
        self.assertEqual(rust.count('panel: Panel::Fire,'), 1)
        self.assertEqual(rust.count('pld: Some('), 2)
