#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""scripts/patch_web_init_types.py declares the font pack's init options."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import patch_web_init_types

# The declaration wasm-bindgen 0.2.130 writes for a web build's init.
BUILT = """export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
"""


class PatchWebInitTypes(unittest.TestCase):
    def test_the_init_declares_the_font_pack_options(self) -> None:
        patched = patch_web_init_types.patch(BUILT)
        line = next(line for line in patched.splitlines() if line.startswith("export default function"))
        self.assertIn("fontPack?: string | URL | false", line)
        self.assertIn("fontPackTimeout?: number", line)
        # `init({ fontPack: false })` alone is the documented opt-out.
        self.assertIn("module_or_path?: InitInput | Promise<InitInput>", line)
        # The direct forms stay.
        self.assertTrue(line.endswith("| InitInput | Promise<InitInput>): Promise<InitOutput>;"), line)

    def test_patching_twice_changes_nothing_more(self) -> None:
        once = patch_web_init_types.patch(BUILT)
        self.assertEqual(patch_web_init_types.patch(once), once)

    def test_a_declaration_it_does_not_know_is_refused(self) -> None:
        with self.assertRaises(SystemExit):
            patch_web_init_types.patch("export function initSync(): void;\n")


if __name__ == "__main__":
    unittest.main()
