#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""gen_font_widths.py's space read off the lines, its count cutoff, and the table it writes."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_font_widths as gen

SCRIPT = Path(__file__).resolve().parent / "gen_font_widths.py"


class ObservedSpace(unittest.TestCase):
    def test_too_few_lines_give_no_space(self) -> None:
        self.assertIsNone(gen.observed_space({"space": {"250": gen.MIN_SPACES - 1}}))

    def test_the_step_most_lines_take(self) -> None:
        self.assertEqual(gen.observed_space({"space": {"250": 40, "310": 3, "420": 2}}), 250)

    def test_a_neighbour_nearly_as_common_is_averaged_in(self) -> None:
        # 250 x 40 and 251 x 36: 250.47 rounds to 250; 251 x 40 with 250 x 36 to 251.
        self.assertEqual(gen.observed_space({"space": {"250": 40, "251": 36}}), 250)
        self.assertEqual(gen.observed_space({"space": {"250": 36, "251": 40}}), 251)

    def test_justified_lines_do_not_widen_the_space(self) -> None:
        # PR #365 review: a document of justified paragraphs whose lines share
        # one stretch outnumbers its plain lines. Justification only widens a
        # space, so the narrowest well-supported step is the advance.
        self.assertEqual(gen.observed_space({"space": {"333": 60, "250": 45}}), 250)

    def test_a_stray_narrow_step_is_not_the_space(self) -> None:
        # A kerned or rounded step seen a few times does not replace the step
        # most lines take.
        self.assertEqual(gen.observed_space({"space": {"250": 60, "200": 4}}), 250)


class Table(unittest.TestCase):
    def run_gen(self, fonts: dict) -> str:
        with tempfile.TemporaryDirectory() as tmp:
            src, out = Path(tmp) / "in.json", Path(tmp) / "out.rs"
            src.write_text(json.dumps({"fonts": fonts}))
            subprocess.run([sys.executable, str(SCRIPT), str(src), str(out)], check=True, capture_output=True)
            return out.read_text()

    def test_a_character_set_once_is_left_out_and_twice_is_kept(self) -> None:
        # The docstring's cutoff matches MIN_COUNT (PR #365 review).
        self.assertEqual(gen.MIN_COUNT, 2)
        self.assertIn("fewer than twice", gen.__doc__)
        counts = {str(c): 200 for c in range(0x41, 0x41 + 10)}  # A..J, enough for MIN_FONT_CHARS
        counts.update({"38": 1, "64": 2})  # '&' once, '@' twice
        adv = {code: 600 for code in counts}
        adv.update({"38": 777, "64": 555})
        table = self.run_gen({"Probe-Regular": {"count": counts, "adv": adv, "space": {}}})
        self.assertIn("555", table, "a character set twice is kept")
        self.assertNotIn("777", table, "a character set once is left out")

if __name__ == "__main__":
    unittest.main()
