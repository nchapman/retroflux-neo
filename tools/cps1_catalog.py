# SPDX-License-Identifier: MIT
"""Emit standard CPS-1 variant socket identities from the pinned FBNeo Git blobs."""

import argparse
from pathlib import Path
import re
import subprocess

import arcade_inventory as arcade


SOURCE = 'capcom/d_cps1.cpp'
# Index order is the hand-reviewed SETS array in src/cps/catalog.rs.
PARENTS = ('ffight', 'sf2', 'ghouls', 'strider', '1941')
MAPPERS = {'ffight': 'S224B', 'sf2': 'STF29', 'ghouls': 'DM620', 'strider': 'ST24M1', '1941': 'YI24B'}
# Exact bank populations decoded by video.rs. Short parts supply byte lanes.
SMALL = ([0x80000] * 4, [0x20000] * 16)
TILES = {
    'ffight': SMALL,
    'sf2': ([0x80000] * 12, [0x40000] * 24),
    'ghouls': ([0x80000] * 4 + [0x10000] * 16,),
    'strider': ([0x80000] * 8,),
    '1941': SMALL,
}
LANE = 'BRF_ESS|BRF_PRG|CPS1_68K_PROGRAM_BYTESWAP'
WORD = 'BRF_ESS|BRF_PRG|CPS1_68K_PROGRAM_NO_BYTESWAP'
TILE = 'BRF_GRA|CPS1_TILES'
SOUND = 'BRF_PRG|CPS1_Z80_PROGRAM'
SAMPLE = 'BRF_SND|CPS1_OKIM6295_SAMPLES'
OPTIONAL = 'BRF_OPT'
NODUMP = 'BRF_OPT|BRF_NODUMP'


def unique(pairs):
    result = {}
    for name, value in pairs:
        if name in result:
            raise ValueError(f'ambiguous definition: {name}')
        result[name] = value
    return result


def configurations(text, names):
    table, = re.findall(r'\bConfigTable\[\]\s*=\s*\{(.*?)\};', text, re.S)
    configs = re.findall(r'\{\s*"(\w+)"\s*,([^{}]*)\}', table)
    return unique((name, tuple(field.strip() for field in body.split(',')))
                  for name, body in configs if name in names)


def defaults(text):
    # Regional menus can differ. The board only uses the reset values, including
    # the fake switch on Ghouls. Compare input indices as well as values.
    arrays = r'\bBurnDIPInfo\s+(\w+)DIPList\[\]\s*=\s*\{(.*?)\};'
    entry = r'\{\s*(0x\w+)\s*,\s*0xff\s*,\s*0xff\s*,\s*(0x\w+)\s*,\s*NULL\s*\}'
    return unique((name + 'DIPInfo', re.findall(entry, body))
                  for name, body in re.findall(arrays, text, re.S))


def compatible(row, parent, configs, dips):
    name = row['name']
    family = parent['name']
    reg = row['registration']
    base = parent['registration']
    flags = {flag.strip() for flag in reg['flags'].split('|')}
    expected = {'BDF_GAME_WORKING', 'BDF_CLONE'}
    if family == '1941':
        expected.add('BDF_ORIENTATION_VERTICAL')
    # The alternate six-button panel moves both kick rows from 177 to 1fd.
    if reg['inputs'] != base['inputs'] and not (
            base['inputs'] == 'Sf2InputInfo' and reg['inputs'] == 'Sf2ueInputInfo'):
        return None
    fields = ('hardware players init exit frame redraw scan zip '
              'disk_info disk_name sample_info sample_name')
    if (row['kind'] != 'clone' or row['cloneof'] != family or row['romof'] != family
            or row['sampleof'] or row['disks'] or row['samples'] or row['video'] != parent['video']
            or row['manufacturer'] != 'Capcom' or row['upstream_status'] != 'good'
            or flags - {'BDF_HISCORE_SUPPORTED'} != expected
            or any(reg[key] != base[key] for key in fields.split())
            or len(dips.get(base['dips'], [])) != (4 if family == 'ghouls' else 3)
            or dips.get(reg['dips']) != dips[base['dips']]):
        return None
    config = configs.get(name, ())
    mapper = 'mapper_' + MAPPERS[family]
    if (config[1:] != (mapper, '1' if family == 'strider' else '0', 'NULL')
            or not re.fullmatch(r'CPS_B_(0[1-5]|1[1-578])', config[0])):
        return None
    return 'B' + config[0][-2:]


def sockets(body):
    chip = r'\{\s*"([^"]+)"\s*,\s*(0x[\da-fA-F]+)\s*,\s*(0x[\da-fA-F]{8})\s*,\s*([\w\s|]+)\},'
    if re.sub(chip, '', body).strip():
        return None
    return [(name, int(size, 16), int(crc, 16), re.sub(r'\s+', '', flags))
            for name, size, crc, flags in re.findall(chip, body)]


def layouts(text):
    macro, = re.findall(r'#define A_BOARD_PLDS\s+([^\n]+)', text.replace('\\\n', ' '))
    shared = sockets(macro)
    if not shared or len(shared) != 5 or any(role != OPTIONAL for _, _, _, role in shared):
        raise ValueError('unexpected A-board PLDs')
    arrays = r'\bBurnRomInfo\s+(\w+)RomDesc\[\]\s*=\s*\{(.*?)\};'
    return unique((name + 'RomInfo', sockets(body.replace('A_BOARD_PLDS', macro)))
                  for name, body in re.findall(arrays, text, re.S)
                  if body.count('A_BOARD_PLDS') == 1), shared


def select(family, chips, shared, media):
    if not chips or len(chips) != len(media):
        return None
    members = [(size, crc) for _, size, crc, _ in chips]
    if len(set(members)) != len(chips) or len({c[0] for c in chips}) != len(chips):
        return None
    for (name, size, crc, role), rom in zip(chips, media):
        if rom.get('name') != name or rom.get('size') != str(size):
            return None
        # Only an explicitly undumped optional PLD may lack a DAT identity.
        if role == NODUMP:
            if crc or 'crc' in rom or rom.get('status') != 'nodump':
                return None
        elif not crc or rom.get('crc') != f'{crc:08x}' or 'status' in rom:
            return None

    roles = [(role, size) for _, size, _, role in chips]
    if family in ('ffight', 'sf2', '1941') and roles[:8] == [(LANE, 0x20000)] * 8:
        lanes, tail, start = members[:8], None, 8
    elif family != 'sf2' and roles[:5] == [(LANE, 0x20000)] * 4 + [(WORD, 0x80000)]:
        lanes, tail, start = members[:4], members[4], 5
    else:
        return None
    sizes = [size for role, size in roles if role == TILE]
    if sizes not in TILES[family]:
        return None
    end = start + len(sizes)
    audio = [(SOUND, 0x10000)] + [(SAMPLE, 0x20000)] * (0 if family == 'ghouls' else 2)
    plds = end + len(audio)
    if roles[start:plds] != [(TILE, size) for size in sizes] + audio:
        return None
    if chips[plds:plds + len(shared)] != shared:
        return None
    if (len(chips) - plds != len(shared) + (3 if family == 'sf2' else 2)
            or any(role not in (OPTIONAL, NODUMP) or size != 0x117 for role, size in roles[plds:])):
        return None
    optional = [member for member in members[plds + len(shared):] if member[1]]
    return dict(lanes=lanes, tail=tail, tiles=members[start:end], sound=members[end],
                samples=members[end + 1:plds], optional=optional)


def member(socket):
    size, crc = socket
    return f'Member::new({size:#x}, 0x{crc:08x})'


def render(name, family, chip, layout, base, inputs):
    index = PARENTS.index(family)
    lanes = layout['lanes']
    pairs = [f'pair(0x{hi:08x}, 0x{lo:08x})' for (_, hi), (_, lo) in zip(lanes[::2], lanes[1::2])]
    yield 'Set {'
    yield f'id: "{name}",'
    harness = '.with_kick_port(0x1fd)' if inputs == 'Sf2ueInputInfo' else ''
    yield f'wiring: PARENTS[{index}].wiring.with_chip(Chip::{chip}){harness},'
    yield 'lanes: &[' + ', '.join(pairs) + '],'
    if layout['tail']:
        # GhoulsInit swaps the word ROM after the standard load.
        order = 'Big' if family == 'ghouls' else 'Little'
        yield f'tail: Some(({member(layout["tail"])}, WordOrder::{order})),'
    else:
        yield 'tail: None,'
    for key in ('tiles', 'sound', 'samples', 'optional'):
        if layout[key] == base[key]:
            value = f'PARENTS[{index}].{key}'
        elif key == 'sound':
            value = member(layout[key])
        else:
            value = '&[' + ', '.join(map(member, layout[key])) + ']'
        yield f'{key}: {value},'
    yield '},'


def register(identities, name, family, chip, layout):
    # Archive matching is unordered. Collapse aliases only if *ordered* sockets
    # and wiring also agree (sf2jla is another label for sf2j17 at this pin).
    members = layout['lanes'] + layout['tiles'] + [layout['sound']] + layout['samples']
    if layout['tail']:
        members.append(layout['tail'])
    key = frozenset(members)
    if key in identities:
        other, profile = identities[key]
        if profile != (family, chip, layout):
            raise ValueError(f'{name}: ambiguous wiring with {other}')
        return False
    identities[key] = name, (family, chip, layout)
    return True


def row_layout(row, arrays, shared):
    reg = row['registration']
    if reg['rom_name'] != reg['rom_info'].removesuffix('Info') + 'Name':
        raise ValueError(f'{row["name"]}: inconsistent ROM callbacks')
    family = row['cloneof'] or row['name']
    return select(family, arrays.get(reg['rom_info']), shared, row['media']['rom'])


def generate(source):
    result = arcade.inventory(*arcade.upstream(source), [])
    (_, text), = arcade.driver_sources(source, [SOURCE])
    arcade.attach_sources(result, [(SOURCE, text)])
    rows = [row for row in result['entries'] if row['sourcefile'] == SOURCE]
    text = re.sub(r'//[^\n]*|/\*.*?\*/', ' ', text, flags=re.S)
    names = {r['name'] for r in rows if r['cloneof'] in PARENTS}
    configs, dips = configurations(text, names), defaults(text)
    arrays, shared = layouts(text)
    identities = {}
    lines = [f'//! Generated by tools/cps1_catalog.py from FBNeo {arcade.PIN[:8]}, d_cps1.cpp.',
             '//! See docs/reference.md. Do not edit by hand.', '',
             'use super::catalog::{Set, SETS as PARENTS, WordOrder, pair, Chip};',
             'use crate::media::Member;', '', 'pub(super) const SETS: &[Set] = &[']
    for family in PARENTS:
        parent, = (row for row in rows if row['name'] == family)
        base = row_layout(parent, arrays, shared)
        if not base:
            raise ValueError(f'{family}: unsupported parent layout')
        register(identities, family, family, None, base)
        for row in rows:
            if row['cloneof'] != family:
                continue
            chip = compatible(row, parent, configs, dips)
            if not chip:
                continue
            name = row['name']
            layout = row_layout(row, arrays, shared)
            inputs = row['registration']['inputs']
            if layout and register(identities, name, family, (chip, inputs), layout):
                lines.extend(render(name, family, chip, layout, base, inputs))
    lines.append('];')
    return subprocess.run(['rustfmt', '--edition', '2024'], input='\n'.join(lines),
                          text=True, stdout=subprocess.PIPE, check=True).stdout


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    args = parser.parse_args()
    print(generate(args.source), end='')
