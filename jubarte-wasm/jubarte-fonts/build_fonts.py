#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
#
# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.69.1"]
# ///
"""Builds the npm font pack's font files from the pinned upstream sources.

The pack's `.ttf` files are a build output, not a source: they are not in
git, and `fonts.lock.json` says how to make them — which google/fonts
commit they come from, what every upstream file hashes to, and the exact
instancing of every face (the axes it is pinned to, the hinting it
drops, the timestamp it is stamped with). This script downloads the
upstream files into a cache, instances them, writes `fonts/`, and checks
every file it handled against the lock. A file that does not match is a
hard error that names it: the pack is only the fonts the lock names.

Run:

    uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py

    uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py --check

`--check` verifies the files that are present in `fonts/` and says
nothing about the ones that are not: a fresh checkout has none of them
yet, and that is not an error.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import quote

# The pack's own folder, and the repository's (the cache lives in the
# repository's scratch folder, which git ignores).
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

LOCK_NAME = "fonts.lock.json"
DEFAULT_CACHE = ROOT / ".scratch" / "font-cache"


class FontPackError(Exception):
    """Something the pack cannot ship: a file that is not the one the
    lock names, or a lock that does not say how to make one."""


def sha256_file(path: Path) -> str:
    """The SHA-256 of a file, read in chunks: a font is a few megabytes."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load_lock(path: Path) -> dict:
    """The lock: what the pack is made of."""
    try:
        lock = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise FontPackError(f"the lock {path} cannot be read: {error}") from error
    except ValueError as error:
        raise FontPackError(f"the lock {path} is not JSON: {error}") from error
    for key in ("upstream", "outputs", "recipe_defaults"):
        if key not in lock:
            raise FontPackError(f"the lock {path} has no `{key}`")
    return lock


def verify(name: str, path: Path, expected: str) -> None:
    """The file's SHA-256, against the one the lock names."""
    got = sha256_file(path)
    if got != expected:
        raise FontPackError(
            f"{name}: sha256 {got} does not match the lock's {expected}"
        )


def fetch(lock: dict, cache: Path, offline: bool = False) -> None:
    """The upstream files, in the cache: each one the file the lock pins.

    A file already in the cache is kept (the cache is the download's
    own record); a file that is missing is downloaded from the pinned
    URL. Either way the file is checked against the lock.
    """
    cache.mkdir(parents=True, exist_ok=True)
    for entry in lock["upstream"]:
        dest = cache / entry["path"]
        if not dest.exists():
            if offline:
                raise FontPackError(
                    f"{entry['path']}: not in the cache, and --offline was given"
                )
            # The URL is quoted: a variable font's name carries brackets
            # ("Roboto[wdth,wght].ttf"), which a URL must escape.
            url = quote(entry["url"], safe=":/")
            try:
                with urllib.request.urlopen(url, timeout=300) as response:
                    data = response.read()
            except (urllib.error.URLError, OSError) as error:
                raise FontPackError(f"{entry['path']}: the download failed: {error}") from error
            dest.parent.mkdir(parents=True, exist_ok=True)
            part = dest.parent / (dest.name + ".part")
            part.write_bytes(data)
            os.replace(part, dest)
        verify(entry["path"], dest, entry["sha256"])


def instance(entry: dict, source: Path, defaults: dict) -> bytes:
    """One output file, made the way the lock says.

    `copy` is the file as it is. `static` is the file with the hinting
    and the variable-font tables dropped. `instance` is the variable
    font pinned to the axes the lock names, with the same tables
    dropped.
    """
    recipe = entry["recipe"]
    kind = recipe["kind"]
    if kind == "copy":
        return source.read_bytes()

    # fontTools is imported here, not at the top: `--check` only reads
    # files, and needs no font library.
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer

    font = TTFont(source)
    if kind == "instance":
        options = defaults.get("instancer", {})
        font = instancer.instantiateVariableFont(
            font,
            recipe["axes"],
            inplace=options.get("inplace", False),
            updateFontNames=options.get("update_font_names", True),
            optimize=options.get("optimize", True),
        )
    elif kind != "static":
        raise FontPackError(f"{entry['file']}: the lock names no recipe kind `{kind}`")

    for table in defaults.get("drop_tables", []):
        if table in font:
            del font[table]

    # The head table's timestamp is pinned per output, so the bytes do
    # not depend on the day the pack was built. fontTools reads it from
    # SOURCE_DATE_EPOCH (the reproducible-builds convention).
    epoch = entry.get("source_date_epoch")
    if epoch is None:
        raise FontPackError(f"{entry['file']}: the lock pins no source_date_epoch")
    previous = os.environ.get("SOURCE_DATE_EPOCH")
    os.environ["SOURCE_DATE_EPOCH"] = str(epoch)
    try:
        part = ROOT / ".scratch" / "font-build" / (Path(entry["file"]).name + ".part")
        part.parent.mkdir(parents=True, exist_ok=True)
        font.save(part)
        return part.read_bytes()
    finally:
        if previous is None:
            os.environ.pop("SOURCE_DATE_EPOCH", None)
        else:
            os.environ["SOURCE_DATE_EPOCH"] = previous


def build(lock: dict, cache: Path, pack: Path) -> int:
    """The pack's files, made from the cached upstream files."""
    count = 0
    for entry in lock["outputs"]:
        source = cache / entry["from"]
        if not source.exists():
            raise FontPackError(
                f"{entry['file']}: its upstream file {entry['from']} is not in the cache"
            )
        data = instance(entry, source, lock["recipe_defaults"])
        dest = pack / entry["file"]
        dest.parent.mkdir(parents=True, exist_ok=True)
        part = dest.parent / (dest.name + ".part")
        part.write_bytes(data)
        verify(entry["file"], part, entry["sha256"])
        os.replace(part, dest)
        count += 1
    return count


def check(lock: dict, pack: Path) -> int:
    """The pack's files that are there, each one the file the lock names.

    A file that is not there is not an error: the fonts are a build
    output, and a checkout that has not built them yet is whole.
    """
    count = 0
    for entry in lock["outputs"]:
        path = pack / entry["file"]
        if not path.exists():
            continue
        verify(entry["file"], path, entry["sha256"])
        count += 1
    return count


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build the npm font pack's fonts from the pinned upstream sources."
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify the files of the pack that are present; build nothing",
    )
    parser.add_argument(
        "--pack",
        type=Path,
        default=HERE,
        help="the pack's folder (the one holding fonts/); the default is this script's",
    )
    parser.add_argument(
        "--cache",
        type=Path,
        default=DEFAULT_CACHE,
        help=f"where the upstream files are kept; the default is {DEFAULT_CACHE}",
    )
    parser.add_argument(
        "--lock",
        type=Path,
        default=HERE / LOCK_NAME,
        help=f"the lock; the default is {HERE / LOCK_NAME}",
    )
    parser.add_argument(
        "--offline",
        action="store_true",
        help="fail rather than download when the cache has no upstream file",
    )
    args = parser.parse_args(argv)

    try:
        lock = load_lock(args.lock)
        if args.check:
            count = check(lock, args.pack)
            print(f"build_fonts: {count} file(s) of {args.pack} match the lock")
            return 0
        fetch(lock, args.cache, offline=args.offline)
        count = build(lock, args.cache, args.pack)
        print(f"build_fonts: {count} file(s) written to {args.pack}")
        return 0
    except FontPackError as error:
        print(f"build_fonts: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
