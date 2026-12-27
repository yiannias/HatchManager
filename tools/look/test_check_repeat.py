import unittest

from check_repeat import parse_pattern, repeat_error


class RepeatCheckTests(unittest.TestCase):
    def test_square_tile_line_repeats(self):
        family = parse_pattern("*GOOD, test\n0,0,0,0,5\n")[0]
        drift, _ = repeat_error(family, 5, 5, 12)
        self.assertLessEqual(drift, 0.01)

    def test_wrong_line_spacing_does_not_repeat(self):
        family = parse_pattern("*BAD, test\n0,0,0,0,4\n")[0]
        drift, _ = repeat_error(family, 5, 5, 12)
        self.assertGreater(drift, 0.01)


if __name__ == "__main__":
    unittest.main()
