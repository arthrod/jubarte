#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
#
# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.69.1"]
# ///
"""Cuts the renderer's font fixtures out of the npm font pack.

Two of the renderer's tests need a Japanese font program to stand in for a
Word family: the renderer measures it, embeds it in a PDF and shapes a line
with it. The npm font pack carries the programs it uses (Noto Sans JP and
Noto Serif JP), but that pack is a build output — a fresh checkout and CI
do not have it, and a test that reads it is not hermetic.

This script cuts the two faces down to what those tests draw (printable
ASCII) and writes them beside this file. The cut keeps every table that
decides a metric whole: head (its unitsPerEm, its box and its timestamp),
hhea's line, OS/2 (its typographic and Windows metrics, its average
character width and its code page ranges), post, and vhea/vmtx. The script
proves it: it compares the source and the cut face field by field, and
refuses to write a face whose metrics differ.

Two things the cut cannot keep, and does not:

- hhea's four whole-face extrema (the widest advance, the side bearings,
  the extent), which fontTools recomputes from the glyphs that are left.
  The renderer reads the line metrics, not the extrema.
- the number of glyphs, and the shape of hmtx and vmtx, which follow the
  cut. Every advance that is left is the source's.

Run:

    uv run --script crates/jubarte-render/src/convert/tests/fixtures/make_fixtures.py

The pack's font programs must be built first; the script says so when they
are not:

    uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
# crates/jubarte-render/src/convert/tests/fixtures -> the repository root.
ROOT = HERE.parents[5]
PACK = ROOT / "jubarte-wasm" / "jubarte-fonts"

# The faces the tests use, the file each becomes, and the licence that
# travels with it.
FACES = (
    ("NotoSansJP-Regular.ttf", "NotoSansJP-Regular-subset.ttf", "OFL-notosansjp.txt"),
    ("NotoSerifJP-Regular.ttf", "NotoSerifJP-Regular-subset.ttf", "OFL-notoserifjp.txt"),
)

# The text the tests' documents hold, and the printable ASCII range they
# live in: the cut keeps these and nothing else.
TEST_TEXT = ("HELLO", "AAAA", "BBBB", "WORD")
ASCII = (0x20, 0x7E)

# hhea's whole-face extrema: the cut recomputes them from the glyphs it
# keeps, and no measurement of the renderer reads them.
RECOMPUTED = (
    "hhea.advanceWidthMax",
    "hhea.minLeftSideBearing",
    "hhea.minRightSideBearing",
    "hhea.xMaxExtent",
)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def wanted_codepoints() -> list[int]:
    """The code points the cut keeps: the tests' text, and printable ASCII."""
    codes = {ord(char) for text in TEST_TEXT for char in text}
    codes |= set(range(ASCII[0], ASCII[1] + 1))
    return sorted(codes)


def metrics(font) -> dict:
    """Every value of a face that decides a metric, as plain data."""
    head = font["head"]
    hhea = font["hhea"]
    os2 = font["OS/2"]
    post = font["post"]
    out = {
        "head.unitsPerEm": head.unitsPerEm,
        "head.xMin": head.xMin,
        "head.yMin": head.yMin,
        "head.xMax": head.xMax,
        "head.yMax": head.yMax,
        "head.modified": head.modified,
        "head.flags": head.flags,
        "head.macStyle": head.macStyle,
        "hhea.ascent": hhea.ascent,
        "hhea.descent": hhea.descent,
        "hhea.lineGap": hhea.lineGap,
        "hhea.advanceWidthMax": hhea.advanceWidthMax,
        "hhea.minLeftSideBearing": hhea.minLeftSideBearing,
        "hhea.minRightSideBearing": hhea.minRightSideBearing,
        "hhea.xMaxExtent": hhea.xMaxExtent,
        "hhea.caretSlopeRise": hhea.caretSlopeRise,
        "OS/2.sTypoAscender": os2.sTypoAscender,
        "OS/2.sTypoDescender": os2.sTypoDescender,
        "OS/2.sTypoLineGap": os2.sTypoLineGap,
        "OS/2.usWinAscent": os2.usWinAscent,
        "OS/2.usWinDescent": os2.usWinDescent,
        "OS/2.xAvgCharWidth": os2.xAvgCharWidth,
        "OS/2.fsSelection": os2.fsSelection,
        "OS/2.usWeightClass": os2.usWeightClass,
        "OS/2.sxHeight": os2.sxHeight,
        "OS/2.sCapHeight": os2.sCapHeight,
        "OS/2.ulCodePageRange1": os2.ulCodePageRange1,
        "OS/2.ulCodePageRange2": os2.ulCodePageRange2,
        "OS/2.panose": bytes(os2.panose.__dict__.values()),
        "post.underlinePosition": post.underlinePosition,
        "post.underlineThickness": post.underlineThickness,
        "post.isFixedPitch": post.isFixedPitch,
    }
    if "vhea" in font:
        vhea = font["vhea"]
        out["vhea.ascent"] = vhea.ascent
        out["vhea.descent"] = vhea.descent
        out["vhea.lineGap"] = vhea.lineGap
    return out


def names(font) -> list[tuple]:
    """Every name record: the face's identity, which the renderer reads."""
    out = []
    for record in font["name"].names:
        try:
            text = record.toUnicode()
        except UnicodeDecodeError:
            text = record.string.decode("latin-1")
        out.append(
            (record.nameID, record.platformID, record.platEncID, record.langID, text)
        )
    return sorted(out)


def advances(font, codepoints: list[int]) -> dict[int, int | None]:
    """The advance of every code point the cut keeps (None where the face has no glyph)."""
    cmap = font.getBestCmap()
    hmtx = font["hmtx"]
    out = {}
    for code in codepoints:
        glyph = cmap.get(code)
        out[code] = hmtx[glyph][0] if glyph is not None else None
    return out


def vertical_advances(font, codepoints: list[int]) -> dict[int, int | None]:
    """The vertical advance of every code point the cut keeps (None where the face has no glyph)."""
    if "vmtx" not in font:
        return {}
    cmap = font.getBestCmap()
    vmtx = font["vmtx"]
    out = {}
    for code in codepoints:
        glyph = cmap.get(code)
        out[code] = vmtx[glyph][0] if glyph is not None else None
    return out


def cut(source: Path, destination: Path) -> None:
    """The face the source holds, cut down to the tests' glyphs."""
    from fontTools.subset import Options, Subsetter
    from fontTools.ttLib import TTFont

    options = Options()
    options.set(
        layout_features=["*"],
        name_IDs=["*"],
        name_legacy=True,
        notdef_outline=True,
        recalc_bounds=False,
        recalc_timestamp=False,
        recalc_average_width=False,
        # The cut would prune the OS/2 table's Unicode and code page
        # ranges to the glyphs it kept, and the renderer reads the code
        # page ranges: a face whose ranges lost the Japanese code page is
        # no longer an East Asian face, and its line changes.
        prune_unicode_ranges=False,
        prune_codepage_ranges=False,
        retain_gids=False,
        drop_tables=[],
    )
    # The font is read the way fontTools' own loader reads it with these
    # options: head's box and its timestamp stay the source's.
    font = TTFont(source, recalcBBoxes=False, recalcTimestamp=False)
    codes = wanted_codepoints()
    # The name records, whole: the cut drops the ones above the ID 255
    # (the variable font's axis names), and the face's identity must
    # not change.
    name_records = [copy.deepcopy(record) for record in font["name"].names]
    before = {
        "metrics": metrics(font),
        "names": names(font),
        "advances": advances(font, codes),
        "vertical": vertical_advances(font, codes),
    }
    subsetter = Subsetter(options=options)
    subsetter.populate(unicodes=codes)
    subsetter.subset(font)
    font["name"].names = name_records
    # The cut is staged beside the fixture and takes its place only once it
    # is verified: a refused face leaves nothing behind (review of #441).
    staged = destination.with_name(destination.name + ".partial")
    font.save(staged)

    cut_font = TTFont(staged, recalcBBoxes=False, recalcTimestamp=False)
    after = {
        "metrics": metrics(cut_font),
        "names": names(cut_font),
        "advances": advances(cut_font, codes),
        "vertical": vertical_advances(cut_font, codes),
    }
    problems = []
    for key, value in before["metrics"].items():
        if key in RECOMPUTED:
            continue
        if after["metrics"][key] != value:
            problems.append(f"{key}: {value!r} became {after['metrics'][key]!r}")
    if before["names"] != after["names"]:
        problems.append("the name records differ")
    if before["advances"] != after["advances"]:
        problems.append("the advances differ")
    if before["vertical"] != after["vertical"]:
        problems.append("the vertical advances differ")
    cut_font.close()
    font.close()
    if problems:
        staged.unlink()
        raise SystemExit(
            f"{destination.name}: the cut face is not the source's metrics:\n  "
            + "\n  ".join(problems)
        )
    staged.replace(destination)


def licence(pack: Path, destination: Path, name: str) -> None:
    """The family's licence text, the one `pack` holds, checked against
    `pack`'s own lock."""
    lock_path = pack / "fonts.lock.json"
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    wanted = f"fonts/{name}"
    entry = next((e for e in lock["outputs"] if e["file"] == wanted), None)
    if entry is None:
        raise SystemExit(f"{lock_path}: no output names {wanted}")
    source = pack / wanted
    data = source.read_bytes()
    if sha256(data) != entry["sha256"]:
        raise SystemExit(f"{source}: its sha256 is not the one the lock names")
    destination.write_bytes(data)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Cut the renderer's font fixtures out of the npm font pack."
    )
    parser.add_argument(
        "--pack",
        type=Path,
        default=PACK,
        help="the pack's folder (the one holding fonts/); the default is the npm pack",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=HERE,
        help="where the fixtures are written; the default is this script's folder",
    )
    args = parser.parse_args(argv)

    missing = [
        name for name, _, _ in FACES if not (args.pack / "fonts" / name).is_file()
    ]
    if missing:
        print(
            "make_fixtures: the pack's font programs are not built: "
            + ", ".join(missing)
            + "\nmake_fixtures: build them first:\n"
            "  uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py",
            file=sys.stderr,
        )
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    for name, fixture, ofl in FACES:
        cut(args.pack / "fonts" / name, args.out / fixture)
        licence(args.pack, args.out / ofl, ofl)
        size = (args.out / fixture).stat().st_size
        print(f"make_fixtures: {fixture} ({size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
