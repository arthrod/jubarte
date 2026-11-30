#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""Failing-case fixtures for check_skill_dir, each built in a temp dir."""

from __future__ import annotations

import tempfile
import time
import unittest
from pathlib import Path

import check_skill_dir


def make_skill(base: Path, name: str = "jubarte", body: str = "hello\n") -> Path:
    d = base / name
    (d / "references").mkdir(parents=True)
    (d / "SKILL.md").write_text(
        f"---\nname: {name}\ndescription: d\nlicense: Apache-2.0\n---\n\n{body}",
        encoding="utf-8",
    )
    return d


class CheckSkillDir(unittest.TestCase):
    def test_ok(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t))
            (d / "references" / "a.md").write_text("# A\n\nSee [x](a.md).\n")
            self.assertEqual(check_skill_dir.check(d), [])

    def test_too_many_lines(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t), body="x\n" * 600)
            self.assertTrue(any("lines" in e for e in check_skill_dir.check(d)))

    def test_too_many_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t), body="x" * 25000 + "\n")
            self.assertTrue(any("bytes" in e for e in check_skill_dir.check(d)))

    def test_references_too_big(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t))
            (d / "references" / "big.md").write_bytes(b"x" * (262144 + 1))
            self.assertTrue(any("references" in e for e in check_skill_dir.check(d)))

    def test_outside_link(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t), body="See [x](../../docs/MARKDOWN.md).\n")
            self.assertTrue(any("leaves" in e for e in check_skill_dir.check(d)))

    def test_links_with_titles_are_checked(self) -> None:
        # Review of #291 (CodeRabbit): a title must not hide the target.
        for link, error in [('references/nope.md "Guide"', "no such file"),
                            ("../../docs/MARKDOWN.md 'Guide'", "leaves"),
                            ("references/a.md (Guide)", None)]:
            with self.subTest(link=link), tempfile.TemporaryDirectory() as t:
                d = make_skill(Path(t), body=f"See [x]({link}).\n")
                (d / "references" / "a.md").write_text("# A\n")
                errors = check_skill_dir.check(d)
                if error is None:
                    self.assertEqual(errors, [])
                else:
                    self.assertTrue(any(error in e for e in errors), errors)

    def test_angle_bracket_destinations_are_checked(self) -> None:
        # Review of #327 (CodeRabbit): CommonMark's <...> destination, which
        # may hold spaces, is a link like any other.
        for link, error in [("<references/a.md>", None),
                            ("<references/a b.md>", None),
                            ("<references/a.md> \"Guide\"", None),
                            ("<references/missing file.md>", "no such file"),
                            ("<../../docs/MARKDOWN.md>", "leaves"),
                            ("<references/a.md#nope>", "anchor not found")]:
            with self.subTest(link=link), tempfile.TemporaryDirectory() as t:
                d = make_skill(Path(t), body=f"See [x]({link}).\n")
                (d / "references" / "a.md").write_text("# A\n")
                (d / "references" / "a b.md").write_text("# B\n")
                errors = check_skill_dir.check(d)
                if error is None:
                    self.assertEqual(errors, [])
                else:
                    self.assertTrue(any(error in e for e in errors), errors)

    def test_missing_file_link(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t), body="See [x](references/nope.md).\n")
            self.assertTrue(any("no such file" in e for e in check_skill_dir.check(d)))

    def test_bad_anchor(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t), body="See [x](#no-such-section).\n")
            self.assertTrue(any("anchor" in e for e in check_skill_dir.check(d)))

    def test_name_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            d = make_skill(Path(t))
            (d / "SKILL.md").write_text(
                "---\nname: other\ndescription: d\nlicense: Apache-2.0\n---\n\nx\n"
            )
            self.assertTrue(any("name" in e for e in check_skill_dir.check(d)))

    def test_heading_ids_are_dropped_from_slugs(self) -> None:
        with tempfile.TemporaryDirectory() as t:
            md = Path(t) / "a.md"
            md.write_text(
                "# Tools {#tools}\n## Two {#a} words {#b}  \n### Plain {not an id}\n#### Empty {#}\n",
                encoding="utf-8",
            )
            self.assertEqual(
                check_skill_dir.headings_of(md),
                {"tools", "two", "plain-not-an-id", "empty"},
            )

    def test_long_blank_heading_is_read_in_linear_time(self) -> None:
        # SonarCloud python:S8786 on #327: `\s*\{#.*\}\s*$` retried its
        # leading `\s*` from every blank of a long run, quadratic in its length.
        with tempfile.TemporaryDirectory() as t:
            md = Path(t) / "a.md"
            md.write_text("# a" + " " * 50_000 + "b\n# x" + "{#" * 20_000 + "\n", encoding="utf-8")
            start = time.perf_counter()
            check_skill_dir.headings_of(md)
            self.assertLess(time.perf_counter() - start, 0.25)


if __name__ == "__main__":
    unittest.main()
