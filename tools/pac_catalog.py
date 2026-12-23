# SPDX-License-Identifier: MIT
"""Generate src/pac/sets.rs from pinned FBNeo socket and wiring metadata only."""

import argparse
from collections import Counter
from pathlib import Path
import re
import subprocess

import arcade_inventory as arcade


SOURCE = 'pre90s/d_pacman.cpp'
MAPS = {'puckmanInit': ('StandardMap', 'Standard'), 'lizwizInit': ('WoodpekMap', 'Extended'),
        'mspacmanbInit': ('MspacmanbMap', 'Daughter')}
PANELS = {'DrvInputInfo': 'Maze', 'lizwizInputInfo': 'Fire'}
CALLBACKS = dict(exit='DrvExit', frame='DrvFrame', redraw='DrvDraw', scan='DrvScan',
                 hardware='HARDWARE_PACMAN', zip='NULL', disk_info='NULL',
                 disk_name='NULL', sample_info='NULL', sample_name='NULL')
SIZES = {2048: 'small', 4096: 'large', 8192: 'huge'}
STANDARD = (0x2fc650bd, 0x3eb3a8e4, 0xa9cc86bf, 0x77245b66)
ROLES = {'1|BRF_ESS|BRF_PRG': 1, '2|BRF_GRA': 2, '3|BRF_GRA': 3, '4|BRF_SND': 4,
         '0|BRF_SND|BRF_OPT': 0, '0|BRF_OPT': 'pld'}
NUMBER = r'(0x[\da-fA-F]+|0|[1-9]\d*)'
ROM = rf'"([^"\\]+)"\s*,\s*{NUMBER}\s*,\s*{NUMBER}\s*,\s*([\w|\s]+)'
INPUT = r'"[^"]*"\s*,\s*(BIT_DIGITAL|BIT_DIPSWITCH)\s*,\s*([^,]+),\s*"[^"]*"'
DIP = (NUMBER + r'\s*,\s*') * 4 + r'(NULL|"[^"]*")'


def arrays(text, kind, suffix, entry):
    """Accept complete literal arrays only; never silently skip an unknown row."""
    pattern = rf'\bBurn{kind}Info\s+(\w+){suffix}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;'
    row = re.compile(r'\s*\{\s*' + entry + r'\s*\}\s*(?:,|$)')
    result = {}
    for symbol, body in re.findall(pattern, text, re.S):
        key = symbol + kind + 'Info'
        if key in result:
            result[key] = None
            continue
        entries = []
        pos = 0
        while match := row.match(body, pos):
            entries.append(match.groups())
            pos = match.end()
        result[key] = None if body[pos:].strip() else entries
    return result


def defaults(inputs, dips):
    if not inputs or not dips:
        return None
    contacts = {}
    for index, (kind, address) in enumerate(inputs):
        if kind == 'BIT_DIPSWITCH':
            match = re.fullmatch(r'DrvDips\s*\+\s*([0-3])', address.strip())
            if not match:
                return None
            contacts[index] = int(match[1])
    values = [0] * 4
    seen = set()
    for index, flag, mask, value, label in dips:
        if int(flag, 0) in (0x01, 0xfe):  # choice or group heading
            continue
        if int(flag, 0) != 0xff:
            return None
        bank = contacts.get(int(index, 0))
        mask, value = int(mask, 0), int(value, 0)
        if bank is None or bank in seen or label != 'NULL' or mask > 255 or value & ~mask:
            return None
        seen.add(bank)
        values[bank] = value
    return tuple(values) if seen else None


def sockets(entries, media, board):
    if not entries or media['disk'] or media['sample'] or len(entries) != len(media['rom']):
        return None
    chips = []
    names = set()
    for (name, size, crc, flags), rom in zip(entries, media['rom'], strict=True):
        size, crc = int(size, 0), int(crc, 0)
        if (name, str(size), f'{crc:08x}') != (rom['name'], rom['size'], rom.get('crc')):
            return None
        names.add(name)
        chips.append((ROLES.get(re.sub(r'\s+', '', flags)), size, crc))
    if len(names) != len(chips) or len({(n, crc) for _, n, crc in chips}) != len(chips):
        return None
    # Two fixed daughter cards have an unused PAL after the timing PROM.
    pld = None
    if board == 'Daughter' and chips[-1][:2] in (('pld', 235), ('pld', 260)):
        pld = chips.pop()[1:]
    # The DAT has no region attribute. Validate source roles in the same order.
    if [(role, n) for role, n, _ in chips[-4:]] != [(3, 32), (3, 256), (4, 256), (0, 256)]:
        return None
    program, graphics = [], []
    offset = 0
    for role, size, crc in chips[:-4]:
        if size not in SIZES:
            return None
        if role == 1 and not graphics:
            # DrvLoad jumps to 0x8000 only on an exact low-window boundary.
            if offset < 0x4000 < offset + size:
                return None
            offset += size
            program.append((size, crc))
        elif role == 2:
            graphics.append((size, crc))
        else:
            return None
    if not (0 < offset <= 0x4000 if board == 'Standard' else 0x4000 < offset <= 0x8000):
        return None
    if sum(n for n, _ in graphics) != 8192:
        return None
    return program, graphics, tuple(crc for _, _, crc in chips[-4:]), pld


def select(text, rows):
    text = re.sub(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/',
                  lambda m: m[0] if m[0].startswith('"') else ' ', text, flags=re.S)
    maps = {}
    for init, (function, board) in MAPS.items():
        bodies = re.findall(rf'\bINT32\s+{init}\s*\(\s*\)\s*\{{([^}}]*)\}}', text)
        expected = rf'\s*return\s+DrvInit\s*\(\s*{function}\s*,\s*NULL\s*,\s*PACMAN\s*\)\s*;\s*'
        if len(bodies) == 1 and re.fullmatch(expected, bodies[0]):
            maps[init] = board
    inputs = arrays(text, 'Input', 'InputList', INPUT)
    dips = arrays(text, 'DIP', 'DIPList', DIP)
    roms = arrays(text, 'Rom', 'RomDesc', ROM)
    registrations = list(arcade.registrations(text))
    counts = Counter(name for name, _ in registrations)
    drivers = dict(registrations)
    candidates = {}
    signatures = Counter()
    for row in rows:
        name = row['name']
        if row['sourcefile'] != SOURCE or counts[name] != 1:
            continue
        reg = drivers[name]
        board = maps.get(reg['init'])
        panel = PANELS.get(reg['inputs'])
        if not board or not panel or not CALLBACKS.items() <= reg.items():
            continue
        if reg['rom_name'] != reg['rom_info'].removesuffix('Info') + 'Name':
            continue
        if row['upstream_status'] != 'good' or row['video'] != dict(
                type='raster', orientation='vertical', width='224', height='288', aspectx='3', aspecty='4'):
            continue
        values = defaults(inputs.get(reg['inputs']), dips.get(reg['dips']))
        layout = sockets(roms.get(reg['rom_info']), row['media'], board)
        if values is None or layout is None:
            continue
        program, graphics, proms, _ = layout
        # Archive matching ignores order, filenames and the optional timing PROM and PAL.
        key = frozenset(program + graphics + list(zip((32, 256, 256), proms[:3], strict=True)))
        signatures[key] += 1
        candidates[name] = key, (board, panel, values), layout
    for name, (key, wiring, layout) in sorted(candidates.items()):
        if signatures[key] == 1:
            yield name, wiring, layout


def render(sets):
    def proms(crcs):
        return 'proms(' + ', '.join(f'0x{crc:08x}' for crc in crcs) + ')'

    yield f'//! Socket metadata from FBNeo {arcade.PIN[:8]} d_pacman.cpp in BurnRomInfo order.'
    yield '//! Generated by tools/pac_catalog.py; see docs/reference.md.'
    yield 'use super::rom::{Set, proms};'
    yield 'use super::{Map, Panel, Wiring};'
    yield 'use crate::media::Member;\n'
    sizes = {n for _, _, (p, g, _, _) in sets for n, _ in p + g}
    for size in sorted(sizes):
        yield f'const fn {SIZES[size]}(crc: u32) -> Member {{ Member::new({size}, crc) }}\n'
    yield f'const STANDARD: [Member; 4] = {proms(STANDARD)};\n'
    yield 'pub(super) const SETS: &[Set] = &['
    for name, (board, panel, values), (program, graphics, colors, pld) in sets:
        yield 'Set {'
        yield f'id: "{name}",'
        if (board, panel, values) == ('Standard', 'Maze', (0xff, 0xff, 0xc9, 0)):
            yield 'wiring: Wiring::STANDARD,'
        else:
            dips = ', '.join(hex(v) if v else '0' for v in values)
            yield f'wiring: Wiring {{ map: Map::{board}, panel: Panel::{panel}, dips: [{dips}] }},'
        for field, members in [('program', program), ('graphics', graphics)]:
            chips = ', '.join(f'{SIZES[n]}(0x{crc:08x})' for n, crc in members)
            yield f'{field}: &[{chips}],'
        yield 'proms: ' + ('STANDARD' if colors == STANDARD else proms(colors)) + ','
        yield f'pld: Some(Member::new({pld[0]}, 0x{pld[1]:08x})),' if pld else 'pld: None,'
        yield '},'
    yield '];'


def generate(source):
    result = arcade.inventory(*arcade.upstream(source), [])
    _, text = next(arcade.driver_sources(source, [SOURCE]))
    sets = list(select(text, result['entries']))
    if not sets:
        raise ValueError('no supported Pac-Man socket layouts')
    rust = '\n'.join(render(sets))
    return subprocess.run(['rustfmt', '--edition', '2024'], text=True, input=rust,
                          stdout=subprocess.PIPE, check=True).stdout


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, default=arcade.ROOT / '.retroflux/source')
    print(generate(parser.parse_args().source), end='')
