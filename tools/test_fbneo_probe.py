# SPDX-License-Identifier: MIT
"""Check the generated media and comparison rules without either core."""

from pathlib import Path
import sys
import unittest
import zlib

sys.path.insert(0, str(Path(__file__).with_name('fbneo-probe')))
import media
import programs
import run


class MediaTest(unittest.TestCase):
    def test_forged_chips_have_the_catalog_size_and_crc(self):
        chip = media.forge(64, 0x12345678, b'program')
        self.assertEqual((len(chip), zlib.crc32(chip)), (64, 0x12345678))
        self.assertTrue(chip.startswith(b'program\0'))

    def test_oversized_programs_are_rejected_instead_of_truncated(self):
        with self.assertRaisesRegex(ValueError, 'do not fit'):
            media.forge(64, 0, bytes(61))

    def test_a_seed_always_produces_the_same_case(self):
        for name, program in programs.PROGRAMS.items():
            with self.subTest(name):
                first, second = program(3, small=True), program(3, small=True)
                self.assertEqual((first.bios, first.cart, first.sound, first.system_sound),
                                 (second.bios, second.cart, second.sound, second.system_sound))


class CompareTest(unittest.TestCase):
    def setUp(self):
        self.case = media.Case([], 2)
        self.frames = [(None, b'\0\0', b'ab'), (b'image', b'\1\0', b'cd')]

    def test_equal_output_has_no_differences(self):
        self.assertEqual(run.differences(self.case, self.frames, list(self.frames)), [])

    def test_each_channel_reports_its_first_differing_frame(self):
        actual = [(b'image', b'\0\0', b'ab'), (b'image', b'\1\0', b'cX')]
        video, ram = run.differences(self.case, self.frames, actual)
        self.assertIn('video frame 0', video)
        self.assertIn('ram frame 1: 1 bytes from 0x1: expected 64, got 58', ram)

    def test_a_short_run_is_a_difference(self):
        self.assertTrue(run.differences(self.case, self.frames, self.frames[:1]))

    def test_another_cartridge_shares_only_ram(self):
        self.case.panel = 'paddle'
        actual = [(b'x', b'x', ram) for _, _, ram in self.frames]
        self.assertEqual(run.differences(self.case, self.frames, actual), [])

    def test_a_truncated_script_is_not_a_match(self):
        ram = bytearray(b'\x5a' * 0x10000)
        self.assertEqual(programs.idle('bus', self.case, [(None, b'', ram)]),
                         'the program did not finish')
        at = programs.DONE & 0xffff
        ram[at:at + 2] = b'\xaa\x55'
        self.assertIsNone(programs.idle('bus', self.case, [(None, b'', ram)]))

    def test_finishing_only_before_a_reset_is_not_a_match(self):
        done, cleared = bytearray(b'\x5a' * 0x10000), bytearray(b'\x5a' * 0x10000)
        at = programs.DONE & 0xffff
        done[at:at + 2] = b'\xaa\x55'
        self.case.reset_at = 1
        frames = [(None, b'', done), (None, b'', cleared)]
        self.assertEqual(programs.idle('reset', self.case, frames),
                         'the program did not finish')

    def test_two_cores_that_do_nothing_are_not_a_match(self):
        still = [(b'image', bytes(4), bytes(0x10000))] * 8
        for name in programs.PROGRAMS:
            with self.subTest(name):
                self.assertIsNotNone(programs.idle(name, self.case, still))


    def test_a_finished_program_must_still_have_done_its_work(self):
        ram = bytearray(0x10000)
        at = programs.DONE & 0xffff
        ram[at:at + 2] = b'\xaa\x55'
        still = [(b'image', bytes(4), bytes(ram))] * 8
        self.case.sound = b'\xad\xd3\x0c' * 10
        for name, reason in [
                ('video', 'only 1 different images'), ('widths', 'only 1 different images'),
                ('sound', 'only 0 audible frames'),
                ('z80', 'different Z80 digests in a row'),
                ('interrupts', 'changes of the Z80 reply'),
                ('watchdog', 'the watchdog did not restart the program'),
                ('bus', 'only 0 bytes of results')]:
            with self.subTest(name):
                self.assertIn(reason, programs.idle(name, self.case, still))
        self.case.reset_at = 3
        self.assertEqual(programs.idle('reset', self.case, still),
                         'the reset did not hide an image')

    def test_a_wrapped_program_keeps_its_own_checks(self):
        for wrapper in (programs.reset, programs.firmware):
            with self.subTest(wrapper.__name__):
                self.assertIn(wrapper(0).wraps, programs.PROGRAMS)
        self.case.wraps = 'sound'
        still = [(b'image', bytes(4), bytes(0x10000))] * 8
        self.assertEqual(programs.idle('firmware', self.case, still), 'only 0 audible frames')


class FixtureTest(unittest.TestCase):
    def test_trailing_zeros_keep_the_length_of_a_chip(self):
        case = media.Case([], 1, sound=b'\1' + bytes(127))
        rows = run.fixture('bus', case, [(None, b'', b'')]).split('chip sound\n')[1]
        self.assertTrue(rows.startswith(f'00000 01{"00" * 31}\n00060 {"00" * 32}\nframes'))


class CoverageTest(unittest.TestCase):
    def test_the_frozen_width_case_is_a_320_pixel_board(self):
        catalog = (media.ROOT / 'src/catalog/sets.rs').read_text()
        width = lambda game: catalog.split(f'id: "{game}"')[1].split('width: ')[1][:3]
        self.assertEqual({width(game) for game in programs.WIDTHS}, {'304', '320'})
        self.assertEqual(width(programs.widths(programs.FROZEN_SEED).game), '320')

    def test_ten_seeds_reach_every_bios_position(self):
        chips = {programs.firmware(seed, small=True).bios_chip for seed in range(10)}
        self.assertEqual(len(chips), 10)


class BuildTest(unittest.TestCase):
    def test_only_the_firmware_pins_change_in_the_comparison_build(self):
        source = (media.ROOT / 'src/adapter.rs').read_text()
        changed = run.unpin(source, 1234)
        self.assertIn('size: 1234,', changed)
        self.assertIn('FIRMWARE_BLAKE3: &\'static [(&\'static str, [u8; 32])] = &[];', changed)
        head, tail = source.split('const FIRMWARE:')[0], source.split('const OPTIONS:')[1]
        self.assertTrue(changed.startswith(head) and changed.endswith(tail))

    def test_moved_pins_stop_the_build(self):
        with self.assertRaisesRegex(SystemExit, 'update unpin'):
            run.unpin('fn main() {}', 1)


class ArgumentTest(unittest.TestCase):
    def test_seed_ranges_exclude_their_end(self):
        self.assertEqual(list(run.arguments(['--seeds', '3-5', 'bus']).seeds), [3, 4])

    def test_an_empty_range_is_an_error_not_a_pass(self):
        with self.assertRaises(SystemExit):
            run.arguments(['--seeds', '5-5'])


if __name__ == '__main__':
    unittest.main()
