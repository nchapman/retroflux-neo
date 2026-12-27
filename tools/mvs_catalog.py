# SPDX-License-Identifier: MIT
"""Emit standard single-slot MVS socket metadata, not game code or ROM bytes."""

import argparse
from pathlib import Path
import re

import mvs_inventory as inventory


CARTRIDGE = 'HARDWARE_PREFIX_CARTRIDGE'
SYSTEM = 'HARDWARE_SNK_NEOGEO'
BASE = f'{CARTRIDGE} | {SYSTEM}'
# Start-up routines whose cartridge hardware is ported, and its Rust name.
# Several only patch the ROM back to its original contents by default.
BOARDS = {
    'NeoInit': None, 'Nam1975Init': None, 'mslug2Init': None, 'LastbladInit': None,
    's1945pInit': None, 'vlinerInit': 'VLiner',
    'ridheroInit': 'Link', 'fatfury2Init': 'FatalFury2', 'kof98Init': 'Kof98',
    'mslugxInit': 'MetalSlugX', 'kof99Init': 'Kof99', 'garouInit': 'Garou',
    'mslug3Init': 'MetalSlug3', 'kof2000Init': 'Kof2000', 'kof2002Init': 'Kof2002',
    'matrimInit': 'Matrimelee', 'mslug4Init': 'MetalSlug4', 'rotdInit': 'Rotd',
    'pnyaaInit': 'Pnyaa', 'samsho5Init': 'Samsho5', 'samsh5spInit': 'Samsh5sp',
    'mslug5Init': 'MetalSlug5', 'svcpcbInit': 'Svc', 'kof2003Init': 'Kof2003',
}
PANELS = {'HARDWARE_SNK_' + name.upper(): name
          for name in ('Paddle', 'Trackball', 'Mahjong', 'Gambling')}
SPRITES = {'HARDWARE_SNK_SWAPC': 'Exchanged', 'HARDWARE_SNK_CMC42': 'Cmc42',
           'HARDWARE_SNK_CMC50': 'Cmc50'}
PLACEMENTS = {'HARDWARE_SNK_SWAPP': 'ExchangeHalves', 'HARDWARE_SNK_P32': 'Interleaved',
              'HARDWARE_SNK_SMA_PROTECTION': 'Sma'}
TEXT = 'HARDWARE_SNK_ALTERNATE_TEXT'
SOUND = 'HARDWARE_SNK_ENCRYPTED_M1'
CALLBACKS = dict(frame='NeoFrame', redraw='NeoRender')
EXITS = {'NeoExit', 'NeoSMAExit', 'NeoPVCExit'}
SCANS = {'NeoScan', 'mslugxScan'}
INPUTS = {'neogeoInputInfo', 'neopaddleInputInfo', 'neotrackballInputInfo', 'vlinerInputInfo'}
DIPS = {'neogeoDIPInfo', 'neopaddleDIPInfo', 'neotrackballDIPInfo', 'neomahjongDIPInfo',
        'neogeousaDIPInfo', 'nam1975DIPInfo', 'mslug2DIPInfo', 'lastbladDIPInfo'}
FLAGS = {'BDF_GAME_WORKING', 'BDF_CLONE', 'BDF_HISCORE_SUPPORTED'}
# Bootlegs, homebrew and prototypes are added one at a time, once compared with FBNeo.
UNOFFICIAL = {'BDF_BOOTLEG', 'BDF_HOMEBREW', 'BDF_PROTOTYPE'}
COMPARED = set('cnbe columnsn crswd2bl diggerma froman2b ghostlop ironclad lasthope neonopon neopong neotet '
               'neothndr ngem2k ngfrog poknight zintrckb'.split())
MAX_CARTRIDGE = 128 * 1024 * 1024
# neotrackball slots 35 and 36: NeoLoad68KBIOS selects the first by default.
# Non-merged archives can also carry the Japanese alternate.
OWN_BIOS = {'irrmaze': [(0x20000, 0x853e6b96), (0x20000, 0x02bf4426)]}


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
    # Keep only literal socket arrays. Conditional and patched layouts need an
    # explicit implementation, not a guess based on filenames. Role 9 is a
    # program chip inside an SMA, and role 0 a chip that FBNeo doesn't load.
    arrays = r'\bBurnRomInfo\s+(\w+)RomDesc\s*\[\s*\]\s*=\s*\{(.*?)\}\s*;'
    chip = re.compile(r'\{\s*"[^"]+"\s*,\s*(0x\w+)\s*,\s*(0x\w+)\s*,\s*(?:'
                      r'([1-69])\s*(?:\|\s*BRF_(?:ESS|PRG|GRA|SND)\s*)+|'
                      r'(?:0\s*\|\s*)?BRF_OPT\s*(?:\|\s*BRF_NODUMP\s*)?)\}\s*,?')
    for symbol, body in re.findall(arrays, source, re.S):
        body = re.sub(r'//[^\n]*|/\*.*?\*/', '', body, flags=re.S)
        if chip.sub('', body).strip():
            continue
        yield symbol + 'RomInfo', [(int(role or 0), int(size, 16), int(crc, 16))
                                   for size, crc, role in chip.findall(body)]


def wiring(name, reg):
    """The fields that differ from a plain cartridge, or None if unsupported."""
    flags = {flag.strip() for flag in reg['flags'].split('|')}
    allowed = FLAGS | UNOFFICIAL if name in COMPARED else FLAGS
    if not (CALLBACKS.items() <= reg.items() and reg['init'] in BOARDS
            and reg['exit'] in EXITS and reg['scan'] in SCANS
            and reg['inputs'] in INPUTS and reg['dips'] in DIPS
            and 'BDF_GAME_WORKING' in flags and flags <= allowed
            and reg['players'] in ('1', '2')):
        return None
    hardware = {part.strip() for part in reg['hardware'].split('|')} - {CARTRIDGE}
    if SYSTEM not in hardware or (SOUND in hardware) != ('HARDWARE_SNK_CMC50' in hardware):
        return None
    hardware -= {SYSTEM, SOUND}
    fields = {}
    for field, kind, names in [('placement', 'Placement', PLACEMENTS),
                               ('wiring', 'Wiring', SPRITES), ('panel', 'Panel', PANELS)]:
        found = hardware & names.keys()
        if len(found) > 1:
            return None
        hardware -= found
        fields.update((field, f'{kind}::{names[flag]}') for flag in found)
    if TEXT in hardware:
        fields['alternate_text'] = 'true'
    if hardware - {TEXT}:
        return None
    if BOARDS[reg['init']]:
        fields['board'] = f'Board::{BOARDS[reg["init"]]}'
    return fields


def select(name, video, media, chips, bios):
    if video['width'] not in ('304', '320') or video['height'] != '224':
        return None
    # The DAT includes BIOS dependencies after the cartridge. A clone needs
    # its own complete, non-merged archive including shared parent members.
    if not chips or (name not in OWN_BIOS and media[len(chips):] != bios):
        return None
    if [(str(n), f'{crc:08x}' if crc else None) for _, n, crc in chips] != [
            (m['size'], m.get('crc')) for m in media[:len(chips)]]:
        return None
    unused = [(n, crc) for role, n, crc in chips if not role and crc]
    chips = [chip for chip in chips if chip[0]]
    if sum(n for _, n, _ in chips) >= MAX_CARTRIDGE or len(chips) > 60:
        return None
    if any(not n or n % 64 for _, n, _ in chips):
        return None
    p, s, c, m, v, b = [[(n, crc) for role, n, crc in chips if role & 7 == i] for i in range(1, 7)]
    # NeoLoadADPCM walks consecutive A then B slots. B is allocated by
    # summed lengths, not by padded count. Keep only uniform B sockets.
    if b and ([role for role, _, _ in chips[-len(v)-len(b):]] != [5]*len(v) + [6]*len(b)
              or any(size != b[0][0] for size, _ in b)):
        return None
    if not p or sum(n for n, _ in p) > 0x900000:
        return None
    if len(s) > 1 or any(n not in (0x10000, 0x20000) for n, _ in s):
        return None
    if len(m) != 1 or not 0x10000 <= m[0][0] <= 0x80000 or (v and max(v)[0] > v[0][0]):
        return None
    if not c or len(c) % 2 or any(a[0] != b[0] for a, b in zip(c[::2], c[1::2])):
        return None
    return dict(program=p, fixed=s, sprites=c, sound=m, samples=v, delta=b, unused=unused)


def generate(source):
    dat, driver = inventory.upstream(source, 'src/burn/drv/' + inventory.SOURCE)
    games = inventory.games(dat)
    text = driver.decode('utf-8')
    records = registrations(games, text)
    bios = [dict(m.attrib, merge=m.attrib['name']) for m in games['neogeo'].findall('rom')]
    layouts = dict(sockets(text))
    yield f'// Socket identities from FBNeo {inventory.PIN[:8]}. See docs/reference.md and tools/mvs_catalog.py.'
    yield 'use super::{Board, Member, PLAIN, Panel, Placement, Set, Wiring};'
    yield ''
    yield '#[rustfmt::skip]'
    yield 'pub(super) const SETS: &[Set] = &['
    for name, game in sorted(games.items()):
        if game.get('isbios') == 'yes':
            continue
        reg = records[name]
        fields = wiring(name, reg)
        if fields is None:
            continue
        video = game.find('video').attrib
        media = [m.attrib for m in game.findall('rom')]
        layout = select(name, video, media, layouts.get(reg['rom_info']), bios)
        # Only encrypted sprites can hold the text layer.
        if layout is None or bool(layout['fixed']) == ('Cmc' in fields.get('wiring', '')):
            continue
        yield '    Set {'
        yield f'        id: "{name}",'
        for key, value in fields.items():
            yield f'        {key}: {value},'
        yield f'        width: {video["width"]},'
        if name in OWN_BIOS:
            default, *alternates = OWN_BIOS[name]
            yield f'        bios: Some({member(*default)}),'
            layout['unused'].extend(alternates)
        for key, members in layout.items():
            value = ', '.join(member(*socket) for socket in members)
            if key == 'sound':
                yield f'        {key}: {value},'
            elif key == 'fixed' and members:
                yield f'        {key}: Some({value}),'
            elif members:
                yield f'        {key}: &[{value}],'
        yield '        ..PLAIN'
        yield '    },'
    yield '];'


def member(size, crc):
    return f'Member::new({size:#x}, 0x{crc:08x})'


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    args = parser.parse_args()
    print('\n'.join(generate(args.source)))
