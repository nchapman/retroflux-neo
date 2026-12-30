# SPDX-License-Identifier: MIT
"""Check MVS selection and Lab capture settings using only public plans and synthetic responses."""

import json
from pathlib import Path
import subprocess
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import mvs_profile as profile


CONFIG = tomllib.loads((profile.ROOT / 'retroflux.toml').read_text())
SUITE = 'mvs-pilot-04'
CASE = 'mslug-mission1'
PRESET = json.loads((profile.ROOT / CONFIG['modes']['mvs']['presets']).read_bytes())


def workload(suite, case):
    bios = dict(name='neogeo.zip', path='/private-bios.zip', pin=dict(PRESET['firmware']['neogeo.zip']))
    return dict(schema='retroflux.workload.v2', project='retroflux-ng', cases=[dict(
        suite=suite, id=case, frames=4, content_id='a' * 64, recording_checksum='b' * 64,
        group='diagnostics', mode='mvs', candidate_options=['retroflux_ng_clock=verification'],
        reference_options={'reference-only': 'value'}, encoding='zstd', zip_member=None,
        recording='/private-recording', content='/private-cartridge.zip',
        native=dict(kind='intact_zip', single_pad=False, firmware=[bios]))])


class DriverTest(unittest.TestCase):
    def setUp(self):
        # Never read the developer's configured paths.
        read = Path.read_text

        def fixture(path):
            if path.name == 'retroflux.local.toml':
                raise AssertionError('Only Lab may read the private configuration')
            return read(path)

        self.enterContext(patch.object(Path, 'read_text', fixture))


class SelectionTest(DriverTest):
    def test_default_uses_each_diagnostic_suite(self):
        def lab(cmd, cwd, timeout=None):
            self.assertEqual(timeout, 600)
            self.assertEqual(cmd[:7], [*profile.LAB, '--local', 'retroflux.local.toml',
                                       'suite', 'workload', '--suite'])
            suite = cmd[7]
            self.assertEqual(cmd[8:], ['--v2', '--reject-shutdown', '--json'])
            plan = json.loads((cwd / CONFIG['suites'][suite]['plan']).read_bytes())
            return json.dumps(workload(suite, plan['cases'][0]['id']))

        with patch.object(subprocess, 'check_output', side_effect=lab) as export:
            batches = profile.workloads(profile.arguments([]), CONFIG)
        self.assertEqual(export.call_count, 14)
        # Acceptance repeats some of these routes, so it isn't profiled again.
        self.assertEqual([b['cases'][0]['suite'] for b in batches],
                         [name for name, suite in CONFIG['suites'].items()
                          if suite['group'] == 'diagnostics'])

    def test_resolve_one_case_and_validate_window_and_selection(self):
        with patch.object(subprocess, 'check_output', return_value=json.dumps(workload(SUITE, CASE))) as lab:
            args = profile.arguments(['--case', f'{SUITE}/{CASE}', '--first', '4'])
            self.assertEqual(len(profile.workloads(args, CONFIG)), 1)
            self.assertEqual(lab.call_args.args[0][-6:], [SUITE, '--v2', '--reject-shutdown', '--json', '--case', CASE])
            args.frames = 2
            with self.assertRaisesRegex(ValueError, 'window'):
                profile.workloads(args, CONFIG)
            lab.return_value = json.dumps(workload(SUITE, 'other'))
            with self.assertRaisesRegex(ValueError, 'registered'):
                profile.workloads(args, CONFIG)
        args.suite = 'unknown'
        with self.assertRaisesRegex(ValueError, 'No matching'):
            profile.selection(args, CONFIG, PRESET)

    def test_failed_export_never_falls_back(self):
        args = profile.arguments(['--case', CASE])
        error = subprocess.CalledProcessError(2, 'lab', stderr=b'native workload v1 cannot represent pinned firmware')
        with (patch.object(subprocess, 'check_output', side_effect=error) as lab,
              patch.object(subprocess, 'run') as other,
              self.assertRaises(subprocess.CalledProcessError)):
            profile.workloads(args, CONFIG)
        lab.assert_called_once()
        other.assert_not_called()

    def test_reject_wrong_schema_and_mvs_settings(self):
        args = profile.arguments(['--case', CASE])
        for field, value in [('schema', 'retroflux.workload.v1'), ('project', 'other'),
                             ('group', 'acceptance'), ('mode', 'aes'), ('candidate_options', []),
                             ('frames', True), ('zip_member', 'chip'), ('kind', 'member'),
                             ('single_pad', True), ('firmware', []), ('name', 'wrong.zip'),
                             ('size', 1), ('blake3', '0' * 64)]:
            batch = workload(SUITE, CASE)
            route = batch['cases'][0]
            native = route['native']
            bios = native['firmware'][0]
            next(obj for obj in [batch, route, native, bios, bios['pin']] if field in obj)[field] = value
            with (self.subTest(field=field), patch.object(subprocess, 'check_output', return_value=json.dumps(batch)),
                  self.assertRaises(ValueError)):
                profile.workloads(args, CONFIG)

    def test_public_plan_must_match_mvs_profile(self):
        for field in ('reference_options', 'firmware'):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, 'profile mismatch'):
                profile.selection(profile.arguments(['--case', CASE]), CONFIG, {**PRESET, field: None})

    def test_invalid_cli(self):
        for argv in [['--sample-sound'], ['--case', CASE, '--sample', '--sample-sound'],
                     ['--sample'], ['--compare'], ['--frames', '0'], ['--repeat', '0'],
                     ['--base', 'HEAD', '--trials', '1'], ['--first', '0'],
                     ['--case', CASE, '--sample', '--timing-only']]:
            with self.subTest(argv=argv), patch('sys.stderr'), self.assertRaises(SystemExit):
                profile.arguments(argv)


class CaptureTest(DriverTest):
    def setUp(self):
        super().setUp()
        self.output = Path(self.enterContext(tempfile.TemporaryDirectory())) / 'map'
        self.enterContext(patch('sys.stdout'))
        self.enterContext(patch.object(subprocess, 'check_output', side_effect=self.export))
        self.lab = self.enterContext(patch.object(subprocess, 'run', side_effect=self.capture))

    def export(self, cmd, cwd, timeout=None):
        suite = cmd[7]
        case, = json.loads((cwd / CONFIG['suites'][suite]['plan']).read_bytes())['cases']
        return json.dumps(workload(suite, case['id']))

    def capture(self, cmd, *, cwd, input, check, stdout):
        self.assertEqual(cwd, profile.ROOT)
        self.assertTrue(check)
        self.assertEqual(cmd[:8], [*profile.LAB, 'profile', 'capture', '--workload', '-',
                                   '--example', 'mvs_profile'])
        self.assertNotIn('--source', cmd)
        groups = json.loads((cwd / cmd[cmd.index('--drilldowns') + 1]).read_bytes())
        self.assertEqual(groups[0]['groups'], ['m68k.family', 'm68k.control', 'm68k.ea', 'bus.access'])
        self.assertNotIn('private-', str(cmd))
        self.payload = json.loads(input)
        self.assertEqual(self.payload['schema'], 'retroflux.workload.v2')
        self.assertNotIn('firmware', self.payload)
        for route in self.payload['cases']:
            self.assertEqual(route, workload(route['suite'], route['id'])['cases'][0])
        stage = cmd[cmd.index('--output') + 1]
        stage.mkdir()
        for name in ['index.html', 'capture.json', 'report.json', 'report.md']:
            (stage / name).write_text('report')
        if '--base' in cmd:
            (stage / 'base.json').write_text('base')

    def test_missing_report_is_not_published(self):
        def incomplete(cmd, **kwargs):
            self.capture(cmd, **kwargs)
            stage = cmd[cmd.index('--output') + 1]
            (stage / 'index.html').unlink()

        self.lab.side_effect = incomplete
        with self.assertRaisesRegex(ValueError, 'incomplete'):
            profile.main(['--case', CASE, '--output', str(self.output)])
        self.assertFalse(self.output.exists())

    def test_pass_all_diagnostics_in_plan_order_and_publish_once(self):
        argv = ['--compare', '--base', 'HEAD', '--timing-only', '--output', str(self.output)]
        profile.main(argv)
        self.lab.assert_called_once()
        cmd = self.lab.call_args.args[0]
        self.assertEqual(cmd[cmd.index('--base') + 1], 'HEAD')
        self.assertEqual(cmd[cmd.index('--trials') + 1], '3')
        self.assertIn('--timing-only', cmd)
        self.assertNotIn('--case', cmd)
        self.assertEqual([r['suite'] for r in self.payload['cases']],
                         [n for n, s in CONFIG['suites'].items() if s['group'] == 'diagnostics'])
        self.assertEqual(self.output.stat().st_mode & 0o077, 0)
        self.assertEqual((self.output / 'index.html').read_text(), 'report')
        self.assertEqual((self.output / 'report.md').read_text(), 'report')
        with self.assertRaisesRegex(ValueError, 'new output'):
            profile.main(argv)
        self.lab.assert_called_once()

    def test_sample_marker_is_selected_only_for_sound(self):
        for option in ['--sample', '--sample-sound']:
            with self.subTest(option=option):
                profile.main(['--case', f'{SUITE}/{CASE}', '--first', '2', '--frames', '3', option,
                              '--repeat', '18', '--output', str(self.output / option)])
                cmd = self.lab.call_args.args[0]
                self.assertIn('--sample', cmd)
                for flag, value in [('--case', CASE), ('--first', '2'), ('--frames', '3'), ('--repeat', '18')]:
                    self.assertEqual(cmd[cmd.index(flag) + 1], value)
                self.assertEqual('--sample-feature' in cmd, option == '--sample-sound')
                if option == '--sample-sound':
                    self.assertEqual(cmd[cmd.index('--sample-feature') + 1], 'sample-sound')

    def test_do_not_combine_suites_with_different_firmware(self):
        def changing_firmware(cmd, **kwargs):
            batch = json.loads(self.export(cmd, **kwargs))
            batch['cases'][0]['native']['firmware'][0]['path'] = f'/private-{cmd[7]}.zip'
            return json.dumps(batch)

        with (patch.object(subprocess, 'check_output', side_effect=changing_firmware),
              self.assertRaisesRegex(ValueError, 'firmware')):
            profile.main(['--output', str(self.output)])
        self.lab.assert_not_called()
        self.assertFalse(self.output.exists())

    def test_lab_failure_does_not_publish_partial_results(self):
        def fail(*args, **kwargs):
            self.capture(*args, **kwargs)
            raise subprocess.CalledProcessError(1, 'lab')

        self.lab.side_effect = fail
        with self.assertRaises(subprocess.CalledProcessError):
            profile.main(['--case', CASE, '--output', str(self.output)])
        self.assertFalse(self.output.exists())

    def test_source_edit_blocks_publication(self):
        source = self.output.parent / 'probe.rs'
        source.write_text('initial')

        def edit(*args, **kwargs):
            self.capture(*args, **kwargs)
            source.write_text('changed')

        self.lab.side_effect = edit
        with patch.object(Path, 'rglob', return_value=[source]), self.assertRaisesRegex(ValueError, 'sources changed'):
            profile.main(['--case', CASE, '--output', str(self.output)])
        self.assertFalse(self.output.exists())


if __name__ == '__main__':
    unittest.main()
