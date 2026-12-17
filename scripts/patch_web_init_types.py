#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""Declare the font pack's init options in a web build's typings.

build-npm.sh wraps the web builds' default export (wasm-bindgen's init) so
it loads the font pack, and that init takes two options of its own:
`fontPack` (the manifest's URL, or `false` to load none) and
`fontPackTimeout` (ms). wasm-bindgen's declaration knows neither, so a
TypeScript caller of the documented `init({ fontPack: false })` got a
compile error (review of #441). This rewrites the declaration's object
form to name them.

Run: python3 scripts/patch_web_init_types.py npm/web/jubarte_wasm.d.ts
"""

from __future__ import annotations

import sys
from pathlib import Path

BUILT = "{ module_or_path: InitInput | Promise<InitInput> }"
PATCHED = (
    "{ module_or_path?: InitInput | Promise<InitInput>; fontPack?: string | URL | false; fontPackTimeout?: number }"
)


def patch(text: str) -> str:
    """The declaration with the init's object form naming the options."""
    lines = text.splitlines(keepends=True)
    for index, line in enumerate(lines):
        if not line.startswith("export default function __wbg_init"):
            continue
        if PATCHED in line:
            return text
        if BUILT not in line:
            raise SystemExit(f"patch_web_init_types: the init's declaration is not one it knows: {line.strip()}")
        lines[index] = line.replace(BUILT, PATCHED, 1)
        return "".join(lines)
    raise SystemExit("patch_web_init_types: no default init declaration to patch")


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__.strip().splitlines()[-1], file=sys.stderr)
        return 2
    path = Path(argv[1])
    path.write_text(patch(path.read_text(encoding="utf-8")), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
