# SPDX-License-Identifier: MIT
"""Emit standard single-slot MVS socket metadata, not game code or ROM bytes."""

import argparse
from pathlib import Path
import re

import arcade_inventory as arcade


SOURCE = 'neogeo/d_neogeo.cpp'
BASE = 'HARDWARE_PREFIX_CARTRIDGE | HARDWARE_SNK_NEOGEO'
PLACEMENTS = {BASE: 'Linear', BASE + ' | HARDWARE_SNK_SWAPP': 'ExchangeHalves'}
CALLBACKS = dict(init='NeoInit', exit='NeoExit', frame='NeoFrame', redraw='NeoRender',
                 scan='NeoScan', inputs='neogeoInputInfo', dips='neogeoDIPInfo')
FLAGS = {'BDF_GAME_WORKING', 'BDF_CLONE', 'BDF_HISCORE_SUPPORTED'}


def sockets(source):
    # Keep only literal socket arrays. Conditional, optional and patched layouts
    # need an explicit implementation, not a guess based on filenames.
    arrays = r'\bBurnRomInfo\s+(\w+)RomDesc\s*\[\s*\]\s*=\s*\{(.*?)\}\s*;'
    chip = re.compile(r'\{\s*"[^"]+"\s*,\s*(0x\w+)\s*,\s*(0x\w+)\s*,\s*([1-5])\s*'
                      r'(?:\|\s*BRF_(?:ESS|PRG|GRA|SND)\s*)+\}\s*,?')
    for symbol, body in re.findall(arrays, source, re.S):
        body = re.sub(r'//[^\n]*|/\*.*?\*/', '', body, flags=re.S)
        if chip.sub('', body).strip():
            continue
        yield symbol + 'RomInfo', [(int(role), int(size, 16), int(crc, 16))
                                   for size, crc, role in chip.findall(body)]


def select(row, chips, bios):
    reg = row['registration']
    flags = {flag.strip() for flag in reg['flags'].split('|')}
    if not (reg['hardware'] in PLACEMENTS and CALLBACKS.items() <= reg.items()
            and 'BDF_GAME_WORKING' in flags and flags <= FLAGS and reg['players'] == '2'):
        return None
    video = row['video']
    if video['width'] not in ('304', '320') or video['height'] != '224':
        return None
    # The DAT includes BIOS dependencies after the cartridge. A clone needs
    # its own complete, non-merged archive including shared parent members.
    media = row['media']['rom']
    if not chips or media[len(chips):] != bios:
        return None
    if [(str(n), f'{crc:08x}') for _, n, crc in chips] != [
            (m['size'], m.get('crc')) for m in media[:len(chips)]]:
        return None
    if len({(n, crc) for _, n, crc in chips}) != len(chips):
        return None
    if sum(n for _, n, _ in chips) >= 64 * 1024 * 1024 or len(chips) > 64:
        return None
    if any(not n or n % 64 for _, n, _ in chips):
        return None
    p, s, c, m, v = [[(n, crc) for role, n, crc in chips if role == i] for i in range(1, 6)]
    if not p or sum(n for n, _ in p) > 0x900000 or len(s) != 1 or s[0][0] != 0x20000:
        return None
    if len(m) != 1 or m[0][0] != 0x20000 or not v or max(v)[0] > v[0][0]:
        return None
    if not c or len(c) % 2 or any(a[0] != b[0] for a, b in zip(c[::2], c[1::2])):
        return None
    return p, s[0], c, m[0], v


def generate(source):
    result = arcade.inventory(*arcade.upstream(source), [])
    _, text = next(arcade.driver_sources(source, [SOURCE]))
    arcade.attach_sources(result, [(SOURCE, text)])
    rows = [row for row in result['entries'] if row['sourcefile'] == SOURCE]
    bios = [dict(m, merge=m['name']) for m in next(row['media']['rom'] for row in rows
                                                  if row['name'] == 'neogeo')]
    layouts = dict(sockets(text))
    yield '// Socket identities from FBNeo 88e7f4a5. See docs/reference.md and tools/mvs_catalog.py.'
    yield 'use super::{Member, Placement, Set};'
    yield ''
    yield '#[rustfmt::skip]'
    yield 'pub(super) const SETS: &[Set] = &['
    for row in rows:
        reg = row['registration']
        layout = select(row, layouts.get(reg['rom_info']), bios)
        if layout is None:
            continue
        p, s, c, m, v = layout
        yield '    Set {'
        yield f'        id: "{row["name"]}",'
        yield f'        placement: Placement::{PLACEMENTS[reg["hardware"]]},'
        yield f'        width: {row["video"]["width"]},'
        for key, members in [('program', p), ('fixed', s), ('sprites', c), ('sound', m), ('samples', v)]:
            if isinstance(members, list):
                value = '&[' + ', '.join(member(*socket) for socket in members) + ']'
            else:
                value = member(*members)
            yield f'        {key}: {value},'
        yield '    },'
    yield '];'


def member(size, crc):
    return f'Member::new({size:#x}, 0x{crc:08x})'


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    args = parser.parse_args()
    print('\n'.join(generate(args.source)))
