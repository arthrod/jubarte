#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0

"""collect_font_advances.py STEM_FILE OUT.json [--bench-root DIR]: each font's character advances, from Word's PDFs.

For every PDF a stem of STEM_FILE names under the bench's corpus (`state__rest`:
`corpus/word/state/pdf/rest.pdf`; the bench is `../neurotic_docx_bench` unless `--bench-root` says otherwise)
and for every font it uses, the advance of every character it sets, in thousandths of an em, and how often the
character is set.

The advance is the PDF's own: the font's /Widths array, read through its /ToUnicode map or, for Word's macOS
export, through the one-byte MacRoman or Windows encoding it names. It is exact where a subset program's tables
are renumbered, and it is there for fonts whose files a session cannot open (Office's cloud fonts). The space
is the one character an export may declare no width for and draw as no glyph (Cambria's subsets on macOS): its
advance is then read off the lines, as `observed_spaces` says, and reported as observed.
`scripts/gen_font_widths.py` turns the output into the renderer's table (arthrod/jubarte#362).

    python3 -I scripts/collect_font_advances.py stems.txt word_advances.json --bench-root ../neurotic_docx_bench
"""

import json
import re
import sys
import time
from pathlib import Path

import fitz

BENCH = (Path(__file__).resolve().parent.parent.parent / "../neurotic_docx_bench/corpus/word").resolve()
MIN_SPACES = 20  # observations before an undeclared space's advance is called measured


def stem_path(stem: str) -> Path:
    state, rest = stem.split("__", 1)
    return BENCH / state / "pdf" / f"{rest}.pdf"


def _utf16(hexes: str) -> str:
    raw = bytes.fromhex(hexes)
    return raw.decode("utf-16-be", errors="replace")


def to_unicode(stream: bytes) -> dict[int, str]:
    """Character code to text, from a ToUnicode CMap's bfchar and bfrange blocks."""
    out: dict[int, str] = {}
    text = stream.decode("latin1")
    hexes = r"<([0-9A-Fa-f]+)>"
    for block in re.findall(r"beginbfchar(.*?)endbfchar", text, flags=re.S):
        for src, dst in re.findall(hexes + r"\s*" + hexes, block):
            out[int(src, 16)] = _utf16(dst)
    for block in re.findall(r"beginbfrange(.*?)endbfrange", text, flags=re.S):
        for lo, hi, dst, array in re.findall(hexes + r"\s*" + hexes + r"\s*(?:" + hexes + r"|(\[.*?\]))", block, flags=re.S):
            lo, hi = int(lo, 16), int(hi, 16)
            if dst:
                start = int(dst, 16)
                for code in range(lo, hi + 1):
                    out[code] = chr(start + code - lo)
            else:
                for i, item in enumerate(re.findall(hexes, array)):
                    out[lo + i] = _utf16(item)
    return out


def font_widths(d: fitz.Document, xref: int) -> dict[str, int]:
    try:
        first = int(d.xref_get_key(xref, "FirstChar")[1])
        widths = [int(float(x)) for x in re.findall(r"-?\d+\.?\d*", d.xref_get_key(xref, "Widths")[1])]
        kind, target = d.xref_get_key(xref, "ToUnicode")
        if kind == "xref":
            mapping = to_unicode(d.xref_stream(int(target.split()[0])))
        else:
            # Word's macOS export (Quartz): one-byte codes in MacRoman or Windows order, no ToUnicode, and
            # a width of 0 for every code the subset lacks.
            encoding = d.xref_get_key(xref, "Encoding")[1].lower()
            codec = {"macromanencoding": "mac_roman", "winansiencoding": "cp1252"}.get(encoding.strip("/"))
            if codec is None:
                return {}
            mapping = {}
            for code in range(first, first + len(widths)):
                try:
                    mapping[code] = bytes([code]).decode(codec)
                except UnicodeDecodeError:
                    continue
            return {text: widths[code - first] for code, text in mapping.items()
                    if widths[code - first] > 0 and len(text) == 1}
    except Exception:  # a font without a width array is skipped
        return {}
    return {mapping[code]: widths[code - first] for code in mapping if 0 <= code - first < len(widths) and len(mapping[code]) == 1}


def _number(token: str) -> float:
    return float(token)


def cid_widths(d: fitz.Document, xref: int) -> dict[str, int]:
    """A Type0 font's widths: its descendant's /W array and /DW, read through the Type0 font's /ToUnicode
    (two-byte codes; an Identity encoding makes the code the glyph, so the code is the key)."""
    try:
        kind, desc = d.xref_get_key(xref, "DescendantFonts")
        if kind != "array":
            return {}
        # The first indirect reference ("[12 0 R]"): its object number.
        inner = int(desc.strip("[] ").split()[0])
        default = d.xref_get_key(inner, "DW")
        default_w = float(default[1]) if default[0] == "int" else 1000.0
        tokens = re.findall(r"\[|\]|-?\d+\.?\d*", d.xref_get_key(inner, "W")[1])
        widths: dict[int, float] = {}
        i = 0
        while i < len(tokens):
            if tokens[i] in "[]":
                i += 1
                continue
            first = _number(tokens[i])
            if i + 1 < len(tokens) and tokens[i + 1] == "[":
                j = i + 2
                cid = first
                while j < len(tokens) and tokens[j] != "]":
                    widths[int(cid)] = _number(tokens[j])
                    cid += 1
                    j += 1
                i = j + 1
            elif i + 2 < len(tokens) and tokens[i + 1] not in "[]" and tokens[i + 2] not in "[]":
                for cid in range(int(first), int(_number(tokens[i + 1])) + 1):
                    widths[cid] = _number(tokens[i + 2])
                i += 3
            else:
                i += 1
        kind, target = d.xref_get_key(xref, "ToUnicode")
        if kind != "xref":
            return {}
        mapping = to_unicode(d.xref_stream(int(target.split()[0])))
    except Exception:  # a font without a width array is skipped
        return {}
    return {text: round(widths.get(code, default_w)) for code, text in mapping.items() if len(text) == 1}


def observed_spaces(span: dict, declared: dict[str, int]) -> list[int]:
    """The advance of each space a span sets, in thousandths of an em, where the span is set unstretched:
    the character before the space moves by the width its font declares, so the line is neither justified
    nor kerned there. Word's macOS export declares no width for the space of some subsets (Cambria's
    among them): it draws none, and moves the pen by the space's own advance."""
    chars = [c for s in [span] for c in s["chars"]]
    size = span["size"]
    out: list[int] = []
    if size <= 0:
        return out
    for i, c in enumerate(chars):
        if c["c"] != " " or i == 0 or i + 1 >= len(chars):
            continue
        want = declared.get(chars[i - 1]["c"])
        before = chars[i]["origin"][0] - chars[i - 1]["origin"][0]
        if want is None or abs(before - want * size / 1000.0) > 0.06:
            continue
        gap = chars[i + 1]["origin"][0] - chars[i]["origin"][0]
        if gap > 0:
            out.append(round(gap / size * 1000))
    return out


def main() -> None:
    args = sys.argv[1:]
    global BENCH
    if "--bench-root" in args:
        at = args.index("--bench-root")
        BENCH = (Path(args[at + 1]) / "corpus/word").resolve()
        del args[at : at + 2]
    if len(args) != 2:
        raise SystemExit(__doc__)
    stems = [s for s in Path(args[0]).read_text().split("\n") if s.strip()]
    out = Path(args[1])
    fonts: dict[str, dict] = {}
    seen = 0
    t0 = time.time()
    for stem in stems:
        pdf = stem_path(stem)
        if not pdf.is_file():
            continue
        seen += 1
        try:
            with fitz.open(pdf) as d:
                for page in d:
                    for row in page.get_fonts(full=True):
                        name = row[3].split("+")[-1]
                        rec = fonts.setdefault(name, {"adv": {}, "count": {}, "space": {}})
                        found = font_widths(d, row[0])
                        if not found:
                            found = cid_widths(d, row[0])
                        for ch, width in found.items():
                            rec["adv"].setdefault(ch, width)
                    for b in page.get_text("rawdict")["blocks"]:
                        if b.get("type") != 0:
                            continue
                        for l in b["lines"]:
                            for s in l["spans"]:
                                if not s.get("chars"):
                                    continue
                                name = s["font"].split("+")[-1]
                                rec = fonts.setdefault(name, {"adv": {}, "count": {}, "space": {}})
                                for width in observed_spaces(s, rec["adv"]):
                                    rec["space"][width] = rec["space"].get(width, 0) + 1
                                count = rec["count"]
                                for ch in (c["c"] for c in s["chars"]):
                                    if ch not in "\n\r\t":
                                        count[ch] = count.get(ch, 0) + 1
        except Exception as exc:  # a PDF that cannot be read is skipped; the set is large
            print(f"skip {stem[:40]}: {exc}", file=sys.stderr)
    serial = {name: {"adv": {ord(ch): w for ch, w in r["adv"].items()},
                     "count": {ord(ch): n for ch, n in r["count"].items()},
                     "space": r["space"]} for name, r in fonts.items()}
    out.write_text(json.dumps({"pdfs": seen, "fonts": serial}))
    known = sum(sum(n for c, n in r["count"].items() if c in r["adv"]) for r in fonts.values())
    total = sum(sum(r["count"].values()) for r in fonts.values())
    print(f"{seen} PDFs, {len(fonts)} fonts, {known} of {total} characters have their advance -> {out} ({time.time() - t0:.0f}s)")
    for name, r in fonts.items():
        if " " not in r["adv"] and r["space"] and sum(r["space"].values()) >= MIN_SPACES:
            best = max(r["space"], key=r["space"].get)
            print(f"   no declared space: {name} steps its space {best} ({r['space'][best]} of {sum(r['space'].values())} observed)")
    for name, r in sorted(fonts.items(), key=lambda kv: -sum(kv[1]["count"].values()))[:45]:
        chars = sum(r["count"].values())
        have = sum(n for c, n in r["count"].items() if c in r["adv"])
        print(f"   {chars:9d} chars  {have * 100 // max(chars, 1):3d}% with advance  {len(r['adv']):5d} distinct  {name}")


if __name__ == "__main__":
    main()
