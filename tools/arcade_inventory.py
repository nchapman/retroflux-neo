# SPDX-License-Identifier: MIT
"""Reconcile pinned FBNeo arcade metadata with Rust catalog identities, without ROMs."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET


PIN = '88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab'
DAT = 'dats/FinalBurn Neo (ClrMame Pro XML, Arcade only).dat'
ROOT = Path(__file__).resolve().parents[1]


def upstream(source):
    def git(*args):
        return subprocess.check_output(['git', '--no-replace-objects', '-C', source, *args])

    head = git('rev-parse', 'HEAD').decode().strip()
    if head != PIN:
        raise ValueError(f'expected FBNeo {PIN}, got {head}')
    # Read committed blobs, never a possibly patched worktree or generated DAT.
    return tuple(git('cat-file', 'blob', f'{PIN}:{path}') for path in (DAT, 'gamelist.txt'))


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


def rust_entries(text, board):
    """Narrow adapter for the literal SETS arrays. Reject unknown layouts."""
    text = re.sub(r'//[^\n]*', '', text)
    table = re.search(r'\bconst SETS: &\[Set\] = &\[\n(.*?)^\];', text, re.S | re.M)
    error = f'unrecognized {board} SETS layout; supply --catalog'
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
        if board == 'mvs':
            program = re.search(r'program: (?:&\[\s*)?Member::new\((0x\w+), (0x\w+)\)', block)
            if not program:
                raise ValueError(error)
            yield name[1], int(program[1], 0), int(program[2], 0)
        else:
            lane = re.search(r'lanes: &\[\s*pair\((0x\w+),', block)
            size = re.search(r'\[Member::new\((0x\w+), high\),', text)
            if not lane or not size:
                raise ValueError(error)
            yield name[1], int(size[1], 0), int(lane[1], 0)


def catalog_entries(path):
    if path is None:
        for board, file in [('mvs', 'src/catalog.rs'), ('cps1', 'src/cps/catalog.rs')]:
            yield from rust_entries((ROOT / file).read_text(encoding='utf-8'), board)
        return
    for number, line in enumerate(path.read_text(encoding='utf-8').splitlines(), 1):
        match = re.fullmatch(r'(\S+)\t([1-9][0-9]*)\t([0-9a-fA-F]{8})', line)
        if not match:
            raise ValueError(f'catalog line {number}: expected ID<TAB>decimal bytes<TAB>8 hex CRC')
        yield match[1], int(match[2]), int(match[3], 16)


def inventory(dat, gamelist, entries):
    labels = hardware_labels(gamelist)
    root = ET.fromstring(dat)
    records = root.findall('game')
    games = {game.attrib['name']: game for game in records}
    if not games or len(games) != len(records):
        raise ValueError('empty DAT or duplicate game name')
    catalog = {}
    for name, size, crc in entries:
        if name in catalog:
            raise ValueError(f'duplicate Rust catalog ID: {name}')
        if name not in games or games[name].get('isbios') == 'yes':
            raise ValueError(f'not an arcade game driver: {name}')
        member = {'size': size, 'crc': f'{crc:08x}'}
        if not any(rom.get('size') == str(size) and rom.get('crc') == member['crc']
                   for rom in games[name].findall('rom')):
            raise ValueError(f'{name}: catalog program identity absent from DAT')
        catalog[name] = member

    rows = []
    families = defaultdict(Counter)
    counts = Counter(entries=len(games), catalogued=len(catalog), bios=0, parents=0, clones=0)
    external_samples = set()
    for name, game in sorted(games.items()):
        if game.get('isbios') == 'yes':
            kind, status = 'bios', 'dependency'
            counts['bios'] += 1
        else:
            kind = 'clone' if game.get('cloneof') else 'parent'
            counts[kind + 's'] += 1
            status = 'catalogued' if name in catalog else 'missing'
        family = labels.get(name)
        families[family or '(unknown)'][status] += 1
        for key in ('cloneof', 'romof', 'sampleof'):
            target = game.get(key)
            if target:
                counts[key] += 1
                if target not in games:
                    if key != 'sampleof':
                        raise ValueError(f'{name}: unresolved {key} {target}')
                    external_samples.add(target)
        driver = game.find('driver')
        rows.append({
            'name': name, 'kind': kind, 'family': family, 'sourcefile': game.get('sourcefile'),
            'title': game.findtext('description'), 'year': game.findtext('year'),
            'manufacturer': game.findtext('manufacturer'),
            'cloneof': game.get('cloneof'), 'romof': game.get('romof'), 'sampleof': game.get('sampleof'),
            'disks': len(game.findall('disk')), 'samples': len(game.findall('sample')),
            'upstream_status': driver.get('status') if driver is not None else None,
            'rust_catalog': status, 'program_member': catalog.get(name),
        })
    counts['drivers'] = counts['parents'] + counts['clones']
    counts['missing'] = counts['drivers'] - counts['catalogued']
    return {'revision': PIN, 'counts': counts, 'families': families,
            'external_sample_sets': sorted(external_samples), 'entries': rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path, help='pinned FBNeo Git checkout')
    parser.add_argument('--catalog', type=Path, help='replace Rust adapters with a catalog TSV export')
    parser.add_argument('--json', action='store_true', help='print full inventory instead of counts')
    args = parser.parse_args()
    try:
        result = inventory(*upstream(args.source), catalog_entries(args.catalog))
        result['catalog_source'] = 'tsv' if args.catalog else 'rust'
    except (OSError, ValueError, ET.ParseError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    json.dump(result if args.json else result['counts'], sys.stdout, sort_keys=True, indent=2)
    print()


if __name__ == '__main__':
    main()
