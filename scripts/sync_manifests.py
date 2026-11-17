#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: AGPL-3.0-only
"""Write the root's shared tables literally into every workspace crate's manifest.

Usage: sync_manifests.py [--check] [--root DIR]

The root Cargo.toml is the one place to edit `[workspace.package]`,
`[workspace.dependencies]` and `[workspace.lints]`. This script copies them
into each member crate (the `members` globs, without the root itself):

  - the six package fields (version, edition, rust-version, authors,
    license, repository) as literal values;
  - every dependency whose name the root lists, in any dependency table
    (including `[target.'cfg(..)'.dependencies]`): the root's package,
    path (made relative to the crate), version, default-features and
    features, plus the crate's own `optional` and extra `features`;
  - `[lints.rust]` and `[lints.clippy]`, equal to the root's.

Nothing then inherits from the root, so a crate builds from a source
distribution that does not carry the root manifest (the Python sdist,
#2459). `--check` writes nothing and exits 1 naming each crate that is out
of step: CI and release.sh run it, and release.sh runs the sync after
bump-version.mjs moves the root version and the "=" pins.

A crate cannot override a root dependency's version, path, package or
default-features: the next sync puts the root's back. A feature the root
drops stays in crates that listed it, since a crate's own features are kept.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tomllib
from pathlib import Path

PACKAGE_FIELDS = ("version", "edition", "rust-version", "authors", "license", "repository")
MANAGED_DEP_KEYS = ("package", "path", "version", "default-features")
LINT_MARK = "# synced from the root [workspace.lints] by scripts/sync_manifests.py"
HEADER = re.compile(r"^\s*\[{1,2}([^\]]+)\]{1,2}")
DEP_TABLE = re.compile(r"(^|\.)(dev-|build-)?dependencies$")


def toml_value(v: object) -> str:
    """A TOML literal for the values Cargo manifests hold."""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        return "[" + ", ".join(toml_value(x) for x in v) + "]"
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {toml_value(x)}" for k, x in v.items()) + " }"
    raise TypeError(f"unsupported manifest value {v!r}")


def split_comment(line: str) -> tuple[str, str]:
    """The line without its trailing comment, and the comment (with its spacing)."""
    quote = None
    for i, c in enumerate(line):
        if quote:
            if c == "\\" and quote == '"':
                continue
            if c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == "#":
            j = i
            while j > 0 and line[j - 1] in " \t":
                j -= 1
            return line[:j], line[j:]
    return line, ""


class Root:
    def __init__(self, root: Path) -> None:
        self.dir = root
        data = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
        ws = data["workspace"]
        self.package = ws.get("package", {})
        self.deps = {k: ({"version": v} if isinstance(v, str) else dict(v)) for k, v in ws.get("dependencies", {}).items()}
        self.lints = ws.get("lints", {})
        self.members = [m for m in ws.get("members", []) if m != "."]
        self.exclude = set(ws.get("exclude", []))

    def crates(self) -> list[Path]:
        out: set[Path] = set()
        for pattern in self.members:
            for d in self.dir.glob(pattern):
                rel = d.relative_to(self.dir).as_posix()
                if rel not in self.exclude and (d / "Cargo.toml").is_file():
                    out.add(d / "Cargo.toml")
        return sorted(out)

    def dep_for(self, name: str, crate_dir: Path, local: dict) -> dict:
        spec = self.deps[name]
        out: dict = {}
        for key in MANAGED_DEP_KEYS:
            if key in spec:
                value = spec[key]
                if key == "path":
                    value = Path(os.path.relpath(self.dir / value, crate_dir)).as_posix()
                out[key] = value
        features = list(spec.get("features", []))
        features += [f for f in local.get("features", []) if f not in features]
        if features:
            out["features"] = features
        if "optional" in local:
            out["optional"] = local["optional"]
        for key, value in local.items():
            if key not in out and key not in {"workspace", "features", *MANAGED_DEP_KEYS}:
                out[key] = value
        return out

    def lint_block(self) -> list[str]:
        lines: list[str] = []
        for tool, table in self.lints.items():
            if lines:
                lines.append("")
            lines.append(f"[lints.{tool}] {LINT_MARK}")
            lines += [f"{k} = {toml_value(v)}" for k, v in table.items()]
        return lines


def synced_text(root: Root, manifest: Path) -> str:
    """The manifest as the sync writes it."""
    lines = manifest.read_text(encoding="utf-8").split("\n")
    out: list[str] = []
    section = ""
    lints_written = False
    skipping_lints = False
    for line in lines:
        m = HEADER.match(line)
        if m:
            section = m.group(1).strip()
            if section == "lints" or section.startswith("lints."):
                skipping_lints = True
                if not lints_written:
                    out += root.lint_block()
                    lints_written = True
                continue
            if skipping_lints and out and out[-1] != "":
                out.append("")
            skipping_lints = False
            out.append(line)
            continue
        if skipping_lints:
            continue
        body, comment = split_comment(line)
        if section == "package":
            key = body.split("=", 1)[0].strip().removesuffix(".workspace")
            if key in PACKAGE_FIELDS and "=" in body and key in root.package:
                out.append(f"{key} = {toml_value(root.package[key])}{comment}")
                continue
        elif DEP_TABLE.search(section) and "=" in body:
            name = body.split("=", 1)[0].strip()
            if name in root.deps:
                if body.rstrip().endswith("{") or body.count("{") != body.count("}"):
                    raise SystemExit(f"{manifest}: multi-line dependency {name} is not supported")
                local = tomllib.loads(f"x = {body.split('=', 1)[1]}")["x"]
                local = local if isinstance(local, dict) else {"version": local}
                spec = root.dep_for(name, manifest.parent, local)
                out.append(f"{name} = {toml_value(spec)}{comment}")
                continue
        out.append(line)
    return "\n".join(out)


def stale(repo: Path) -> list[Path]:
    root = Root(repo)
    return [m for m in root.crates() if synced_text(root, m) != m.read_text(encoding="utf-8")]


def sync(repo: Path) -> list[Path]:
    root = Root(repo)
    changed = []
    for m in root.crates():
        text = synced_text(root, m)
        tomllib.loads(text)
        if text != m.read_text(encoding="utf-8"):
            m.write_text(text, encoding="utf-8")
            changed.append(m)
    return changed


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--check", action="store_true", help="write nothing; exit 1 if a crate is out of step")
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    args = ap.parse_args(argv)
    if args.check:
        out = stale(args.root)
        for m in out:
            print(f"sync_manifests: {m.relative_to(args.root)} is out of step with the root Cargo.toml", file=sys.stderr)
        if out:
            print("sync_manifests: run python3 scripts/sync_manifests.py and commit the result", file=sys.stderr)
        return 1 if out else 0
    for m in sync(args.root):
        print(f"sync_manifests: wrote {m.relative_to(args.root)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
