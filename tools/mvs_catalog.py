# SPDX-License-Identifier: MIT
"""Emit standard single-slot MVS socket metadata, not game code or ROM bytes."""

import argparse
from pathlib import Path
import re

import mvs_inventory as inventory


BASE = 'HARDWARE_PREFIX_CARTRIDGE | HARDWARE_SNK_NEOGEO'
PLACEMENTS = {BASE: 'Linear', BASE + ' | HARDWARE_SNK_SWAPP': 'ExchangeHalves'}
CALLBACKS = dict(init='NeoInit', exit='NeoExit', frame='NeoFrame', redraw='NeoRender',
                 scan='NeoScan', inputs='neogeoInputInfo', dips='neogeoDIPInfo')
FLAGS = {'BDF_GAME_WORKING', 'BDF_CLONE', 'BDF_HISCORE_SUPPORTED'}


# Field offsets follow src/burn/burnint.h at PIN.
FIELDS = ('flags players hardware genre family zip rom_info rom_name disk_info disk_name '
          'sample_info sample_name inputs dips init exit frame redraw scan').split()


def registrations(games, text):
    records = {}
    # Isolate literal BurnDriver initializers. Protect quoted commas and
    # comment markers in titles, and do not treat debug/excluded sets as live.
    token = r'"(?:\\.|[^"\\])*"'
    text = re.sub(token + r'|//[^\n]*|/\*.*?\*/',
                  lambda m: m[0] if m[0].startswith('"') else ' ', text, flags=re.S)
    pattern = r'\bstruct\s+BurnDriver\s+(\w+)\s*=\s*\{\s*"([^"\n]+)"\s*,(.*?)\}\s*;'
    for symbol, name, body in re.findall(pattern, text, re.S):
        fields = [v.strip() for v in re.sub(token, 'STRING', body).rstrip().rstrip(',').split(',')]
        if len(fields) != 37 or '#' in body:
            continue
        # BIOS and multi-slot system registrations can share a name.
        if name not in games or 'BDF_BOARDROM' in fields[12]:
            continue
        record = dict(symbol=symbol, **dict(zip(FIELDS, fields[12:31], strict=True)))
        if name in records and records[name] != record:
            raise ValueError(f'ambiguous registration for {name}')
        records[name] = record
    return records


def sockets(source):
    # Keep only literal socket arrays. Conditional, optional and patched layouts
    # need an explicit implementation, not a guess based on filenames.
    arrays = r'\bBurnRomInfo\s+(\w+)RomDesc\s*\[\s*\]\s*=\s*\{(.*?)\}\s*;'
    chip = re.compile(r'\{\s*"[^"]+"\s*,\s*(0x\w+)\s*,\s*(0x\w+)\s*,\s*([1-6])\s*'
                      r'(?:\|\s*BRF_(?:ESS|PRG|GRA|SND)\s*)+\}\s*,?')
    for symbol, body in re.findall(arrays, source, re.S):
        body = re.sub(r'//[^\n]*|/\*.*?\*/', '', body, flags=re.S)
        if chip.sub('', body).strip():
            continue
        yield symbol + 'RomInfo', [(int(role), int(size, 16), int(crc, 16))
                                   for size, crc, role in chip.findall(body)]


def select(reg, video, media, chips, bios):
    flags = {flag.strip() for flag in reg['flags'].split('|')}
    if not (reg['hardware'] in PLACEMENTS and CALLBACKS.items() <= reg.items()
            and 'BDF_GAME_WORKING' in flags and flags <= FLAGS and reg['players'] == '2'):
        return None
    if video['width'] not in ('304', '320') or video['height'] != '224':
        return None
    # The DAT includes BIOS dependencies after the cartridge. A clone needs
    # its own complete, non-merged archive including shared parent members.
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
    p, s, c, m, v, b = [[(n, crc) for role, n, crc in chips if role == i] for i in range(1, 7)]
    # NeoLoadADPCM walks consecutive A then B slots. B is allocated by
    # summed lengths, not by padded count. Keep only uniform B sockets.
    if b and ([role for role, _, _ in chips[-len(v)-len(b):]] != [5]*len(v) + [6]*len(b)
              or any(size != b[0][0] for size, _ in b)):
        return None
    if not p or sum(n for n, _ in p) > 0x900000 or len(s) != 1 or s[0][0] != 0x20000:
        return None
    if len(m) != 1 or m[0][0] != 0x20000 or not v or max(v)[0] > v[0][0]:
        return None
    if not c or len(c) % 2 or any(a[0] != b[0] for a, b in zip(c[::2], c[1::2])):
        return None
    return p, s[0], c, m[0], v, b


def generate(source):
    dat, driver = inventory.upstream(source, 'src/burn/drv/' + inventory.SOURCE)
    games = inventory.games(dat)
    text = driver.decode('utf-8')
    records = registrations(games, text)
    bios = [dict(m.attrib, merge=m.attrib['name']) for m in games['neogeo'].findall('rom')]
    layouts = dict(sockets(text))
    yield f'// Socket identities from FBNeo {inventory.PIN[:8]}. See docs/reference.md and tools/mvs_catalog.py.'
    yield 'use super::{Member, Placement, Set};'
    yield ''
    yield '#[rustfmt::skip]'
    yield 'pub(super) const SETS: &[Set] = &['
    for name, game in sorted(games.items()):
        if game.get('isbios') == 'yes':
            continue
        reg = records[name]
        video = game.find('video').attrib
        media = [m.attrib for m in game.findall('rom')]
        layout = select(reg, video, media, layouts.get(reg['rom_info']), bios)
        if layout is None:
            continue
        p, s, c, m, v, b = layout
        # No new registrations in the hardware milestone.
        if b:
            continue
        yield '    Set {'
        yield f'        id: "{name}",'
        yield f'        placement: Placement::{PLACEMENTS[reg["hardware"]]},'
        yield f'        width: {video["width"]},'
        for key, members in [('program', p), ('fixed', s), ('sprites', c), ('sound', m), ('samples', v), ('delta', b)]:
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
