#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""Sync the canonical skill into the published MCP crate; --check never writes."""

import argparse
import shutil
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "skills/jubarte"
DESTINATION = ROOT / "crates/jubarte-mcp/skill/jubarte"


def snapshot(directory: Path, *, require_manifest: bool = True) -> dict[str, bytes]:
    result = {}
    for path in sorted(directory.rglob("*")):
        if path.is_symlink():
            raise ValueError(f"skill symlink is forbidden: {path}")
        if path.is_dir():
            continue
        name = path.relative_to(directory).as_posix()
        if not re.fullmatch(r"[A-Za-z0-9/._-]+", name):
            raise ValueError(f"skill URI needs escaping: {name}")
        if path.suffix != ".md" or not path.is_file():
            raise ValueError(f"skill must contain only Markdown files: {path}")
        content = path.read_bytes()
        content.decode("utf-8")
        result[name] = content
    if require_manifest and "SKILL.md" not in result:
        raise ValueError(f"skill is missing SKILL.md: {directory}")
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    source = snapshot(SOURCE)
    if "SKILL.md" not in source:
        raise ValueError("canonical skill is missing SKILL.md")
    if args.check:
        copy = snapshot(DESTINATION)
    else:
        # The copy is generated output: drop it, stray files included (a
        # Finder .DS_Store, a non-Markdown file, a link), and write every
        # source file again. Only --check reports an unexpected file (#327).
        if DESTINATION.is_symlink() or DESTINATION.is_file():
            DESTINATION.unlink()
        elif DESTINATION.exists():
            shutil.rmtree(DESTINATION)
        copy = {}
    changed = [name for name in sorted(source.keys() | copy.keys())
               if source.get(name) != copy.get(name)]
    if args.check:
        for name in changed:
            print(f"skill copy differs: {name}")
        if not changed:
            print(f"skill copy is byte-identical ({len(source)} files)")
        return int(bool(changed))
    for name in changed:
        target = DESTINATION / name
        if name in source:
            # A folder the canonical skill turned into a file goes first.
            if target.is_dir() and not target.is_symlink():
                shutil.rmtree(target)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(source[name])
        else:
            # Gone already when its folder became a file above.
            if target.is_file() or target.is_symlink():
                target.unlink()
    # Folders the canonical skill no longer has, deepest first.
    for folder in sorted((p for p in DESTINATION.rglob("*") if p.is_dir() and not p.is_symlink()),
                         key=lambda p: len(p.parts), reverse=True):
        if not any(folder.iterdir()):
            folder.rmdir()
    print(f"synced {len(source)} skill files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
