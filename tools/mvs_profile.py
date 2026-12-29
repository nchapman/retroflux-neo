# SPDX-License-Identifier: MIT
"""Select verified MVS diagnostics for Retroflux Lab profile capture."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import tomllib

import mvs_workload


ROOT = Path(__file__).resolve().parents[1]
LAB = ['sh', 'tools/lab.sh']


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--suite', help='registered MVS suite (default: all frozen diagnostics)')
    parser.add_argument('--case', help='unique plan ID or SUITE/ID')
    parser.add_argument('--first', type=int, default=1, help='one-based start frame (default: 1)')
    parser.add_argument('--frames', type=int, help='measured steps (default: through the end)')
    parser.add_argument('--trials', type=int, default=3, help='timing trials per build (default: 3)')
    parser.add_argument('--timeout', type=int, default=600, help='seconds per workload, doctor, timing or counting process')
    parser.add_argument('--timing-only', action='store_true', help='omit guest work counters')
    stack = parser.add_mutually_exclusive_group()
    stack.add_argument('--sample', action='store_true', help='sample the SDK thread for one --case')
    stack.add_argument('--sample-sound', action='store_true', help='sample active sound worker jobs for one --case')
    parser.add_argument('--repeat', type=int, default=12, help='sample window repetitions (default: 12)')
    parser.add_argument('--compare', action='store_true', help=argparse.SUPPRESS)
    parser.add_argument('--base', help='execute a trusted Git revision in alternating paired trials')
    parser.add_argument('--output', type=Path, help='new private directory (default: target/profiles/<id>)')
    args = parser.parse_args(argv)
    if (args.compare or args.base is not None) and not args.base:
        parser.error('profile:compare requires --base REV')
    if (args.sample or args.sample_sound) and (not args.case or args.timing_only):
        parser.error('sampling needs --case and cannot be used with --timing-only')
    if not (2 if args.base else 1) <= args.trials <= 64:
        parser.error('use 1–64 trials, at least two for a comparison')
    if args.first < 1 or (args.frames is not None and args.frames < 1) or args.timeout < 1:
        parser.error('frame numbers, lengths and timeouts must be positive')
    if not 1 <= args.repeat <= 1000:
        parser.error('use 1–1000 repetitions')
    return args


def selection(args, config):
    # Resolve a bare case ID without opening unrelated private workloads.
    selected = {}
    for name, suite in config['suites'].items():
        if (suite['mode'] != 'mvs' or suite['group'] != 'diagnostics'
                or suite.get('kind', 'frozen') != 'frozen'
                or args.suite not in (None, name)):
            continue
        plan = json.loads((ROOT / suite['plan']).read_bytes())
        ids = [case['id'] for case in plan['cases']]
        if not ids or len(ids) != len(set(ids)):
            raise ValueError(f'{name}: empty or duplicate plan cases')
        if args.case is not None:
            ids = [key for key in ids if args.case in (key, f'{name}/{key}')]
        if ids:
            selected[name] = ids
    if not selected:
        raise ValueError('No matching frozen MVS diagnostic; check --suite and --case')
    if args.case and len(selected) != 1:
        raise ValueError('Ambiguous --case; specify --suite')
    return selected


def workloads(args, config):
    batches = []
    for suite, ids in selection(args, config).items():
        command = [*LAB, '--local', 'retroflux.local.toml', 'suite', 'workload',
                   '--suite', suite, '--json']
        if args.case:
            command += ['--case', ids[0]]
        try:
            export = json.loads(subprocess.check_output(command, cwd=ROOT, stderr=subprocess.PIPE,
                                                        timeout=args.timeout))
        except subprocess.CalledProcessError as error:
            # The pinned Lab cannot represent BIOS-bearing plans. Only that
            # specific limitation permits the port's pin-checked MVS adapter.
            if b'native workload v1 cannot represent pinned firmware' not in (error.stderr or b''):
                if error.stderr:
                    print(error.stderr.decode(errors='replace'), file=sys.stderr)
                raise
            subprocess.run([*LAB, '--local', 'retroflux.local.toml', 'doctor', '--suite', suite],
                           cwd=ROOT, check=True, stdout=subprocess.DEVNULL, timeout=args.timeout)
            export = mvs_workload.workload(ROOT, config, suite, ids)
        else:
            if export['schema'] != 'retroflux.workload.v1' or any(r.get('zip_member') for r in export['cases']):
                raise ValueError(f'{suite}: expected a Lab workload with intact MVS archives')
            local = tomllib.loads((ROOT / 'retroflux.local.toml').read_text())
            export.update(schema='retroflux.mvs-profile.v1',
                          firmware=str(ROOT / local['paths']['firmware']['neogeo.zip']))
        routes = export['cases']
        if (export['schema'] != 'retroflux.mvs-profile.v1' or export['project'] != config['project']['name']
                or [(r['suite'], r['id']) for r in routes] != [(suite, key) for key in ids]):
            raise ValueError(f'{suite}: Lab workload does not match registered cases')
        for route in routes:
            count = route['frames']
            if type(count) is not int or args.first + (args.frames or 1) - 1 > count:
                raise ValueError(f"{suite}/{route['id']}: window exceeds {count} frames")
        batches.append(export)
    return batches


def sources():
    # A stable replay digest does not prove the builds used the same sources.
    files = [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock', ROOT / 'examples/mvs_profile.rs']
    for directory in (ROOT / 'src', ROOT / 'examples/mvs_profile'):
        files.extend(directory.rglob('*.rs'))
    return {path: hashlib.sha256(path.read_bytes()).digest() for path in files}


def main(argv=None):
    args = arguments(argv)
    directory = (args.output or ROOT / 'target/profiles' / secrets.token_hex(8)).absolute()
    if os.path.lexists(directory):
        raise ValueError('Choose a new output directory')
    config = tomllib.loads((ROOT / 'retroflux.toml').read_text())
    batches = workloads(args, config)
    # The worker takes one firmware path for all routes in the envelope.
    if any(batch['firmware'] != batches[0]['firmware'] for batch in batches):
        raise ValueError('MVS firmware changed between suites')
    routes = [route for batch in batches for route in batch['cases']]
    payload = json.dumps(dict(batches[0], cases=routes), allow_nan=False).encode()
    command = [*LAB, 'profile', 'capture', '--workload', '-', '--example', 'mvs_profile',
               '--source', 'examples/mvs_profile/transcript.rs', '--drilldowns', 'tools/mvs_drilldowns.json',
               '--trials', str(args.trials), '--timeout', str(args.timeout), '--first', str(args.first)]
    if args.case:
        command.extend(['--case', routes[0]['id']])
    if args.frames:
        command.extend(['--frames', str(args.frames)])
    if args.base:
        command.extend(['--base', args.base])
    if args.timing_only:
        command.append('--timing-only')
    if args.sample or args.sample_sound:
        command.extend(['--sample', '--repeat', str(args.repeat)])
    if args.sample_sound:
        command.extend(['--sample-feature', 'sample-sound'])

    # Publish only after the MVS source-stability check, never over old results.
    initial = sources()
    directory.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=directory.parent) as tmp:
        stage = Path(tmp) / 'results'
        subprocess.run([*command, '--output', stage], cwd=ROOT, input=payload,
                       stdout=subprocess.DEVNULL, check=True)
        if sources() != initial:
            raise ValueError('MVS sources changed during capture; repeat with a stable checkout')
        reports = ['capture.json', 'report.json', 'report.md', 'index.html']
        if args.base:
            reports.append('base.json')
        for name in reports:
            path = stage / name
            if path.is_symlink() or not path.is_file() or not path.stat().st_size:
                raise ValueError(f'Lab produced an incomplete capture: {name}')
        directory.mkdir(mode=0o700)
        for name in reports:
            os.link(stage / name, directory / name)
    print(directory / 'index.html')


if __name__ == '__main__':
    os.umask(0o077)
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError) as error:
        sys.exit(f'Profile failed: {error}')
