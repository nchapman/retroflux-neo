# SPDX-License-Identifier: MIT
"""Check stack accounting without invoking OS sampling tools."""

import unittest

import profile_sample as sampler


class SampleTest(unittest.TestCase):
    def test_mac_charges_only_residual_samples(self):
        lines = ['Call graph:', '  9 startup', '  + 7 mvs_profile::profile_window (in binary)',
                 '  + ! 5 video', '  + ! 1 audio', '  + 2 boot', '']
        stacks = sampler._fold(sampler._mac_paths(lines))
        self.assertEqual({s['frames'][-1]: s['count'] for s in stacks},
                         {'mvs_profile::profile_window': 1, 'video': 5, 'audio': 1})

    def test_linux_scopes_leaf_first_stacks_and_scrubs_paths(self):
        lines = ['100.123:', '  abc /private/path (binary)',
                 '  300 profile_window+0x30 (binary)', '  001 start (binary)', '']
        stacks = sampler._fold(sampler._perf_paths(lines * 2))
        self.assertEqual(stacks, [{'frames': ['profile_window', '[unknown]'], 'count': 2}])

    def test_missing_window_blocks_report(self):
        with self.assertRaisesRegex(ValueError, 'No profile_window'):
            sampler._fold([(['boot', 'not_profile_window'], 1)])


if __name__ == '__main__':
    unittest.main()
