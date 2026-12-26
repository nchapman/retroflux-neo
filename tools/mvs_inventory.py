# SPDX-License-Identifier: MIT
"""Reconcile pinned FBNeo Neo Geo MVS drivers with Rust catalog identities, without ROMs."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import xml.etree.ElementTree as ET


PIN = '88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab'
DAT = 'dats/FinalBurn Neo (ClrMame Pro XML, Arcade only).dat'
ROOT = Path(__file__).resolve().parents[1]
SOURCE = 'neogeo/d_neogeo.cpp'
# FBNeo's own labels. One homebrew cartridge has only the general one.
LABELS = 'Neo Geo MVS', 'Neo Geo AES', 'Neo Geo'
CATALOG = ROOT / 'src/catalog/sets.rs'


def upstream(source, companion):
    def git(*args):
        return subprocess.check_output(['git', '--no-replace-objects', '-C', source, *args])

    head = git('rev-parse', 'HEAD').decode().strip()
    if head != PIN:
        raise ValueError(f'expected FBNeo {PIN}, got {head}')
    # Read committed blobs, never a possibly patched worktree or generated DAT.
    return tuple(git('cat-file', 'blob', f'{PIN}:{path}') for path in (DAT, companion))


def games(dat):
    records = {}
    for game in ET.fromstring(dat).findall('game'):
        if game.get('sourcefile') != SOURCE:
            continue
        name = game.attrib['name']
        if name in records:
            raise ValueError(f'duplicate DAT game: {name}')
        records[name] = game
    if not records:
        raise ValueError(f'no DAT records for {SOURCE}')
    return records


def hardware_labels(data):
    # Fixed byte columns: even a title containing a literal pipe is valid.
    lines = iter(data.splitlines())
    header = next((line for line in lines if line.startswith(b'| name ')), b'')
    if b'| hardware ' not in header:
        raise ValueError('missing gamelist hardware column')
    start = header.index(b'| hardware ')
    end = header.index(b'|', start + 1)
    labels = {}
    for line in lines:
        if not line.startswith(b'|'):
            continue
        name = line.split(b'|', 2)[1].strip().decode('ascii')
        label = line[start + 1:end].strip().decode('utf-8') or None
        if name in labels and labels[name] != label:
            raise ValueError(f'conflicting hardware labels for {name}')
        labels[name] = label
    return labels


def rust_entries(text):
    """Narrow adapter for the literal SETS arrays. Reject unknown layouts."""
    text = re.sub(r'//[^\n]*', '', text)
    table = re.search(r'\bconst SETS: &\[Set\] = &\[\n(.*?)^\];', text, re.S | re.M)
    error = 'unrecognized MVS SETS layout'
    if not table:
        raise ValueError(error)
    body = table[1]
    literal = re.compile(r'^    Set \{\n(.*?)^    \},', re.S | re.M)
    blocks = literal.findall(body)
    if not blocks or literal.sub('', body).strip() or len(blocks) != body.count(' id:'):
        raise ValueError(error)
    for block in blocks:
        name = re.search(r'^        id: "([^"]+)",', block, re.M)
        if not name:
            raise ValueError(error)
        program = re.search(r'program: &\[Member::new\((0x\w+), (0x\w+)\)', block)
        if not program:
            raise ValueError(error)
        yield name[1], int(program[1], 0), int(program[2], 0)


def inventory(dat, gamelist, entries):
    labels = hardware_labels(gamelist)
    drivers = {name: game for name, game in games(dat).items() if game.get('isbios') != 'yes'}
    catalog = set()
    for name, size, crc in entries:
        if name in catalog:
            raise ValueError(f'duplicate Rust catalog ID: {name}')
        if name not in drivers or labels.get(name) not in LABELS:
            raise ValueError(f'not a Neo Geo cartridge driver: {name}')
        # The generator checks every socket. Here guard against stale IDs with P1.
        first = drivers[name].find('rom')
        if first is None or first.get('size') != str(size) or first.get('crc') != f'{crc:08x}':
            raise ValueError(f'{name}: catalog program identity differs from DAT')
        catalog.add(name)

    mvs = {name for name in drivers if labels.get(name) == 'Neo Geo MVS'}
    if not mvs:
        raise ValueError('no Neo Geo MVS drivers in gamelist and DAT')
    clones = {name for name in mvs if drivers[name].get('cloneof')}

    def counts(names):
        return dict(total=len(names), catalogued=len(names & catalog), missing=len(names - catalog))

    return {'revision': PIN, 'Neo Geo MVS': dict(parents=counts(mvs - clones),
                                                clones=counts(clones), total=counts(mvs)),
            'Other labels catalogued': {name: labels[name] for name in sorted(catalog - mvs)}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path, help='pinned FBNeo Git checkout')
    args = parser.parse_args()
    try:
        dat, gamelist = upstream(args.source, 'gamelist.txt')
        result = inventory(dat, gamelist, rust_entries(CATALOG.read_text(encoding='utf-8')))
    except (OSError, ValueError, ET.ParseError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
