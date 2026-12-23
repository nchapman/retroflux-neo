# SPDX-License-Identifier: MIT
"""Check the registration against the published reviews, without private files."""

import hashlib
import json
from pathlib import Path
import re
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[1]
GAMEPLAY = ROOT / 'suites/gameplay'
PROJECT = tomllib.loads((ROOT / 'retroflux.toml').read_text())


def reviewed_trials():
    # The first two reviews predate the parent-named trials and checksum table.
    runbook = (GAMEPLAY / 'README.md').read_text()
    mslug, puzzle = re.findall(r'Lock (?:file|SHA-256): `([a-f0-9]{64})`', runbook)
    trials = {
        'mvs-pilot-04': ('mvs', 'mslug', mslug),
        'puzzle-pilot-01': ('mvs', 'pbobblen', puzzle),
    }
    review = (GAMEPLAY / 'diagnostics/frozen.md').read_text()
    hashes = dict(re.findall(r'\| `(\w+)` \| `([a-f0-9]{64})` \|', review))
    for board, name in re.findall(r'\| (MVS|CPS-\d) \| `([\w-]+)` \|', review):
        parent = name.split('-')[0]
        trials[name] = (board.lower().replace('-', ''), parent, hashes[parent])
    return trials


class DiagnosticsTest(unittest.TestCase):
    def test_reviewed_lock_belongs_to_named_trial(self):
        trials = reviewed_trials()
        self.assertEqual(len(trials), 20)
        self.assertEqual(set(PROJECT['suites']), set(trials))
        self.assertEqual(PROJECT['project']['workspace'], '.retroflux')
        for name, (mode, parent, digest) in trials.items():
            with self.subTest(name=name):
                suite = PROJECT['suites'][name]
                self.assertEqual(suite['group'], 'diagnostics')
                self.assertEqual(suite.get('kind', 'frozen'), 'frozen')
                self.assertEqual(suite['mode'], mode)
                self.assertEqual(suite['workspace'], f'trials/{name}')
                stem = f'suites/gameplay/diagnostics/{name}'
                self.assertEqual(suite['plan'], stem + '.json')
                self.assertEqual(suite['pins'], stem + '.sha256')
                plan = (ROOT / suite['plan']).read_bytes()
                self.assertEqual((ROOT / suite['pins']).read_text().splitlines(), [
                    f"{hashlib.sha256(plan).hexdigest()}  {suite['plan']}",
                    f'{digest}  .retroflux/trials/{name}/lock.json',
                ])
                case, = json.loads(plan)['cases']
                self.assertEqual(case['content'], f'roms/{parent}.zip')
                self.assertEqual(case['recording'], f"recordings/{case['id']}.rfr")
                self.assertEqual(case['compare'], 'video,audio,av,system')

    def test_replay_profiles(self):
        for name, suite in PROJECT['suites'].items():
            with self.subTest(name=name):
                mvs = suite['mode'] == 'mvs'
                preset = 'mvs.json' if mvs else 'cps1.json'
                profile = json.loads((GAMEPLAY / 'presets' / preset).read_bytes())
                plan = json.loads((ROOT / suite['plan']).read_bytes())
                self.assertEqual(plan['reference_options'], profile['reference_options'])
                self.assertEqual(plan.get('firmware'), profile.get('firmware'))
                mode = PROJECT['modes'][suite['mode']]
                self.assertEqual(mode.get('candidate_options', []),
                                 ['retroflux_neo_clock=verification'] if mvs else [])


if __name__ == '__main__':
    unittest.main()
