# SPDX-License-Identifier: MIT
"""Check MVS selection and Lab capture settings using only public plans and synthetic responses."""

import hashlib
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


def workload(suite, case):
    return dict(schema='retroflux.workload.v1', project='retroflux-ng', cases=[dict(
        suite=suite, id=case, frames=4, content_id='a' * 64, recording_checksum='b' * 64,
        recording='private-recording', content='private-cartridge')])


class DriverTest(unittest.TestCase):
    def setUp(self):
        # Never read the developer's configured paths.
        read = Path.read_text

        def fixture(path):
            if path.name == 'retroflux.local.toml':
                return '[paths.firmware]\n"neogeo.zip"="private-bios.zip"'
            return read(path)

        self.enterContext(patch.object(Path, 'read_text', fixture))


class SelectionTest(DriverTest):
    def test_default_uses_each_diagnostic_suite(self):
        def lab(cmd, cwd, stderr, timeout=None):
            self.assertEqual(timeout, 600)
            self.assertEqual(cmd[:7], [*profile.LAB, '--local', 'retroflux.local.toml',
                                       'suite', 'workload', '--suite'])
            suite, flag = cmd[7:]
            self.assertEqual(flag, '--json')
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
            self.assertEqual(lab.call_args.args[0][-4:], [SUITE, '--json', '--case', CASE])
            args.frames = 2
            with self.assertRaisesRegex(ValueError, 'window'):
                profile.workloads(args, CONFIG)
            lab.return_value = json.dumps(workload(SUITE, 'other'))
            with self.assertRaisesRegex(ValueError, 'registered'):
                profile.workloads(args, CONFIG)
        args.suite = 'unknown'
        with self.assertRaisesRegex(ValueError, 'No matching'):
            profile.selection(args, CONFIG)

    def test_only_firmware_limitation_uses_doctored_mvs_adapter(self):
        args = profile.arguments(['--case', CASE])
        error = subprocess.CalledProcessError(1, 'lab', stderr=b'native workload v1 cannot represent pinned firmware')
        batch = dict(workload(SUITE, CASE), schema='retroflux.mvs-profile.v1', firmware='private')
        with (patch.object(subprocess, 'check_output', side_effect=error),
              patch.object(subprocess, 'run') as doctor,
              patch.object(profile.mvs_workload, 'workload', return_value=batch) as adapter):
            self.assertEqual(profile.workloads(args, CONFIG), [batch])
            self.assertEqual(doctor.call_args.args[0][-3:], ['doctor', '--suite', SUITE])
            self.assertTrue(doctor.call_args.kwargs['check'])
            self.assertEqual(doctor.call_args.kwargs.get('timeout'), args.timeout)
            adapter.assert_called_once_with(profile.ROOT, CONFIG, SUITE, [CASE])
            doctor.side_effect = subprocess.CalledProcessError(2, 'doctor')
            with self.assertRaises(subprocess.CalledProcessError):
                profile.workloads(args, CONFIG)
            error.stderr = b'pin mismatch'
            with patch('sys.stderr'), self.assertRaises(subprocess.CalledProcessError):
                profile.workloads(args, CONFIG)
            self.assertEqual(adapter.call_count, 1)
            self.assertEqual(doctor.call_count, 2)

    def test_pinned_adapter_binds_whole_archive_and_rechecks_lock(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        suite = CONFIG['suites'][SUITE]
        plan = Path(suite['plan'])
        lock = Path(CONFIG['project']['workspace']) / suite['workspace'] / 'lock.json'
        for path in (plan, Path(CONFIG['modes']['mvs']['presets'])):
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).write_bytes((profile.ROOT / path).read_bytes())
        (root / lock).parent.mkdir(parents=True)
        pin = dict(shutdown=False, frames=4, recording_checksum='a' * 64, content='b' * 64)
        data = dict(plan=json.loads((root / plan).read_bytes()), expected={CASE: pin})
        (root / lock).write_text(json.dumps(data))
        (root / suite['pins']).write_text(''.join(
            f'{hashlib.sha256((root / file).read_bytes()).hexdigest()}  {file.as_posix()}\n'
            for file in (plan, lock)))
        error = subprocess.CalledProcessError(1, 'lab', stderr=b'native workload v1 cannot represent pinned firmware')
        args = profile.arguments(['--suite', SUITE, '--case', CASE])
        with (patch.object(profile, 'ROOT', root), patch.object(subprocess, 'run'),
              patch.object(subprocess, 'check_output', side_effect=error)):
            batch, = profile.workloads(args, CONFIG)
            self.assertEqual(batch['firmware'], str(root / 'private-bios.zip'))
            self.assertEqual(batch['cases'][0]['content'], str(root / lock.parent / 'roms/mslug.zip'))
            (root / lock).write_bytes(b'{}')
            with self.assertRaisesRegex(ValueError, 'pin mismatch'):
                profile.workloads(args, CONFIG)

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

    def export(self, cmd, cwd, stderr, timeout=None):
        suite = cmd[7]
        case, = json.loads((cwd / CONFIG['suites'][suite]['plan']).read_bytes())['cases']
        return json.dumps(workload(suite, case['id']))

    def capture(self, cmd, *, cwd, input, check, stdout):
        self.assertEqual(cwd, profile.ROOT)
        self.assertTrue(check)
        self.assertEqual(cmd[:8], [*profile.LAB, 'profile', 'capture', '--workload', '-',
                                   '--example', 'mvs_profile'])
        self.assertEqual(cmd[cmd.index('--source') + 1], 'examples/mvs_profile/transcript.rs')
        groups = json.loads((cwd / cmd[cmd.index('--drilldowns') + 1]).read_bytes())
        self.assertEqual(groups[0]['groups'], ['m68k.family', 'm68k.control', 'm68k.ea', 'bus.access'])
        self.assertNotIn('private-', str(cmd))
        self.payload = json.loads(input)
        self.assertEqual(self.payload['schema'], 'retroflux.mvs-profile.v1')
        self.assertEqual(self.payload['firmware'], str(cwd / 'private-bios.zip'))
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
        read = Path.read_text
        bios = iter(range(14))

        def changing_firmware(path):
            if path.name == 'retroflux.local.toml':
                return f'[paths.firmware]\n"neogeo.zip"="private-{next(bios)}.zip"'
            return read(path)

        with patch.object(Path, 'read_text', changing_firmware), self.assertRaisesRegex(ValueError, 'firmware'):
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
