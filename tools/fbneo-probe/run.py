# SPDX-License-Identifier: MIT
"""Compare generated MVS programs on this core and the pinned FBNeo build.

Covers hardware that recorded play doesn't reach. Every frame's picture,
sound and system RAM must match. No game or BIOS data is used.

    mise run probe -- --seeds 0-20 sound video
    mise run probe -- --freeze        # rewrite src/adapter/parity/*.txt
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import os
from pathlib import Path
import pickle
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zlib

import media
import programs

ROOT = media.ROOT
WORK = ROOT / 'target/fbneo-probe'
FIXTURES = ROOT / 'src/adapter/parity'
CHANNELS = ('video', 'audio', 'ram')
REFERENCE_OPTIONS = {
    'fbneo-neogeo-mode': 'MVS_EUR', 'fbneo-memcard-mode': 'disabled',
    'fbneo-cpu-speed-adjust': '100%', 'fbneo-force-60hz': 'disabled',
    'fbneo-fixed-frameskip': '0', 'fbneo-samplerate': '48000',
    'fbneo-allow-patched-romsets': 'disabled',
}
# These sets only start from their own BIOS position.
PANEL_BIOS = {'trackball': (0x20000, 0x853e6b96), 'ftc1b': (0x80000, 0x03cc9f6a)}
REFERENCE_SELECT = 14  # FBNeo's frontend binds Neo Geo Select to L3
# FBNeo's frontend sometimes crashes reading mahjong DIP variables at load.
ATTEMPTS = {'mahjong': 12}


def reference():
    """The private core, only if it is the pinned build."""
    config = ROOT / 'retroflux.local.toml'
    if not config.exists():
        raise SystemExit('blocked: retroflux.local.toml with a reference path is required')
    core = (ROOT / tomllib.loads(config.read_text())['paths']['reference']).resolve(strict=True)
    pin = tomllib.loads((ROOT / 'retroflux.toml').read_text())['reference']['sha256']
    if hashlib.sha256(core.read_bytes()).hexdigest() != pin:
        raise SystemExit('blocked: the reference core does not match the retroflux.toml pin')
    return core


def unpin(source, size):
    """Accept generated firmware. Applied to a scratch copy, never this tree."""
    source, sizes = re.subn(r'(name: BIOS,\n\s+size: )[\d_]+', rf'\g<1>{size}', source)
    source, hashes = re.subn(
        r"(const FIRMWARE_BLAKE3: [^=]+= )&\[\(.*?\)\];", r'\1&[];', source, flags=re.S)
    if (sizes, hashes) != (1, 1):
        raise SystemExit('src/adapter.rs: the firmware pins moved; update unpin()')
    return source


def candidate():
    """Build this working tree's export with only the firmware pins removed."""
    tree = WORK / 'tree'
    shutil.rmtree(tree, ignore_errors=True)
    listed = subprocess.check_output(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', 'Cargo.*', 'src',
         'libretro', 'examples', 'tests', 'benches', '.cargo'], cwd=ROOT, text=True)
    for name in filter(None, listed.split('\0')):
        if (ROOT / name).is_file():
            (tree / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, tree / name)
    adapter = tree / 'src/adapter.rs'
    size = len(media.Case([], 1).firmware())
    adapter.write_text(unpin(adapter.read_text(), size))
    build = WORK / 'build'
    subprocess.run(['cargo', 'build', '--release', '--locked', '--workspace'], cwd=tree, check=True,
                   env={**os.environ, 'CARGO_TARGET_DIR': str(build)})
    return next((build / 'release').glob('libretroflux_neo_libretro.*[bo]'))


def reference_job(case):
    options = dict(REFERENCE_OPTIONS)
    extra = [PANEL_BIOS[case.panel]] if case.panel in PANEL_BIOS else []
    for region, chips in programs.REGIONS.items():
        if case.bios_chip[1] in chips:
            # A watchdog reset reloads the default BIOS, so it is present too.
            options['fbneo-neogeo-mode'] = 'MVS_' + region
            extra.append(media.BIOS)
    if case.card:
        options['fbneo-memcard-mode'] = 'per-game'
    if case.panel == 'standard':
        return case.game, case.content(media.SETS[case.game]), case.firmware(extra), options
    name = programs.PANELS[case.panel]
    # Only the Z80 program matters here, so every chip holds it.
    chips = [media.forge(*chip, case.sound) for chip in programs.PANEL_CHIPS[name]]
    return name, media.zipped(chips), case.firmware(extra), options


def candidate_job(case):
    options = {'retroflux_neo_clock': 'verification', 'retroflux_neo_panel': case.panel,
               'retroflux_neo_bios': media.bios_name(case.bios_chip[1])}
    if case.card:
        options['retroflux_neo_card'] = 'normal'
    return case.game, case.content(media.SETS[case.game]), case.firmware(), options


def play(core, job, case, directory, mouse=False, select=media.SELECT):
    """Load the core in its own process, so a crash can't end the run."""
    name, content, firmware, options = job
    for attempt in range(ATTEMPTS.get(case.panel, 1)):
        home = directory / f'{core.stem}-{attempt}'
        (home / 'system').mkdir(parents=True)
        (home / 'system/neogeo.zip').write_bytes(firmware)
        (home / f'{name}.zip').write_bytes(content)
        (home / 'job').write_bytes(pickle.dumps(dict(
            core=str(core), content=str(home / f'{name}.zip'), system=str(home / 'system'),
            options=options, frames=case.frames, panel=case.panel, reset_at=case.reset_at,
            mouse=mouse, select=select)))
        process = subprocess.run(
            [sys.executable, '-B', str(Path(__file__).with_name('host.py')), str(home / 'job')],
            cwd=home, capture_output=True, timeout=300)
        if process.returncode == 0:
            return pickle.loads((home / 'job.out').read_bytes())
    raise RuntimeError(f'{core.name} exited with {process.returncode}: '
                       + process.stderr.decode(errors='replace')[-600:])


def play_reference(core, case, directory):
    return play(core, reference_job(case), case, directory,
                mouse=case.panel in ('paddle', 'trackball'), select=REFERENCE_SELECT)


def compared(case):
    """Another cartridge drives the reference's panels: only RAM is shared."""
    return CHANNELS if case.panel == 'standard' else ('ram',)


def differences(case, expected, actual):
    """The first differing frame of each channel, as readable lines."""
    if len(expected) != len(actual):
        return [f'{len(expected)} frames expected, {len(actual)} played']
    found = []
    for channel in compared(case):
        index = CHANNELS.index(channel)
        for frame, (want, got) in enumerate(zip(expected, actual)):
            want, got = want[index], got[index]
            if want == got:
                continue
            detail = f'{len(want or b"")} and {len(got or b"")} bytes'
            if want and got and len(want) == len(got):
                offsets = [i for i in range(len(want)) if want[i] != got[i]]
                at = offsets[0]
                detail = (f'{len(offsets)} bytes from {at:#x}: '
                          f'expected {want[at]:02x}, got {got[at]:02x}')
            found.append(f'{channel} frame {frame}: {detail}')
            break
    return found


def fixture(name, case, expected):
    """A case and its FBNeo result, as text the Rust tests replay."""
    lines = [
        f'# {name}: generated program and the result of the pinned FBNeo core.',
        '# Rewrite with `mise run probe -- --freeze`. See docs/quality.md.',
        f'game {case.game}', f'panel {case.panel}', f'bios {media.bios_name(case.bios_chip[1])}',
        f'card {"normal" if case.card else "disabled"}',
    ]
    if case.reset_at is not None:
        lines.append(f'reset {case.reset_at}')
    for chip in ('bios', 'cart', 'sound', 'system_sound'):
        data = getattr(case, chip)
        if chip == 'system_sound' and data == case.sound:
            continue
        lines.append(f'chip {chip}')
        for at in range(0, len(data), 32):
            row = data[at:at + 32]
            # The last row records the length; the chip after it isn't zero.
            if any(row) or at + 32 >= len(data):
                lines.append(f'{at:05x} {row.hex()}')
    lines.append('frames ' + ' '.join(compared(case)))
    picks = [CHANNELS.index(channel) for channel in compared(case)]
    for frame in expected:
        lines.append(' '.join('-' if frame[i] is None else f'{zlib.crc32(frame[i]):08x}'
                              for i in picks))
    return '\n'.join(lines) + '\n'


def arguments(argv):
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('programs', nargs='*', metavar='PROGRAM',
                        help='default: all of ' + ', '.join(programs.PROGRAMS))
    parser.add_argument('--seeds', default='0-10', metavar='FIRST-END', help='END is excluded')
    parser.add_argument('--freeze', action='store_true', help='rewrite the test fixtures')
    parser.add_argument('--jobs', type=int, default=max(1, (os.cpu_count() or 2) // 2 - 1))
    args = parser.parse_args(argv)
    if unknown := set(args.programs) - set(programs.PROGRAMS):
        parser.error('unknown program: ' + ', '.join(sorted(unknown)))
    match = re.fullmatch(r'(\d+)-(\d+)', args.seeds)
    if not match or int(match[1]) >= int(match[2]):
        parser.error('--seeds takes a range such as 0-10')
    args.seeds = range(int(match[1]), int(match[2]))
    args.programs = args.programs or list(programs.PROGRAMS)
    return args


def main(argv):
    args = arguments(argv)
    cores = reference(), candidate()
    WORK.mkdir(parents=True, exist_ok=True)

    def check(item):
        name, seed = item
        case = programs.PROGRAMS[name](seed, small=args.freeze)
        try:
            with tempfile.TemporaryDirectory(dir=WORK) as directory:
                expected = play_reference(cores[0], case, Path(directory))
                actual = play(cores[1], candidate_job(case), case, Path(directory))
        except (RuntimeError, subprocess.TimeoutExpired) as error:
            return name, seed, 'blocked', [str(error)]
        if reason := programs.idle(name, case, expected):
            return name, seed, 'blocked', [reason]
        found = differences(case, expected, actual)
        if args.freeze and not found:
            FIXTURES.mkdir(exist_ok=True)
            (FIXTURES / f'{name}.txt').write_text(fixture(name, case, expected))
        return name, seed, 'differing' if found else 'matched', found

    seeds = [programs.FROZEN_SEED] if args.freeze else args.seeds
    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(check, [(n, s) for n in args.programs for s in seeds]))
    totals = dict.fromkeys(('matched', 'differing', 'blocked'), 0)
    for name in args.programs:
        mine = [row for row in rows if row[0] == name]
        for row in mine:
            totals[row[2]] += 1
        print(f'{name}: {sum(row[2] == "matched" for row in mine)}/{len(mine)} matched')
        for _, seed, status, found in mine:
            for line in found:
                print(f'  {status}: seed {seed}: {line}')
    print(', '.join(f'{count} {status}' for status, count in totals.items()))
    return 0 if totals['matched'] == len(rows) else 1


if __name__ == '__main__':
    raise SystemExit(main(sys.argv[1:]))
