#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Check an extracted jubarte/ folder; optionally verify its source ZIP inventory."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path, PureWindowsPath
import re
import stat
import sys
import zipfile


@dataclass(frozen=True)
class Entry:
    name: str
    size: int
    kind: str = "file"
    content: bytes = b""


LIMITS = {"executable": 15_728_640, "SKILL.md bytes": 24_576, "references": 262_144, "notices": 131_072}
LAUNCHER = re.compile(
    r"(?i)(?<![\w-])(?:env|sh|bash|zsh|cmd|powershell|pwsh|uvx|npx|python(?:\d+(?:\.\d+)*)?|node|uv|pip\d*)(?:\.exe)?(?![\w.-])"
)


def check_commands(value: object) -> None:
    if isinstance(value, dict):
        for key, item in value.items():
            if key in {"command", "runtime", "runtimeHint"} and isinstance(item, str) and LAUNCHER.search(item):
                raise ValueError(f"forbidden launcher: {item}")
            check_commands(item)
    elif isinstance(value, list):
        for item in value:
            check_commands(item)


def check_entries(entries: list[Entry], variant: str = "slim") -> dict:
    """Pure validation, including original archive names before extraction loses them."""
    if variant not in {"slim", "full", "protocol"}:
        raise ValueError(f"unknown variant: {variant}")
    sizes = dict.fromkeys(LIMITS, 0)
    seen = set()
    spellings = {}
    kinds = {e.name.casefold(): e.kind for e in entries}
    files = 0
    lines = 0
    for entry in entries:
        name = entry.name
        if (
            not name
            or "\\" in name
            or PureWindowsPath(name).drive
            or any(p in {"", ".", ".."} for p in name.split("/"))
            or "\x00" in name
        ):
            raise ValueError(f"unsafe path: {name!r}")
        parts = name.split("/")
        for part in parts:
            if (
                ":" in part
                or part.endswith((" ", "."))
                or re.fullmatch(r"(?i)(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\..*)?", part)
            ):
                raise ValueError(f"unsafe Windows path: {name}")
        for i in range(1, len(parts) + 1):
            prefix = "/".join(parts[:i])
            folded = prefix.casefold()
            if folded in spellings and spellings[folded] != prefix:
                raise ValueError(f"duplicate name / directory alias: {name}")
            spellings[folded] = prefix
            if i < len(parts) and kinds.get(folded, "directory") != "directory":
                raise ValueError(f"parent file collision: {name}")
        key = name.casefold()
        if key in seen:
            raise ValueError(f"duplicate name: {name}")
        seen.add(key)
        if entry.kind not in {"file", "directory"}:
            raise ValueError(f"{entry.kind} refused: {name}")
        if entry.kind == "directory":
            continue
        if entry.size < 0:
            raise ValueError(f"negative size: {name}")
        files += 1
        if name.startswith("bin/"):
            component = "executable"
        elif name == "SKILL.md":
            component = "SKILL.md bytes"
            lines = len(entry.content.splitlines())
        elif name.startswith("references/"):
            component = "references"
        else:
            # Unknown files count against notices/manifests too: no unbudgeted bucket.
            component = "notices"
        sizes[component] += entry.size
        if name.lower().endswith(".json"):
            try:
                check_commands(json.loads(entry.content))
            except (UnicodeError, json.JSONDecodeError) as error:
                raise ValueError(f"invalid JSON manifest: {name}") from error
    total = sum(sizes.values())
    if variant != "full":
        if total >= 16_777_216:
            raise ValueError(f"protocol bytes: {total} >= 16777216")
        if files > 512:
            raise ValueError(f"protocol files: {files} > 512")
    if variant == "slim":
        if total > 16_146_432:
            raise ValueError(f"slim total: {total} > 16146432")
        if files > 128:
            raise ValueError(f"slim files: {files} > 128")
        for component, limit in LIMITS.items():
            if sizes[component] > limit:
                raise ValueError(f"{component}: {sizes[component]} > {limit}")
        if lines >= 500:
            raise ValueError(f"SKILL.md lines: {lines} >= 500")
    ceiling = {"slim": 16_146_432, "protocol": 16_777_215, "full": None}[variant]
    return {
        **sizes,
        "total": total,
        "files": files,
        "lines": lines,
        "headroom": None if ceiling is None else ceiling - total,
    }


def tree_entries(root: Path) -> list[Entry]:
    """Do not follow directory links or read special files."""
    if root.is_symlink() or not root.is_dir():
        raise ValueError("root must be a real directory, not a symlink")
    entries = []

    def visit(folder: Path) -> None:
        for path in sorted(folder.iterdir()):
            mode = path.lstat().st_mode
            name = path.relative_to(root).as_posix()
            if stat.S_ISLNK(mode):
                raise ValueError(f"symlink refused: {name}")
            if stat.S_ISDIR(mode):
                entries.append(Entry(name, 0, "directory"))
                visit(path)
            elif stat.S_ISREG(mode):
                content = path.read_bytes() if name == "SKILL.md" or name.lower().endswith(".json") else b""
                entries.append(Entry(name, path.stat().st_size, content=content))
            else:
                raise ValueError(f"special file refused: {name}")

    visit(root)
    return entries


def archive_entries(archive: zipfile.ZipFile) -> list[Entry]:
    entries = []
    for info in archive.infolist():
        # Require exactly one top-level skill folder, never normalize untrusted names.
        if not info.filename.startswith("jubarte/"):
            raise ValueError(f"archive path outside jubarte/: {info.filename}")
        name = info.filename[len("jubarte/") :]
        if info.is_dir():
            name = name[:-1]
            if not name:
                continue
        mode = info.external_attr >> 16
        kind = "directory" if info.is_dir() else "file"
        if stat.S_ISLNK(mode):
            kind = "symlink"
        elif stat.S_IFMT(mode) not in {0, stat.S_IFREG, stat.S_IFDIR}:
            kind = "special"
        # Sizes come from the central directory before any decompression.
        entries.append(Entry(name, info.file_size, kind))
    return entries


def check_tree(root: Path, variant: str = "slim", archive_path: Path | None = None) -> dict:
    entries = tree_entries(root)
    result = check_entries(entries, variant)
    required = {"SKILL.md", "LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md"}
    names = {e.name for e in entries if e.kind == "file"}
    if not required <= names or len(names & {"bin/jubarte", "bin/jubarte.exe"}) != 1:
        raise ValueError("missing required package files or ambiguous executable")
    if archive_path is not None:
        with zipfile.ZipFile(archive_path) as archive:
            inventory = archive_entries(archive)
            # Manifests are validated in the tree; avoid loading ZIP payloads here.
            check_entries(
                [Entry(e.name, e.size, e.kind, b"{}" if e.name.lower().endswith(".json") else b"") for e in inventory],
                variant,
            )
            if {(e.name, e.size) for e in inventory if e.kind == "file"} != {
                (e.name, e.size) for e in entries if e.kind == "file"
            }:
                raise ValueError("archive and extracted inventory differ")
            for entry in inventory:
                if entry.kind == "file" and archive.read("jubarte/" + entry.name) != (root / entry.name).read_bytes():
                    raise ValueError(f"archive and extracted bytes differ: {entry.name}")
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="extracted jubarte/ skill folder")
    parser.add_argument("--variant", choices=["slim", "full", "protocol"], default="slim")
    parser.add_argument("--archive", type=Path, help="also reject original ZIP duplicates and unsafe paths")
    args = parser.parse_args(argv)
    try:
        result = check_tree(args.directory, args.variant, args.archive)
    except (ValueError, OSError, zipfile.BadZipFile) as error:
        print(f"REFUSED: {error}", file=sys.stderr)
        return 1
    for name, size in result.items():
        limit = LIMITS.get(name)
        extra = f"; headroom {limit - size} bytes" if limit is not None and args.variant == "slim" else ""
        print(f"{name}: {size}{extra}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
