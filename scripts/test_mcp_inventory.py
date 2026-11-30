# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""Repository integration guards for the MCP crate's release inventory."""

import re
import tomllib
import unittest
from pathlib import Path

import library_readmes

ROOT = Path(__file__).resolve().parent.parent


class McpInventory(unittest.TestCase):
    def test_readme_inventory_includes_every_library_crate(self):
        names = {tomllib.loads(p.read_text())["package"]["name"]
                 for p in (ROOT / "crates").glob("*/Cargo.toml")}
        self.assertEqual(set(library_readmes.CRATES), names)

    def test_each_crate_default_lint_covers_mcp(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        loop = re.search(r"for p in ([^;]+); do", workflow).group(1).split()
        self.assertIn("jubarte-mcp", loop)

    def test_rmcp_enables_only_used_features(self):
        sdk = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["dependencies"]["rmcp"]
        self.assertFalse(sdk["default-features"])
        self.assertEqual(set(sdk["features"]), {"server", "transport-io"})

    def test_mcp_readme_is_generated_and_checked(self):
        lib = library_readmes.crate_library("jubarte-mcp")
        self.assertIn(lib, library_readmes.LIBRARIES)
        text = library_readmes.render_crate(lib, library_readmes.version_from_cargo())
        self.assertEqual((ROOT / lib.out).read_text(), text)
        self.assertFalse(library_readmes.surface_gaps(lib, text))
        self.assertFalse(library_readmes.dead_links(text))
        self.assertFalse(library_readmes.doctest_gaps(lib))


if __name__ == "__main__":
    unittest.main()
