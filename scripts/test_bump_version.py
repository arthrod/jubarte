#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""README pins rewritten by scripts/bump-version.mjs.

Each case runs a copy of the script against a throwaway Cargo.toml and
README.md, so the checkout is never touched.
"""

from __future__ import annotations

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUMP = HERE / "bump-version.mjs"

CARGO = '[package]\nname = "jubarte-redlines"\nversion = "0.10.1"\n'
SKILL_COPIES = ("skills/jubarte", "crates/jubarte-mcp/skill/jubarte")
SKILL = '---\nname: jubarte\nmetadata:\n  author: jandira-tech\n  version: "0.10.1"\n---\n\nbody\n'


def write_skills(root: Path) -> None:
    """The two SKILL.md copies bump-version.mjs rewrites (#302)."""
    for directory in SKILL_COPIES:
        (root / directory).mkdir(parents=True)
        (root / directory / "SKILL.md").write_text(SKILL)


@unittest.skipUnless(shutil.which("bun"), "bun is not installed")
class ReadmePins(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="bump_version_"))
        (self.tmp / "scripts").mkdir()
        shutil.copy(BUMP, self.tmp / "scripts" / "bump-version.mjs")
        (self.tmp / "Cargo.toml").write_text(CARGO)
        write_skills(self.tmp)

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def bump(self, readme: str, version: str) -> str:
        (self.tmp / "README.md").write_text(readme)
        r = subprocess.run(
            ["bun", str(self.tmp / "scripts" / "bump-version.mjs"), version],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        return (self.tmp / "README.md").read_text()

    def test_library_pin_follows_a_minor_bump(self) -> None:
        # The README kept `version = "0.9"` through 0.10.0 and 0.10.1.
        out = self.bump(
            'jubarte-redlines = { version = "0.9", default-features = false }\n',
            "0.11.0",
        )
        self.assertIn('jubarte-redlines = { version = "0.11", default-features = false }', out)

    def test_library_pin_is_left_alone_by_a_patch_bump(self) -> None:
        pin = 'jubarte-redlines = { version = "0.10", default-features = false }\n'
        self.assertEqual(self.bump(pin, "0.10.2"), pin)

    def test_both_skill_copies_carry_the_new_version(self) -> None:
        self.bump("no pins\n", "0.10.2")
        for directory in SKILL_COPIES:
            text = (self.tmp / directory / "SKILL.md").read_text()
            self.assertIn('  version: "0.10.2"', text, directory)
            self.assertTrue(text.endswith("body\n"), directory)

    def test_a_malformed_skill_copy_writes_nothing(self) -> None:
        # Review of #291 (CodeAnt): every rewrite is computed before the first
        # write, so a retry still finds the old version everywhere.
        (self.tmp / SKILL_COPIES[1] / "SKILL.md").write_text("no frontmatter\n")
        (self.tmp / "README.md").write_text("no pins\n")
        r = subprocess.run(
            ["bun", str(self.tmp / "scripts" / "bump-version.mjs"), "0.10.2"],
            capture_output=True, text=True, timeout=60,
        )
        self.assertNotEqual(r.returncode, 0)
        self.assertEqual((self.tmp / "Cargo.toml").read_text(), CARGO)
        self.assertEqual((self.tmp / SKILL_COPIES[0] / "SKILL.md").read_text(), SKILL)

    def test_socket_badge_follows_the_bump(self) -> None:
        out = self.bump(
            "https://badge.socket.dev/cargo/package/jubarte-redlines/0.10.1\n", "0.10.2"
        )
        self.assertIn("jubarte-redlines/0.10.2", out)


@unittest.skipUnless(shutil.which("bun"), "bun is not installed")
class GeminiManifest(unittest.TestCase):
    """gemini-extension.json carries the release version (Gemini CLI reads it)."""

    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="bump_version_"))
        (self.tmp / "scripts").mkdir()
        shutil.copy(BUMP, self.tmp / "scripts" / "bump-version.mjs")
        (self.tmp / "Cargo.toml").write_text(CARGO)
        write_skills(self.tmp)

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_bump(self, version: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["bun", str(self.tmp / "scripts" / "bump-version.mjs"), version],
            capture_output=True, text=True, timeout=60,
        )

    def test_manifest_version_follows_the_bump(self) -> None:
        manifest = self.tmp / "gemini-extension.json"
        manifest.write_text(
            '{\n  "name": "jubarte-redlines",\n  "version": "0.10.1",\n'
            '  "mcpServers": {"jubarte": {"command": "uvx", "args": ["--from", "x"]}}\n}\n'
        )
        r = self.run_bump("0.11.0")
        self.assertEqual(r.returncode, 0, r.stderr)
        text = manifest.read_text()
        self.assertIn('"version": "0.11.0"', text)
        self.assertIn('"name": "jubarte-redlines"', text)
        self.assertTrue(text.endswith("}\n"))

    def test_a_missing_manifest_is_tolerated(self) -> None:
        r = self.run_bump("0.10.2")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse((self.tmp / "gemini-extension.json").exists())


if __name__ == "__main__":
    unittest.main()
