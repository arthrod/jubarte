#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""Which Markdown check_links reads, and that a dead link of ours fails."""

import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_links

VENDORED = "jubarte-mcp-ui/reader/vendor/premirror/README.md"


class Skips(unittest.TestCase):
    def test_vendored_upstream_readmes_are_not_ours_to_fix(self) -> None:
        # Its links point at upstream docs the vendored copy does not carry (#305).
        self.assertTrue(VENDORED.startswith(check_links.SKIP_PREFIXES))
        self.assertEqual(check_links.dead_links([VENDORED], set()), [])

    def test_a_dead_link_in_our_own_docs_still_fails(self) -> None:
        dead = check_links.dead_links(["README.md"], set())
        self.assertTrue(dead, "README.md links resolve against an empty file set")

    def test_this_repository_has_no_dead_links(self) -> None:
        run = subprocess.run([sys.executable, str(check_links.ROOT / "scripts" / "check_links.py")],
                             capture_output=True, text=True, check=False)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)


if __name__ == "__main__":
    unittest.main()
