# SPDX-License-Identifier: MIT
"""Capture frozen MVS diagnostics and ask Retroflux Lab for an offline report."""

import argparse
import hashlib
from itertools import groupby
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import tomllib

import mvs_workload
from profile_sample import sample


ROOT = Path(__file__).resolve().parents[1]
LAB = ['sh', 'tools/lab.sh']
MAX_BYTES = 32 * 1024 * 1024
DRILLDOWNS = [
    {'counter': 'm68k.dispatch', 'groups': ['m68k.family', 'm68k.control', 'm68k.ea', 'bus.access']},
    {'counter': 'video.sprite_rows', 'groups': ['video.rows']},
    {'counter': 'z80.dispatch', 'groups': ['z80.base', 'z80.ed', 'z80.cb']},
    {'counter': 'audio.samples', 'groups': ['audio.source']},
]


def arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--suite', help='registered MVS suite (default: all frozen diagnostics)')
    parser.add_argument('--case', help='unique plan ID or SUITE/ID')
    parser.add_argument('--first', type=int, default=1, help='one-based start frame (default: 1)')
    parser.add_argument('--frames', type=int, help='measured steps (default: through the end)')
    parser.add_argument('--trials', type=int, default=3, help='timing trials per build (default: 3)')
    parser.add_argument('--timeout', type=int, default=600, help='seconds per timing or counting process')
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
            export = json.loads(subprocess.check_output(command, cwd=ROOT, stderr=subprocess.PIPE))
        except subprocess.CalledProcessError as error:
            # The pinned Lab cannot represent BIOS-bearing plans. Only that
            # specific limitation permits the port's pin-checked MVS adapter.
            if b'native workload v1 cannot represent pinned firmware' not in (error.stderr or b''):
                if error.stderr:
                    print(error.stderr.decode(errors='replace'), file=sys.stderr)
                raise
            subprocess.run([*LAB, '--local', 'retroflux.local.toml', 'doctor', '--suite', suite],
                           cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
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
        # Keep each verified Lab envelope intact, including private input paths.
        batches.append(export)
    return batches


def build(source, target, kind):
    command = ['cargo', 'build', '--release', '--locked', '--quiet', '--example',
               'mvs_profile', '--target-dir', target]
    env = os.environ.copy()
    if kind == 'instrument':
        command.extend(['--features', 'profile'])
    elif kind in ('sample', 'sample-sound'):
        if kind == 'sample-sound':
            command.extend(['--features', 'sample-sound'])
        env.update(CARGO_PROFILE_RELEASE_DEBUG='1', CARGO_PROFILE_RELEASE_STRIP='none')
    subprocess.run(command, cwd=source, env=env, check=True)
    return target / 'release/examples/mvs_profile'


def build_base(commit, tmp):
    source = tmp / 'source'
    source.mkdir()
    archive = tmp / 'source.tar'
    subprocess.run(['git', 'archive', '--format=tar', '--output', archive, commit],
                   cwd=ROOT, check=True)
    subprocess.run(['tar', '-xf', archive, '-C', source], check=True)
    examples = source / 'examples'
    examples.mkdir(exist_ok=True)
    harness = ROOT / 'examples/mvs_profile.rs'
    shutil.copyfile(harness, examples / harness.name)
    support = harness.with_suffix('')
    if support.is_dir():
        shutil.copytree(support, examples / support.name, dirs_exist_ok=True)
    try:
        return build(source, tmp / 'target', 'time')
    except subprocess.CalledProcessError as error:
        raise ValueError(f'{commit}: choose a base compatible with the current mvs_profile '
                         'harness, including locked dev-dependencies') from error


def compact(value):
    return json.dumps(value, allow_nan=False, separators=(',', ':')).encode()


def series(values, length, minimum):
    return (isinstance(values, list) and len(values) == length
            and all(type(v) is int and minimum <= v < 2**53 for v in values))


def measure(args, binary, mode, batch, results):
    command = [binary, '--mode', mode, '--first', str(args.first)]
    if args.frames is not None:
        command += ['--frames', str(args.frames)]
    with tempfile.TemporaryFile() as stream:
        subprocess.run(command, cwd=ROOT, input=compact(batch) + b'\n', stdout=stream,
                       timeout=args.timeout, check=True)
        if stream.tell() > MAX_BYTES * 2:
            raise ValueError('Native output too large; shorten the window')
        stream.seek(0)
        for route in batch['cases']:
            name = f"{route['suite']}/{route['id']}"
            line = stream.readline()
            if not line:
                raise ValueError(f'{name}: missing {mode} row')
            row = json.loads(line)
            identity = {'name': name, 'first': args.first, 'content_id': route['content_id'],
                        'recording_checksum': route['recording_checksum']}
            if (not isinstance(row, dict) or type(row.get('first')) is not int
                    or any(row.get(k) != v for k, v in identity.items())):
                raise ValueError(f'{name}: unexpected {mode} row identity or order')
            digest = row['digest']
            if not isinstance(digest, str) or not re.fullmatch('[0-9a-f]{64}', digest):
                raise ValueError(f'{name}: invalid replay digest')
            if name not in results:
                results[name] = dict(identity, digest=digest, trials=[], counters={}, stacks=[])
            result = results[name]
            if result['digest'] != digest:
                raise ValueError(f'{name}: replay digest changed during {mode}')
            length = args.frames or route['frames'] - args.first + 1
            if mode == 'time':
                if not series(row['ns'], length, 1):
                    raise ValueError(f'{name}: invalid step times')
                result['trials'].append(row['ns'])
            else:
                counters = row['counters']
                if (not isinstance(counters, dict) or not counters
                        or not all(series(v, length, 0) for v in counters.values())):
                    raise ValueError(f'{name}: invalid counter series')
                result['counters'] = counters
        if stream.read(1):
            raise ValueError(f'Extra {mode} row')


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True).strip()


def sources():
    # Digest equality checks guest behavior, not the implementation. A source
    # edit during a long timing pass can otherwise mix builds in one report.
    files = [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock', ROOT / 'examples/mvs_profile.rs']
    for directory in (ROOT / 'src', ROOT / 'examples/mvs_profile'):
        files.extend(directory.rglob('*.rs'))
    return {path: hashlib.sha256(path.read_bytes()).digest() for path in files}


def capture(args, tmp):
    config = tomllib.loads((ROOT / 'retroflux.toml').read_text())
    batches = workloads(args, config)
    initial = sources()
    revision = git('rev-parse', 'HEAD')
    if git('status', '--porcelain'):
        revision += '-dirty'
    metadata = dict(schema='retroflux.profile.v1', project=config['project']['name'],
                    toolchain=subprocess.check_output(['rustc', '-V'], text=True, cwd=ROOT).strip(),
                    drilldowns=DRILLDOWNS)
    targets = ROOT / 'target/profile-build'
    current, previous = {}, {}
    order = [(build(ROOT, targets / 'time', 'time'), current)]
    if args.base:
        commit = git('rev-parse', '--verify', '--end-of-options', args.base + '^{commit}')
        metadata.update(pairing='ab-ba', pair_id=secrets.token_hex(32))
        order.insert(0, (build_base(commit, tmp), previous))
    for trial in range(args.trials):
        print(f'Timing trial {trial + 1}/{args.trials}', file=sys.stderr)
        for batch in batches:
            for binary, results in order:
                measure(args, binary, 'time', batch, results)
            if args.base:
                for route in batch['cases']:
                    name = f"{route['suite']}/{route['id']}"
                    if previous[name]['digest'] != current[name]['digest']:
                        raise ValueError(f'{name}: base and candidate replay digests differ')
        order.reverse()
    if not args.timing_only:
        mode = 'instrument' if args.case else 'summary'
        print(f'Counting guest work ({mode})', file=sys.stderr)
        counter = build(ROOT, targets / 'instrument', 'instrument')
        for batch in batches:
            measure(args, counter, mode, batch, current)
    if args.sample or args.sample_sound:
        kind = 'sample-sound' if args.sample_sound else 'sample'
        sampler = build(ROOT, targets / kind, kind)
        result, = current.values()
        result['stacks'] = sample(sampler, compact(batches[0]), args.first, args.frames, args.repeat,
                                  cwd=ROOT)
    if sources() != initial:
        raise ValueError('MVS sources changed during capture; repeat with a stable checkout')
    candidate = dict(metadata, revision=revision, cases=list(current.values()))
    base = dict(metadata, revision=commit, cases=list(previous.values())) if args.base else None
    return candidate, base


def encode(report):
    counters = [case['counters'] for case in report['cases']]
    if sum(len(v) for group in counters for v in group.values()) > 16_777_216:
        raise ValueError('Counter budget exceeded; select fewer cases or frames')
    data = compact(report)
    if len(data) <= MAX_BYTES:
        return data
    # Switch to Lab v2 before giving up. Preserve every frame and zero bucket.
    report['schema'] = 'retroflux.profile.v2'
    for group in counters:
        for key, values in group.items():
            runs = []
            for value, repeated in groupby(values):
                runs.extend((sum(1 for _ in repeated), value))
            packed = {'runs': runs}
            if len(compact(packed)) < len(compact(values)):
                group[key] = packed
    data = compact(report)
    if len(data) > MAX_BYTES:
        raise ValueError('Capture exceeds 32 MiB; reduce cases, frames or trials')
    return data


def main(argv=None):
    args = arguments(argv)
    directory = (args.output or ROOT / 'target/profiles' / secrets.token_hex(8)).absolute()
    if directory.exists():
        raise ValueError('Choose a new output directory')
    with tempfile.TemporaryDirectory() as tmp:
        candidate, base = capture(args, Path(tmp))
    files = {'capture.json': encode(candidate)}
    command = [*LAB, 'profile', 'compare' if base else 'report', '--input', directory / 'capture.json',
               '--output', directory / 'report.json', '--html', directory / 'index.html']
    if base:
        files['base.json'] = encode(base)
        command.extend(['--base', directory / 'base.json'])
    directory.mkdir(mode=0o700, parents=True)
    for name, payload in files.items():
        with (directory / name).open('xb') as stream:
            stream.write(payload)
    subprocess.run(command, cwd=ROOT, check=True)
    print(directory / 'index.html')


if __name__ == '__main__':
    os.umask(0o077)
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError) as error:
        sys.exit(f'Profile failed: {error}')
