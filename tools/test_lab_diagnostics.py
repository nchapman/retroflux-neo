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
ACCEPTANCE = PROJECT['suites']['mvs-v1']


def reviewed_trials():
    # The first two reviews predate the parent-named trials and checksum table.
    runbook = (GAMEPLAY / 'README.md').read_text()
    mslug, puzzle = re.findall(r'Lock (?:file|SHA-256): `([a-f0-9]{64})`', runbook)
    trials = {
        'mvs-pilot-04': ('mslug', mslug),
        'puzzle-pilot-01': ('pbobblen', puzzle),
    }
    review = (GAMEPLAY / 'diagnostics/frozen.md').read_text()
    hashes = dict(re.findall(r'\| `(\w+)` \| `([a-f0-9]{64})` \|', review))
    for name in re.findall(r'\| `([\w-]+-pilot-\d+)` \|', review):
        parent = name.split('-')[0]
        trials[name] = (parent, hashes[parent])
    return trials


class DiagnosticsTest(unittest.TestCase):
    def test_reviewed_lock_belongs_to_named_trial(self):
        trials = reviewed_trials()
        self.assertEqual(len(trials), 14)
        self.assertEqual(set(PROJECT['modes']), {'mvs'})
        self.assertEqual(set(PROJECT['suites']), set(trials) | {'mvs-v1', 'shared-ng'})
        self.assertEqual(PROJECT['project']['workspace'], '.retroflux')
        for name, (parent, digest) in trials.items():
            with self.subTest(name=name):
                suite = PROJECT['suites'][name]
                self.assertEqual(suite['group'], 'diagnostics')
                self.assertEqual(suite.get('kind', 'frozen'), 'frozen')
                self.assertEqual(suite['mode'], 'mvs')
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
        profile = json.loads((GAMEPLAY / 'presets/mvs.json').read_bytes())
        self.assertEqual(PROJECT['modes']['mvs']['candidate_options'],
                         ['retroflux_ng_clock=verification'])
        for name, suite in PROJECT['suites'].items():
            with self.subTest(name=name):
                plan = json.loads((ROOT / suite['plan']).read_bytes())
                self.assertEqual(plan['reference_options'], profile['reference_options'])
                self.assertEqual(plan['firmware'], profile['firmware'])


class SharedAcceptanceTest(unittest.TestCase):
    def test_shared_gameplay_is_required_in_mvs_mode(self):
        suite = PROJECT['suites']['shared-ng']
        self.assertEqual(suite['group'], 'acceptance')
        self.assertEqual(suite['mode'], 'mvs')
        self.assertEqual(suite.get('kind', 'frozen'), 'frozen')
        self.assertEqual(suite['workspace'], 'gameplay/shared-ng')
        stem = 'suites/gameplay/acceptance/shared-ng'
        self.assertEqual(suite['plan'], stem + '.json')
        self.assertEqual(suite['pins'], stem + '.sha256')
        plan = (ROOT / suite['plan']).read_bytes()
        plan_pin, lock_pin = (ROOT / suite['pins']).read_text().splitlines()
        self.assertEqual(plan_pin, f"{hashlib.sha256(plan).hexdigest()}  {suite['plan']}")
        self.assertRegex(lock_pin, r'^[a-f0-9]{64}  \.retroflux/gameplay/shared-ng/lock\.json$')
        cases = json.loads(plan)['cases']
        self.assertEqual(len(cases), 40)
        self.assertEqual([case['id'] for case in cases if case.get('fast')], ['mslug'])


class AcceptanceTest(unittest.TestCase):
    def setUp(self):
        self.plan = (ROOT / ACCEPTANCE['plan']).read_bytes()
        self.settings = json.loads(self.plan)
        self.cases = self.settings.pop('cases')
        self.review = (GAMEPLAY / 'acceptance/review.md').read_text()

    def test_registration_pins_the_reviewed_lock(self):
        self.assertEqual(ACCEPTANCE['group'], 'acceptance')
        self.assertEqual(ACCEPTANCE.get('kind', 'frozen'), 'frozen')
        self.assertEqual(ACCEPTANCE['workspace'], 'gameplay/mvs-v1')
        lock, = re.findall(r'Lock SHA-256: `([a-f0-9]{64})`', self.review)
        self.assertEqual((ROOT / ACCEPTANCE['pins']).read_text().splitlines(), [
            f"{hashlib.sha256(self.plan).hexdigest()}  {ACCEPTANCE['plan']}",
            f'{lock}  .retroflux/gameplay/mvs-v1/lock.json',
        ])

    def test_cases_are_unchanged_diagnostics_that_passed_review(self):
        passed = re.findall(r'\| `([\w-]+-pilot-\d+)` \|.*\| Accepted \|', self.review)
        self.assertTrue(passed)
        plans = [json.loads((GAMEPLAY / f'diagnostics/{name}.json').read_bytes())
                 for name in passed]
        self.assertEqual(self.cases, [plan.pop('cases')[0] for plan in plans])
        for name, settings in zip(passed, plans):
            with self.subTest(name):  # options, firmware and required tags
                self.assertEqual(self.settings, settings)

    def test_every_diagnostic_has_a_disposition(self):
        reviewed = re.findall(r'^\| `([\w-]+-pilot-\d+)` \|', self.review, re.M)
        self.assertEqual(sorted(reviewed), sorted(reviewed_trials()))


if __name__ == '__main__':
    unittest.main()
