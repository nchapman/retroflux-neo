# SPDX-License-Identifier: MIT
"""Reconcile pinned FBNeo arcade metadata with Rust catalog identities, without ROMs."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import posixpath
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


def driver_sources(source, paths):
    prefix = 'src/burn/drv/'
    for path, text in source_blobs(source, (prefix + p for p in paths if p)):
        yield path[len(prefix):], text


def source_blobs(source, paths):
    # Read each batch from one pinned Git process in request order.
    paths = sorted(paths)
    request = ''.join(f'{PIN}:{path}\n' for path in paths)
    data = subprocess.check_output(['git', '--no-replace-objects', '-C', source,
                                    'cat-file', '--batch'], input=request.encode())
    offset = 0
    for path in paths:
        start = data.index(b'\n', offset) + 1
        header = data[offset:start].split()
        if len(header) != 3 or header[1] != b'blob':
            raise ValueError(f'expected source blob for {path}')
        end = start + int(header[2])
        yield path, data[start:end].decode('utf-8', errors='replace')
        offset = end + 1


# Field offsets follow src/burn/burnint.h at PIN. Keep callback names scoped
# to the translation unit; DrvInit on different boards is not one function.
FIELDS = ('flags players hardware genre family zip rom_info rom_name disk_info disk_name '
          'sample_info sample_name inputs dips init exit frame redraw scan').split()


def registrations(text):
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
        yield name, dict(symbol=symbol, **dict(zip(FIELDS, fields[12:31], strict=True)))


def attach_sources(result, sources):
    rows = {(row['sourcefile'], row['name']): row for row in result['entries']}
    for path, text in sources:
        for name, record in registrations(text):
            row = rows.get((path, name))
            # BIOS and multi-slot system registrations can share a name.
            if row is None or (row['kind'] == 'bios') != ('BDF_BOARDROM' in record['flags']):
                continue
            # A disabled alternate title can repeat identical wiring.
            if 'registration' in row and row['registration'] != record:
                raise ValueError(f'ambiguous registration for {name} in {path}')
            row['registration'] = record
    result['unresolved_registrations'] = [row['name'] for row in rows.values()
                                          if 'registration' not in row]
    result['counts']['registrations'] = len(rows) - len(result['unresolved_registrations'])
    result['counts']['source_files'] = len({path for path, _ in rows if path})
    result['counts']['hardware_expressions'] = len({row['registration']['hardware']
                                                   for row in rows.values() if 'registration' in row})


def include_dirs(makefile):
    # Resolve only the common literal directory declarations. Never evaluate
    # makefiles, shell expressions, or host/compiler include paths.
    values = {'MAIN_FBNEO_DIR': 'src'}
    for line in makefile.replace('\\\n', ' ').splitlines():
        key, sep, rhs = line.partition(':=')
        key = key.strip()
        if not sep or not (key.endswith('_DIR') or key == 'INCLUDE_DIRS'):
            continue
        resolved = re.sub(r'\$\((\w+)\)', lambda m: values.get(m[1], m[0]), rhs.strip())
        if key == 'INCLUDE_DIRS':
            dirs = resolved.split()
            if not dirs or any('$' in d or not d.startswith('src/') for d in dirs):
                raise ValueError('unsupported libretro INCLUDE_DIRS')
            return dirs
        values[key] = resolved
    raise ValueError('missing libretro INCLUDE_DIRS')


def include_edges(path, text, files, dirs):
    # Keep conditional branches, but ignore comments and quoted comment markers.
    text = re.sub(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/',
                  lambda m: m[0] if m[0].startswith('"') else ' ', text, flags=re.S)
    found, unresolved = set(), set()
    for token in re.findall(r'^[ \t]*#[ \t]*include\b([^\n]*)', text, re.M):
        token = token.strip()
        local = token.startswith('"') and token.endswith('"')
        if not local and not (token.startswith('<') and token.endswith('>')):
            unresolved.add(token)
            continue
        search = [posixpath.dirname(path), *dirs] if local else dirs
        for directory in search:
            candidate = posixpath.normpath(posixpath.join(directory, token[1:-1]))
            if candidate in files:
                found.add(candidate)
                break
        else:
            unresolved.add(token)
    return {'includes': sorted(found), 'unresolved': sorted(unresolved)}


def reachable(root, graph):
    seen = {root}
    pending = [root]
    while pending:
        for target in graph[pending.pop()]['includes']:
            if target not in seen:
                pending.append(target)
                seen.add(target)
    return sorted(seen - {root})


def attach_dependencies(result, source, drivers):
    files = set(subprocess.check_output(['git', '--no-replace-objects', '-C', source,
                'ls-tree', '-r', '--name-only', '-z', PIN, 'src']).decode().split('\0'))
    (_, makefile), = source_blobs(source, ['src/burner/libretro/Makefile.common'])
    dirs = include_dirs(makefile)
    graph = {}
    batch = {'src/burn/drv/' + path: text for path, text in drivers.items()}
    while batch:
        required = set()
        for path, text in batch.items():
            graph[path] = include_edges(path, text, files, dirs)
            required.update(graph[path]['includes'])
        missing = required - graph.keys()
        batch = dict(source_blobs(source, missing)) if missing else {}
    result['include_graph'] = graph
    result['driver_includes'] = {path: reachable('src/burn/drv/' + path, graph)
                                 for path in sorted(drivers)}
    result['counts'].update(include_files=len(graph),
                            include_edges=sum(len(v['includes']) for v in graph.values()),
                            unresolved_includes=sum(len(v['unresolved']) for v in graph.values()))


def attach_media_chains(result):
    by_name = {row['name']: row for row in result['entries']}
    for row in by_name.values():
        for edge in ('romof', 'sampleof'):
            chain = []
            target = row[edge]
            while target:
                if target == row['name'] or target in chain:
                    raise ValueError(f"{row['name']}: cyclic {edge} dependency at {target}")
                chain.append(target)
                # External sample sets have no further DAT edges.
                target = by_name[target][edge] if target in by_name else None
            row[edge + '_chain'] = chain
    result['counts']['drivers_with_bios_dependency'] = sum(
        row['kind'] != 'bios' and any(by_name[name]['kind'] == 'bios'
                                      for name in row['romof_chain'])
        for row in by_name.values())


def attach_variants(result):
    fields = 'hardware players inputs dips init exit frame redraw scan'.split()
    groups = defaultdict(list)
    for row in result['entries']:
        if row['kind'] == 'bios' or 'registration' not in row:
            continue
        key = (row['sourcefile'], *(row['registration'][f] for f in fields))
        groups[key].append(row)
    variants = []
    for key, rows in sorted(groups.items()):
        coverage = Counter(row['rust_catalog'] for row in rows)
        variants.append(dict(zip(['sourcefile', *fields], key, strict=True),
                             drivers=sorted(row['name'] for row in rows), coverage=coverage))
    result['variants'] = variants
    result['counts']['registration_variants'] = len(variants)
    result['counts']['variants_without_catalog'] = sum(not v['coverage']['catalogued']
                                                       for v in variants)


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
        elif board == 'pac':
            chip = re.search(r'program: &\[\s*(small|large|huge)\((0x\w+)\)', block)
            if not chip:
                raise ValueError(error)
            size = re.search(rf'const fn {chip[1]}\(crc: u32\) -> Member \{{\s*'
                             r'Member::new\((\d+), crc\)\s*\}', text)
            if not size:
                raise ValueError(error)
            yield name[1], int(size[1]), int(chip[2], 0)
        else:
            lane = re.search(r'lanes: &\[\s*pair\((0x\w+),', block)
            size = re.search(r'\[Member::new\((0x\w+), high\),', text)
            if not lane or not size:
                raise ValueError(error)
            yield name[1], int(size[1], 0), int(lane[1], 0)


def catalog_entries(path):
    if path is None:
        for board, file in [('mvs', 'src/catalog/sets.rs'), ('cps1', 'src/cps/catalog.rs'),
                            ('pac', 'src/pac/sets.rs')]:
            source = (ROOT / file).read_text(encoding='utf-8')
            yield from rust_entries(source, board)
            if board == 'cps1':
                # Revisions use the parent's lane constructor and its socket size.
                helpers, _, _ = source.partition('const SETS:')
                variants = (ROOT / 'src/cps/variants.rs').read_text(encoding='utf-8')
                yield from rust_entries(helpers + variants, board)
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
            'media': {tag: [entry.attrib for entry in game.findall(tag)]
                      for tag in ('rom', 'disk', 'sample')},
            'video': game.find('video').attrib if game.find('video') is not None else None,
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
        paths = {entry['sourcefile'] for entry in result['entries']}
        drivers = dict(driver_sources(args.source, paths))
        attach_sources(result, drivers.items())
        attach_variants(result)
        attach_media_chains(result)
        attach_dependencies(result, args.source, drivers)
        result['catalog_source'] = 'tsv' if args.catalog else 'rust'
    except (OSError, ValueError, ET.ParseError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    json.dump(result if args.json else result['counts'], sys.stdout, sort_keys=True, indent=2)
    print()


if __name__ == '__main__':
    main()
