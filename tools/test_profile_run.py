# SPDX-License-Identifier: MIT
"""Exercise the MVS driver with public plans and synthetic Lab and worker responses."""

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import profile_run as profile


CONFIG = tomllib.loads((profile.ROOT / 'retroflux.toml').read_text())
SUITE = 'mvs-pilot-04'
CASE = 'mslug-mission1'


def workload(suite, case):
    return dict(schema='retroflux.workload.v1', project='retroflux-neo', cases=[dict(
        suite=suite, id=case, frames=4, content_id='a' * 64, recording_checksum='b' * 64,
        recording='private-recording', content='private-cartridge')])


def row(route, first=1):
    return dict(name=route['suite'] + '/' + route['id'], content_id=route['content_id'],
                recording_checksum=route['recording_checksum'], first=first, digest='c' * 64,
                ns=[1, 2, 3, 4], counters={'m68k.dispatch': [2, 0, 1, 0]})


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
        def lab(cmd, cwd, stderr):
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
        (root / lock).write_bytes(profile.compact(dict(plan=json.loads((root / plan).read_bytes()),
                                                      expected={CASE: pin})))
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


class PassTest(DriverTest):
    def setUp(self):
        super().setUp()
        self.batch = workload(SUITE, CASE)
        self.result = row(self.batch['cases'][0])
        self.calls = []

    def worker(self, cmd, *, stdout, input, **kwargs):
        expected = dict(self.batch, schema='retroflux.mvs-profile.v1',
                        firmware=str(profile.ROOT / 'private-bios.zip'))
        self.assertEqual(json.loads(input), self.batch if cmd[0] == 'binary' else expected)
        self.calls.append((cmd[0], cmd[2]))
        stdout.write(profile.compact(self.result) + b'\n')

    def test_reject_bad_rows(self):
        args = profile.arguments([])
        for change in [dict(name='other'), dict(first=2), dict(content_id='e' * 64),
                       dict(recording_checksum='f' * 64), dict(ns=[1, 2, 3]), dict(ns=[0] * 4),
                       dict(ns=[True] * 4), dict(digest='bad'), dict(counters={}),
                       dict(counters={'x': [-1] * 4})]:
            self.result = dict(row(self.batch['cases'][0]), **change)
            mode = 'summary' if 'counters' in change else 'time'
            with self.subTest(change=change), patch.object(subprocess, 'run', self.worker):
                with self.assertRaises(ValueError):
                    profile.measure(args, 'binary', mode, self.batch, {})
        for count in (0, 2):
            def emit(cmd, stdout, **kwargs):
                stdout.write((profile.compact(self.result) + b'\n') * count)
            with patch.object(subprocess, 'run', emit), self.assertRaisesRegex(ValueError, 'missing|Extra'):
                profile.measure(args, 'binary', 'time', self.batch, {})

    def test_digest_consistency(self):
        args = profile.arguments([])
        results = {}
        with patch.object(subprocess, 'run', self.worker):
            profile.measure(args, 'binary', 'time', self.batch, results)
            self.result['digest'] = 'd' * 64
            for mode in ('time', 'instrument'):
                with self.assertRaisesRegex(ValueError, 'digest changed'):
                    profile.measure(args, 'binary', mode, self.batch, results)

    def capture(self, argv, *, different_base=False):
        def output(cmd, **kwargs):
            if cmd[:2] == profile.LAB:
                return profile.compact(self.batch)
            return 'toolchain' if cmd[0] == 'rustc' else 'abcdef'

        def run(cmd, **kwargs):
            if cmd[0] in ('tar', 'git'):
                return
            if cmd[0] == 'cargo':
                self.assertIn('--locked', cmd)
                self.assertEqual(cmd[cmd.index('--example') + 1], 'mvs_profile')
                target = cmd[cmd.index('--target-dir') + 1]
                if target.name == 'sample-sound':
                    self.assertEqual(cmd[-2:], ['--features', 'sample-sound'])
                elif target.name == 'instrument':
                    self.assertEqual(cmd[-2:], ['--features', 'profile'])
                else:
                    self.assertNotIn('--features', cmd)
                return
            key = cmd[0].parents[2].name
            if different_base and key == 'target':
                self.result['digest'] = 'd' * 64
            else:
                self.result['digest'] = 'c' * 64
            self.worker([key, *cmd[1:]], **kwargs)

        with (tempfile.TemporaryDirectory() as tmp, patch.object(subprocess, 'run', run),
              patch.object(subprocess, 'check_output', output), patch('sys.stderr')):
            return profile.capture(profile.arguments(argv), Path(tmp))

    def test_reject_changed_sources_between_timing_and_counter_builds(self):
        original = profile.measure

        def edit_during_run(*args):
            original(*args)
            source.write_text("changed while collecting timings")

        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / 'probe.rs'
            source.write_text("initial")
            with (patch.object(profile, 'measure', edit_during_run),
                  patch.object(Path, 'rglob', return_value=[source]),
                  self.assertRaisesRegex(ValueError, 'sources changed')):
                self.capture(['--suite', SUITE, '--trials', '1'])

    def test_timing_only_paired(self):
        after, before = self.capture(['--base', 'HEAD', '--suite', SUITE, '--timing-only', '--trials', '2'])
        self.assertEqual(self.calls, [(key, 'time') for key in ['target', 'time', 'time', 'target']])
        self.assertEqual(before['pairing'], 'ab-ba')
        self.assertEqual(before['pair_id'], after['pair_id'])
        self.assertRegex(before['pair_id'], '^[a-f0-9]{64}$')
        self.assertEqual(before['cases'], after['cases'])
        self.assertEqual(len(after['cases'][0]['trials']), 2)
        self.assertNotIn(b'private-', profile.encode(after))

    def test_paired_digest_mismatch_stops_before_counters(self):
        with self.assertRaisesRegex(ValueError, 'digests differ'):
            self.capture(['--base', 'HEAD', '--suite', SUITE], different_base=True)
        self.assertEqual(len(self.calls), 2)

    def test_publish_private_pair_once(self):
        with (tempfile.TemporaryDirectory() as tmp, patch.object(subprocess, 'run') as lab,
              patch.object(profile, 'capture', return_value=({'cases': []}, {'cases': []})),
              patch('sys.stdout')):
            directory = Path(tmp) / 'outputs'
            argv = ['--compare', '--base', 'HEAD', '--output', str(directory)]
            profile.main(argv)
            self.assertEqual(directory.stat().st_mode & 0o077, 0)
            self.assertEqual(sorted(p.name for p in directory.iterdir()), ['base.json', 'capture.json'])
            self.assertEqual(lab.call_args.args[0], [*profile.LAB, 'profile', 'compare',
                             '--input', directory / 'capture.json', '--output', directory / 'report.json',
                             '--html', directory / 'index.html', '--base', directory / 'base.json'])
            with self.assertRaisesRegex(ValueError, 'new output'):
                profile.main(argv)

    def test_counters_and_sampling(self):
        after, base = self.capture(['--suite', SUITE, '--trials', '1'])
        self.assertIsNone(base)
        self.assertEqual(self.calls[-1], ('instrument', 'summary'))
        self.assertEqual(after['cases'][0]['counters'], self.result['counters'])
        self.assertEqual(after['drilldowns'][0]['groups'], ['m68k.family', 'm68k.control', 'm68k.ea', 'bus.access'])
        with patch.object(profile, 'sample', return_value=[{'frames': ['profile_window'], 'count': 1}]) as sample:
            after, _ = self.capture(['--case', CASE, '--sample', '--repeat', '8'])
        self.assertEqual(self.calls[-1], ('instrument', 'instrument'))
        self.assertEqual(sample.call_args.args[-3:], (1, None, 8))
        self.assertEqual(after['cases'][0]['stacks'], sample.return_value)

    def test_sound_sampling_uses_worker_marker_build_only_for_sampling(self):
        with patch.object(profile, 'sample', return_value=[{'frames': ['sound::profile_window'], 'count': 2}]) as sample:
            after, _ = self.capture(['--case', CASE, '--sample-sound'])
        self.assertEqual(sample.call_args.args[0].parents[2].name, 'sample-sound')
        self.assertEqual(after['cases'][0]['stacks'], sample.return_value)

    def test_large_capture_preserves_idle_buckets(self):
        report = {'schema': 'retroflux.profile.v1', 'cases': [{'counters': {'x': [0] * 500 + [1]}}]}
        with patch.object(profile, 'MAX_BYTES', 200):
            packed = json.loads(profile.encode(report))
        self.assertEqual(packed['schema'], 'retroflux.profile.v2')
        self.assertEqual(packed['cases'][0]['counters']['x'], {'runs': [500, 0, 1, 1]})


if __name__ == '__main__':
    unittest.main()
