#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""Fail when skills/jubarte breaks its size, link, or naming budget.

Checks (stdlib only):
- skills/<name>/SKILL.md exists, is < 500 lines and <= 24576 bytes.
- Total bytes of files under skills/<name>/references/ <= 262144.
- Every relative Markdown link in SKILL.md and references/ stays inside
  the skill directory and points at an existing file; a #anchor must
  match a heading slug in the target file.
- The frontmatter ``name`` equals the skill directory name.

Usage: python3 scripts/check_skill_dir.py [skills/jubarte]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

MAX_SKL_LINES = 500
MAX_SKL_BYTES = 24576
MAX_REF_BYTES = 262144

# A link's destination, before an optional CommonMark title ("…", '…' or (…)):
# either <…>, which may hold spaces, or a bare run without them.
LINK_RE = re.compile(
    r"""\[[^\]]*\]\((?:<([^<>\n]*)>|([^)\s<][^)\s]*))(?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?\s*\)"""
)


def slugify(heading: str) -> str:
    slug = heading.strip().lower()
    slug = re.sub(r"[^a-z0-9 \-]", "", slug)
    return re.sub(r"\s+", "-", slug).strip("-")


def strip_heading_id(heading: str) -> str:
    """Drop a trailing ``{#id}`` and the blanks before it.

    The same cut as ``re.sub(r"\\s*\\{#.*\\}\\s*$", "", heading)``, made with
    string scans: that pattern is quadratic on a long run of blanks
    (SonarCloud python:S8786 on #327).
    """
    body = heading.rstrip()
    start = body.find("{#")
    if start < 0 or not body.endswith("}") or len(body) - 1 < start + 2:
        return heading
    return body[:start].rstrip()


def headings_of(path: Path) -> set[str]:
    slugs: set[str] = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r"#{1,6}\s+(.*)", line)
        if m:
            slugs.add(slugify(strip_heading_id(m.group(1))))
    return slugs


def frontmatter_name(skill_md: Path) -> str | None:
    text = skill_md.read_text(encoding="utf-8").splitlines()
    if not text or text[0].strip() != "---":
        return None
    for line in text[1:]:
        if line.strip() == "---":
            break
        m = re.match(r"name\s*:\s*(.+)", line)
        if m:
            return m.group(1).strip().strip("'\"")
    return None


def check(skill_dir: Path) -> list[str]:
    errors: list[str] = []
    skill_md = skill_dir / "SKILL.md"
    if not skill_md.is_file():
        return [f"missing {skill_md}"]
    raw = skill_md.read_bytes()
    lines = raw.decode("utf-8").splitlines()
    if len(lines) >= MAX_SKL_LINES:
        errors.append(f"SKILL.md has {len(lines)} lines (>= {MAX_SKL_LINES})")
    if len(raw) > MAX_SKL_BYTES:
        errors.append(f"SKILL.md is {len(raw)} bytes (> {MAX_SKL_BYTES})")

    refs = skill_dir / "references"
    total = 0
    if refs.is_dir():
        for p in sorted(refs.rglob("*")):
            if p.is_file():
                total += p.stat().st_size
    if total > MAX_REF_BYTES:
        errors.append(f"references/ totals {total} bytes (> {MAX_REF_BYTES})")

    name = frontmatter_name(skill_md)
    if name != skill_dir.name:
        errors.append(f"frontmatter name {name!r} != directory {skill_dir.name!r}")

    md_files = [skill_md] + (
        sorted(p for p in refs.rglob("*.md") if p.is_file())
        if refs.is_dir()
        else []
    )
    for md in md_files:
        for angled, bare in LINK_RE.findall(md.read_text(encoding="utf-8")):
            target = angled or bare
            if re.match(r"[a-zA-Z][a-zA-Z0-9+.-]*:", target):
                continue  # absolute URI scheme: not a skill file link
            if target.startswith("#"):
                if target[1:] and target[1:] not in headings_of(md):
                    errors.append(f"{md}: anchor {target} not found")
                continue
            file_part, _, anchor = target.partition("#")
            resolved = (md.parent / file_part).resolve() if file_part else md
            root = skill_dir.resolve()
            if resolved != root and root not in resolved.parents:
                errors.append(f"{md}: link {target} leaves {skill_dir}")
                continue
            if not resolved.is_file():
                errors.append(f"{md}: link {target} has no such file")
            elif anchor and anchor not in headings_of(resolved):
                errors.append(f"{md}: link {target} anchor not found")
    return errors


def main(argv: list[str]) -> int:
    skill_dir = Path(argv[1]) if len(argv) > 1 else Path("skills/jubarte")
    errors = check(skill_dir)
    for e in errors:
        print(f"check_skill_dir: {e}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
