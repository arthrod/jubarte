#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""collect_font_advances.py's reading of a space's advance off a line, and of a ToUnicode map."""

import sys
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
# The collector opens Word's PDFs with PyMuPDF; these tests feed it spans and
# streams directly, so a stand-in module is enough where PyMuPDF is absent.
sys.modules.setdefault("fitz", types.SimpleNamespace(Document=object, open=None))
import collect_font_advances as collect


def span(size: float, chars: list[tuple[str, float]]) -> dict:
    return {"size": size, "chars": [{"c": c, "origin": (x, 0.0)} for c, x in chars]}


class ObservedSpaces(unittest.TestCase):
    DECLARED = {"a": 500, "b": 500}

    def test_an_unstretched_space_reports_its_own_step(self) -> None:
        # 10 pt: "a" moves 5 pt to the space, the space 2.5 pt to "b": 250.
        line = span(10.0, [("a", 0.0), (" ", 5.0), ("b", 7.5)])
        self.assertEqual(collect.observed_spaces(line, self.DECLARED), [250])

    def test_a_kerned_or_stretched_character_before_the_space_is_skipped(self) -> None:
        line = span(10.0, [("a", 0.0), (" ", 5.4), ("b", 7.9)])
        self.assertEqual(collect.observed_spaces(line, self.DECLARED), [])

    def test_a_character_of_unknown_width_before_the_space_is_skipped(self) -> None:
        line = span(10.0, [("z", 0.0), (" ", 5.0), ("b", 7.5)])
        self.assertEqual(collect.observed_spaces(line, self.DECLARED), [])

    def test_a_space_at_either_end_of_the_span_is_skipped(self) -> None:
        line = span(10.0, [(" ", 0.0), ("a", 2.5), (" ", 7.5)])
        self.assertEqual(collect.observed_spaces(line, self.DECLARED), [])

    def test_a_span_without_size_reports_nothing(self) -> None:
        line = span(0.0, [("a", 0.0), (" ", 5.0), ("b", 7.5)])
        self.assertEqual(collect.observed_spaces(line, self.DECLARED), [])


class ToUnicode(unittest.TestCase):
    def test_bfchar_and_bfrange_entries(self) -> None:
        stream = (
            b"2 beginbfchar\n<0003> <0020>\n<0024> <0041>\nendbfchar\n"
            b"1 beginbfrange\n<0044> <0046> <0061>\nendbfrange\n"
        )
        got = collect.to_unicode(stream)
        self.assertEqual(got.get(0x03), " ")
        self.assertEqual(got.get(0x24), "A")
        self.assertEqual([got.get(c) for c in (0x44, 0x45, 0x46)], ["a", "b", "c"])


class CidWidths(unittest.TestCase):
    """A Type0 font's /W array, read token by token: integers and decimals, signed or not, a range
    form (`first last width`) and a list form (`first [w w ...]`)."""

    class Doc:
        def __init__(self, w: str) -> None:
            self.keys = {
                (1, "DescendantFonts"): ("array", "[2 0 R]"),
                (2, "DW"): ("int", "1000"),
                (2, "W"): ("array", w),
                (1, "ToUnicode"): ("xref", "3 0 R"),
            }

        def xref_get_key(self, xref: int, key: str) -> tuple[str, str]:
            return self.keys[(xref, key)]

        def xref_stream(self, _xref: int) -> bytes:
            return b"1 beginbfrange\n<0003> <0006> <0061>\nendbfrange\n"

    def test_the_descendant_is_the_first_indirect_reference(self) -> None:
        doc = self.Doc("[3 [500]]")
        doc.keys[(1, "DescendantFonts")] = ("array", "[ 2 0 R ]")
        self.assertEqual(collect.cid_widths(doc, 1), {"a": 500, "b": 1000, "c": 1000, "d": 1000})

    def test_list_and_range_forms_with_decimals(self) -> None:
        got = collect.cid_widths(self.Doc("[3 [500 612.5] 5 6 -250.]"), 1)
        self.assertEqual(got, {"a": 500, "b": 612, "c": -250, "d": -250})


if __name__ == "__main__":
    unittest.main()
