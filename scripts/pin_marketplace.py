#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Pin the source plugin marketplace to a published release (#312).

`.claude-plugin/marketplace.json` is what `/plugin install NAME --marketplace
jandira-tech/jubarte` reads, and Claude Code refuses an archive whose digest
does not match. After a release, scripts/release.sh downloads the release's
`marketplace.json` and `SHA256SUMS.txt` and runs this script: the marketplace
must be listed in the sums, be the version's template, and name each archive
with the digest the sums give it. Only then is the source file written.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

from gen_market_manifests import MARKETPLACE, ROOT, ZERO, check_marketplace, encode


def sums(text: str) -> dict[str, str]:
    table = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        digest, _, name = line.partition(" ")
        name = name.strip().lstrip("*")
        if len(digest) != 64 or not name or name in table:
            raise ValueError(f"SHA256SUMS.txt: malformed or repeated line: {line!r}")
        table[name] = digest.lower()
    return table


def pin(release: Path, version: str, root: Path = ROOT) -> bool:
    """Write the source marketplace from `release`; True when it changed."""
    body = (release / "marketplace.json").read_bytes()
    table = sums((release / "SHA256SUMS.txt").read_text(encoding="utf-8"))
    if table.get("marketplace.json") != hashlib.sha256(body).hexdigest():
        raise ValueError("marketplace.json is not the one SHA256SUMS.txt lists")
    data = json.loads(body)
    if data.get("metadata", {}).get("version") != version:
        raise ValueError(f"marketplace.json is not version {version}")
    check_marketplace(data)
    for plugin in data["plugins"]:
        if not isinstance(plugin["source"], dict):
            continue  # the repository itself ("./"): no archive to pin
        digest = plugin["source"]["sha256"]
        archive = plugin["source"]["url"].rsplit("/", 1)[1]
        if digest == ZERO:
            raise ValueError(f"{plugin['name']}: digest still a placeholder")
        if table.get(archive) != digest:
            raise ValueError(f"{plugin['name']}: digest differs from SHA256SUMS.txt for {archive}")
    pinned = encode(data)
    target = root / MARKETPLACE
    if target.is_file() and target.read_bytes() == pinned:
        return False
    target.parent.mkdir(parents=True, exist_ok=True)
    partial = target.with_name(target.name + ".partial")
    partial.write_bytes(pinned)
    partial.replace(target)
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("release", type=Path, help="folder holding the release's marketplace.json and SHA256SUMS.txt")
    parser.add_argument("--version", required=True)
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args(argv)
    try:
        changed = pin(args.release, args.version, args.root)
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"pin_marketplace: {error}", file=sys.stderr)
        return 1
    print(f"{MARKETPLACE} {'pinned to' if changed else 'already pinned to'} v{args.version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
