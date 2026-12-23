# SPDX-License-Identifier: MIT
"""Prepare MVS profiler input. Lab workload v1 cannot carry a BIOS or intact ZIP."""

import hashlib
import json
from pathlib import Path
import tomllib


def workload(root, config, name, ids):
    """Bind a Lab-doctored selection to its public plan and original private lock."""
    suite = config['suites'][name]
    trial = Path(config['project']['workspace']) / suite['workspace']
    plan_path = Path(suite['plan'])
    lock_path = trial / 'lock.json'
    plan_bytes = (root / plan_path).read_bytes()
    lock_bytes = (root / lock_path).read_bytes()
    if (root / suite['pins']).read_text().splitlines() != [
        f'{hashlib.sha256(plan_bytes).hexdigest()}  {plan_path.as_posix()}',
        f'{hashlib.sha256(lock_bytes).hexdigest()}  {lock_path.as_posix()}',
    ]:
        raise ValueError(f'{name}: plan or lock pin mismatch')
    plan, lock = json.loads(plan_bytes), json.loads(lock_bytes)
    mode = config['modes']['mvs']
    preset = json.loads((root / mode['presets']).read_bytes())
    if (lock['plan'] != plan or plan['firmware'] != preset['firmware']
            or plan['reference_options'] != preset['reference_options']):
        raise ValueError(f'{name}: frozen MVS profile mismatch')
    local = tomllib.loads((root / 'retroflux.local.toml').read_text())
    bios = root / local['paths']['firmware']['neogeo.zip']
    routes = []
    for case in plan['cases']:
        key = case['id']
        if key not in ids:
            continue
        pin = lock['expected'][key]
        if pin['shutdown'] or pin['frames'] <= 0:
            raise ValueError(f'{name}/{key}: expected a complete nonempty replay')
        routes.append(dict(suite=name, id=key, mode=suite['mode'],
                           candidate_options=mode['candidate_options'],
                           content=str(root / trial / case['content']), content_id=pin['content'],
                           recording=str(root / trial / case['recording']),
                           recording_checksum=pin['recording_checksum'], frames=pin['frames']))
    return dict(schema='retroflux.mvs-profile.v1', project=config['project']['name'],
                firmware=str(bios), cases=routes)
