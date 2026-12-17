#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""gen_font_widths.py ADVANCES.json OUT.rs: the advance table from collect_font_advances.py's output.

One Rust module holding, per family and style, the characters the corpus sets in it and each one's advance in
thousandths of an em, as Word's own PDFs give it. The output is checked in
(`crates/jubarte-render/src/convert/font_widths.rs`): regenerate it when the collector's input changes, and say
in the commit what changed.

A family whose open twin shares its advances is left out (Arial, Times New Roman, Courier New, Calibri's four
styles). So are characters from U+2500 up and any character a font sets fewer than twice. The space is
the one character taken from what the lines step by where the export declares no width for it (Cambria's
subsets on macOS): the collector reports those steps as observed. The script says how many families and
entries it wrote, and which spaces it read off the lines.

The table carries `#[rustfmt::skip]`: the formatter would spread each family over one line per field and
every advance over its own line (887 lines become 6,510), and a generated file must come out of the generator
exactly as it is checked in.

    python3 scripts/gen_font_widths.py word_advances.json crates/jubarte-render/src/convert/font_widths.rs
"""

import json
import sys
from pathlib import Path

MIN_COUNT = 2
MIN_FONT_CHARS = 150
MIN_SPACES = 20  # observed spaces before one a font does not declare is written
LAST_CODEPOINT = 0x2500  # Latin, Greek, Cyrillic, Hebrew, Arabic, the punctuation and the symbols before box drawing
# The families whose open twin shares every advance: Liberation for Arial, Times New Roman and Courier New,
# Carlito for Calibri's four styles (Calibri Light is a family of its own in a document).
TWIN_NAMES = frozenset({"arialmt", "arial-boldmt", "arial-italicmt", "arial-bolditalicmt", "carlito", "calibri",
                        "calibri-bold", "calibri-italic", "calibri-bolditalic"})
TWIN_PREFIXES = ("timesnewroman", "couriernew")
STYLES = [  # PDF base-name suffix -> (style word added to the family, bold, italic)
    ("-bolditalic", ("", True, True)), ("-boldital", ("", True, True)), ("-boldoblique", ("", True, True)),
    ("-boldmt", ("", True, False)), ("-bold", ("", True, False)), ("boldmt", ("", True, False)),
    ("-italicmt", ("", False, True)), ("-italic", ("", False, True)), ("-oblique", ("", False, True)),
    ("-semilight", (" semilight", False, False)), ("-semibold", (" semibold", False, False)), ("-semilightitalic", (" semilight", False, True)),
    ("-semibolditalic", (" semibold", False, True)), ("-lightitalic", (" light", False, True)), ("-light", (" light", False, False)),
    ("-black", (" black", False, False)), ("-demi", (" demi", False, False)), ("-demibold", (" demibold", False, False)),
    ("-lightitalic", (" light", False, True)),
    ("-regular", ("", False, False)), ("-roman", ("", False, False)), ("-psmt", ("", False, False)), ("-mt", ("", False, False)),
]


def split_name(name: str) -> tuple[str, str, bool, bool]:
    low = name.lower()
    for suffix, (word, bold, italic) in STYLES:
        if low.endswith(suffix):
            return name[: -len(suffix)], word, bold, italic
    return name, "", False, False


def squash(s: str) -> str:
    return "".join(ch for ch in s.lower() if ch not in " -")


def observed_space(rec: dict) -> int | None:
    """The space's advance where the export declares none: the narrowest step that at least half as many
    lines take as the commonest (justification only widens a space, and a document of justified lines that
    share one stretch can outnumber its plain ones), averaged with the value next to it where that carries
    nearly as many lines."""
    seen = {int(v): n for v, n in (rec.get("space") or {}).items()}
    total = sum(seen.values())
    if total < MIN_SPACES:
        return None
    peak = max(seen.values())
    best = min(v for v in seen if seen[v] >= 0.5 * peak)
    near = [v for v in seen if abs(v - best) == 1 and seen[v] >= 0.75 * seen[best]]
    return round(sum(v * seen[v] for v in [best, *near]) / sum(seen[v] for v in [best, *near]))


def main() -> None:
    data = json.loads(Path(sys.argv[1]).read_text())
    families: dict[tuple[str, str, bool, bool], dict[int, int]] = {}
    order: list[tuple[str, str, bool, bool]] = []
    for name, rec in data["fonts"].items():
        total = sum(rec["count"].values())
        if total < MIN_FONT_CHARS or name.lower() in TWIN_NAMES or name.lower().startswith(TWIN_PREFIXES):
            continue
        base, word, bold, italic = split_name(name)
        key = (base, word, bold, italic)
        widths = families.setdefault(key, {})
        if key not in order:
            order.append(key)
        for code, count in rec["count"].items():
            code = int(code)
            if count < MIN_COUNT or code >= LAST_CODEPOINT or code < 32 or code == 127:
                continue
            adv = rec["adv"].get(str(code))
            if adv is not None:
                widths.setdefault(code, adv)
        if "32" not in rec["adv"] and (space := observed_space(rec)) is not None:
            widths.setdefault(32, space)
            print(f"   {name}: the space is not declared; its lines step {space}")
    order.sort(key=lambda k: (squash(k[0] + k[1]), k[2], k[3]))
    out = [
        "// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC",
        "//",
        "// SPDX-License-Identifier: Apache-2.0",
        "",
        "//! The advance of each character Word sets in a family whose program the package has not",
        "//! got, in thousandths of an em. Generated by `scripts/gen_font_widths.py` from the Word PDFs",
        "//! of the corpus (`scripts/collect_font_advances.py`): do not edit. A family whose open twin",
        "//! shares its advances (Arial, Times New Roman, Courier New, Calibri) is not here.",
        "",
        "/// One character's advance in thousandths of an em: its code point, and the advance.",
        "pub(super) type Advance = (u16, u16);",
        "/// One family's table: the family as a document names it, lower case, without spaces or",
        "/// hyphens, with a style word such as `light` or `semibold` where Word has one; bold; italic;",
        "/// its characters' advances by code point.",
        "pub(super) type Family = (&'static str, bool, bool, &'static [Advance]);",
        "",
        "#[rustfmt::skip]",
        "pub(super) static ADVANCES: &[Family] = &[",
    ]
    entries = 0
    for base, word, bold, italic in order:
        widths = sorted(families[(base, word, bold, italic)].items())
        if not widths:
            continue
        entries += len(widths)
        shown = squash(base + word)
        rows = []
        line = "        "
        for code, adv in widths:
            piece = f"({code},{adv}),"
            if len(line) + len(piece) > 98:
                rows.append(line)
                line = "        "
            line += piece
        if line.strip():
            rows.append(line)
        out.append(f'    ("{shown}", {"true" if bold else "false"}, {"true" if italic else "false"}, &[')
        out.extend(rows)
        out.append("    ]),")
    out.append("];")
    Path(sys.argv[2]).write_text("\n".join(out) + "\n")
    print(f"{sys.argv[2]}: {len(order)} families and styles, {entries} entries, {Path(sys.argv[2]).stat().st_size / 1024:.1f} KB of source")
    for base, word, bold, italic in order:
        n = len(families[(base, word, bold, italic)])
        if n:
            print(f"   {squash(base + word):28} {'b' if bold else '-'}{'i' if italic else '-'} {n:4d} entries")


if __name__ == "__main__":
    main()
