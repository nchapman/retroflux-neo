# SPDX-License-Identifier: MIT
"""CPS-1 catalog selection using synthetic socket metadata only."""

import re
import unittest

import cps1_catalog as catalog


class ProfileTest(unittest.TestCase):
    def setUp(self):
        reg = dict(hardware='HARDWARE_CAPCOM_CPS1', players='2', inputs='InputInfo',
                   dips='BaseDIPInfo', init='DrvInit', exit='DrvExit', frame='Cps1Frame',
                   redraw='CpsRedraw', scan='CpsAreaScan', zip='NULL', disk_info='NULL',
                   disk_name='NULL', sample_info='NULL', sample_name='NULL')
        self.parent = dict(name='sf2', registration=reg, video={'width': '384'})
        self.row = dict(name='region', cloneof='sf2', romof='sf2', kind='clone', sampleof=None,
                        disks=0, samples=0, video=self.parent['video'], manufacturer='Capcom',
                        upstream_status='good', registration=dict(reg, dips='RegionDIPInfo',
                                                                flags='BDF_GAME_WORKING | BDF_CLONE'))
        self.config = ('CPS_B_17', 'mapper_STF29', '0', 'NULL')
        table = '''static struct BurnDIPInfo BaseDIPList[] = {
            {0x1b, 0xff, 0xff, 0x00, NULL },
            {0x1c, 0xff, 0xff, 0x03, NULL },
            {0x1d, 0xff, 0xff, 0x60, NULL },
            {0x1d, 0x01, 0x40, 0x00, "Off" },
        };'''
        self.dips = catalog.defaults(table + table.replace('Base', 'Region').replace('Off', 'No'))

    def compatible(self, config=None):
        return catalog.compatible(self.row, self.parent, {'region': config or self.config}, self.dips)

    def test_regional_dip_labels_need_identical_defaults(self):
        self.assertEqual(self.compatible(), 'B17')
        self.dips['RegionDIPInfo'][1] = ('0x1c', '0x04')
        self.assertIsNone(self.compatible())
        self.dips.clear()
        self.assertIsNone(self.compatible())

    def test_reject_nonstandard_board_and_callbacks(self):
        for i, value in [(0, 'CPS_B_21_DEF'), (0, 'CPS_B_06'), (0, 'CPS_B_16'), (1, 'mapper_OTHER'),
                         (2, '1'), (3, 'Custom')]:
            config = list(self.config)
            config[i] = value
            self.assertIsNone(self.compatible(tuple(config)))
        for key, value in [('players', '3'), ('inputs', 'OtherInputInfo'), ('init', 'OtherInit'),
                           ('frame', 'RasterFrame'), ('hardware', 'OTHER'),
                           ('flags', 'BDF_GAME_WORKING | BDF_CLONE | BDF_HACK')]:
            with self.subTest(field=key):
                reg = self.row['registration']
                previous, reg[key] = reg[key], value
                self.assertIsNone(self.compatible())
                reg[key] = previous

    def test_alternate_six_button_harness_is_explicit(self):
        self.parent['registration']['inputs'] = 'Sf2InputInfo'
        self.row['registration']['inputs'] = 'Sf2ueInputInfo'
        self.assertEqual(self.compatible(), 'B17')
        self.parent['registration']['inputs'] = 'OtherInputInfo'
        self.assertIsNone(self.compatible())

    def test_ambiguous_configuration(self):
        line = '{ "region", CPS_B_17, mapper_STF29, 0, NULL },'
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            catalog.configurations('ConfigTable[] = {' + 2 * line + '};', {'region'})


class SocketTest(unittest.TestCase):
    def setUp(self):
        roles = ([(catalog.LANE, 0x20000)] * 4 + [(catalog.WORD, 0x80000)]
                 + [(catalog.TILE, 0x80000)] * 4 + [(catalog.SOUND, 0x10000)]
                 + [(catalog.SAMPLE, 0x20000)] * 2 + [(catalog.OPTIONAL, 0x117)] * 7)
        self.chips = [(str(i), size, i, role) for i, (role, size) in enumerate(roles, 1)]
        self.shared = self.chips[-7:-2]

    def select(self, chips=None):
        chips = chips or self.chips
        media = [dict(name=name, size=str(n), crc=f'{crc:08x}') for name, n, crc, _ in chips]
        self.media = media
        return catalog.select('ffight', chips, self.shared, media)

    def test_literal_arrays_only(self):
        chip = '{ "p", 0x20000, 0x12345678, BRF_ESS | BRF_PRG | CPS1_68K_PROGRAM_BYTESWAP },'
        self.assertEqual(catalog.sockets(chip), [('p', 0x20000, 0x12345678, catalog.LANE)])
        self.assertIsNone(catalog.sockets(chip + 'EXTRA'))

    def test_validate_complete_dat_including_optional_members(self):
        result = self.select()
        self.assertEqual(result['tail'], (0x80000, 5))
        self.assertEqual(result['optional'], [(0x117, 18), (0x117, 19)])
        for index, key in [(0, 'crc'), (4, 'size'), (5, 'name'), (12, 'crc'), (-1, 'crc')]:
            with self.subTest(index=index, key=key):
                self.select()
                self.media[index][key] = 'wrong'
                self.assertIsNone(catalog.select('ffight', self.chips, self.shared, self.media))
        self.select()
        self.media.reverse()
        self.assertIsNone(catalog.select('ffight', self.chips, self.shared, self.media))
        self.assertIsNone(catalog.select('ffight', self.chips, self.shared, self.media[:-1]))

    def test_alternate_byte_banks_preserve_socket_order(self):
        parts = [(str(i), 0x20000, i, catalog.LANE) for i in range(20, 24)]
        tiles = [(str(i), 0x20000, i, catalog.TILE) for i in range(24, 40)]
        chips = self.chips[:4] + parts + tiles + self.chips[9:]
        layout = self.select(chips)
        self.assertEqual(len(layout['lanes']), 8)
        self.assertIsNone(layout['tail'])
        self.assertEqual(layout['tiles'], [(0x20000, i) for i in range(24, 40)])
        self.assertIsNone(self.select(chips[:8] + chips[9:]))

    def test_undumped_pld_has_no_loadable_identity(self):
        self.chips[-2] = ('18', 0x117, 0, catalog.NODUMP)
        self.assertIsNone(self.select())
        self.media[-2] = dict(name='18', size='279', status='nodump')
        layout = catalog.select('ffight', self.chips, self.shared, self.media)
        self.assertEqual(layout['optional'], [(0x117, 19)])

    def test_reject_unsupported_layout_even_if_dat_agrees(self):
        for index, size, role in [(0, 0x80000, catalog.WORD), (4, 0x20000, catalog.LANE),
                                  (7, 0x20000, catalog.TILE), (9, 0x10000, catalog.SAMPLE),
                                  (10, 0x40000, catalog.SAMPLE), (-1, 0x117, catalog.SOUND)]:
            with self.subTest(index=index):
                chips = self.chips.copy()
                name, _, crc, _ = chips[index]
                chips[index] = (name, size, crc, role)
                self.assertIsNone(self.select(chips))
        self.assertIsNone(self.select(self.chips[:-1]))
        self.assertIsNone(self.select(self.chips[:5] + self.chips[6:]))
        self.chips[1] = ('2', 0x20000, 1, catalog.LANE)
        self.assertIsNone(self.select())

    def test_alias_requires_identical_order_and_wiring(self):
        layout = self.select()
        seen = {}
        self.assertTrue(catalog.register(seen, 'a', 'ffight', 'B04', layout))
        self.assertFalse(catalog.register(seen, 'b', 'ffight', 'B04', layout))
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            catalog.register(seen, 'c', 'ffight', 'B05', layout)
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            catalog.register(seen, 'd', 'ffight', 'B04', dict(layout, lanes=layout['lanes'][::-1]))


class CatalogTest(unittest.TestCase):
    def test_committed_variants_and_parent_indices(self):
        path = catalog.arcade.ROOT / 'src/cps'
        parents = re.findall(r'^        id: "(\w+)",', (path / 'catalog.rs').read_text(), re.M)
        self.assertEqual(tuple(parents), catalog.PARENTS)
        text = (path / 'variants.rs').read_text()
        ids = re.findall(r'^        id: "(\w+)",', text, re.M)
        self.assertEqual(len(ids), 41)
        self.assertEqual(len(set(ids)), len(ids))
        self.assertFalse(set(ids).intersection(parents))
        self.assertTrue({'ffightj', 'sf2en', 'sf2j17', 'ghoulsu', 'striderua', '1941j'} <= set(ids))
        self.assertFalse({'ffightjh', 'sf2jla', 'sf2jc', 'sf2ly', 'striderj'} & set(ids))
        self.assertEqual(text.count('Member::new(0x40000,'), 24)
        self.assertEqual(text.count('.with_kick_port(0x1fd)'), 3)
        self.assertTrue({'sf2ue', 'sf2ee', 'sf2ef'} <= set(ids))
        self.assertNotIn('0x00000000', text)


if __name__ == '__main__':
    unittest.main()
