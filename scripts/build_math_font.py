# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""Builds Jubarte Math, the face equations take when the machine has no
Cambria Math (#387): STIX Two Math with its CFF outlines converted to
TrueType ones, which the PDF writer embeds (FontFile2), and renamed, as
the SIL OFL 1.1 asks of a Modified Version ("STIX Two" is a Reserved Font
Name), cut to the blocks Word's equations draw. Metrics, the MATH table
and every layout table are kept for the glyphs that remain. Run: uvx --from fonttools python scripts/build_math_font.py [src.otf]
"""

import sys
from pathlib import Path

from fontTools import subset
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont, newTable

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "tests/fixtures/fonts/STIXTwoMath.otf"
OUT = ROOT / "crates/jubarte-render/assets/fonts/JubarteMath-Regular.ttf"
MAX_ERR = 1.0  # font units: 1/1000 em
# The blocks Word's equations draw: Latin, Greek, accents, punctuation,
# letterlike symbols, arrows, operators, technical (bracket pieces),
# geometric shapes, the supplemental operators and the math alphanumerics.
UNICODES = (
    "U+0020-007E,U+00A0-00FF,U+0131,U+0237,U+02C6-02DD,U+0300-036F,"
    "U+0391-03C9,U+03D0-03F6,U+2000-206F,U+20D0-20F0,U+2100-215F,"
    "U+2190-21FF,U+2200-22FF,U+2300-23FF,U+25A0-25FF,U+27C0-27FF,"
    "U+2900-2AFF,U+1D400-1D7FF"
)


def math_glyphs(font: TTFont, keep: set[str]) -> set[str]:
    """The glyphs the MATH table reaches from `keep`: size variants and the
    parts a tall delimiter or integral is assembled from, followed until no
    new glyph appears (a variant has its own assembly, as `uni222B.up`)."""
    table = font["MATH"].table.MathVariants
    reach: dict[str, set[str]] = {}
    for coverage, constructions in (
        (table.VertGlyphCoverage, table.VertGlyphConstruction),
        (table.HorizGlyphCoverage, table.HorizGlyphConstruction),
    ):
        if coverage is None:
            continue
        for name, construction in zip(coverage.glyphs, constructions):
            out = reach.setdefault(name, set())
            for record in construction.MathGlyphVariantRecord or []:
                out.add(record.VariantGlyph)
            assembly = construction.GlyphAssembly
            if assembly is not None:
                for part in assembly.PartRecords:
                    out.add(part.glyph)
    closed = set(keep)
    todo = list(keep)
    while todo:
        for name in reach.get(todo.pop(), ()):
            if name not in closed:
                closed.add(name)
                todo.append(name)
    return closed


def main() -> None:
    src = Path(sys.argv[1]) if len(sys.argv) > 1 else SRC
    font = TTFont(src, recalcTimestamp=False)
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    options.glyph_names = True
    # First the cut and its GSUB closure (ssty, dtls...), then every glyph
    # the MATH table reaches from those, cut again with the full set.
    probe = TTFont(src, recalcTimestamp=False)
    first = subset.Subsetter(options)
    first.populate(unicodes=subset.parse_unicodes(UNICODES))
    first.subset(probe)
    keep = math_glyphs(font, set(probe.getGlyphOrder()))
    subsetter = subset.Subsetter(options)
    subsetter.populate(glyphs=sorted(keep), unicodes=subset.parse_unicodes(UNICODES))
    subsetter.subset(font)
    order = font.getGlyphOrder()
    glyph_set = font.getGlyphSet()
    glyf = newTable("glyf")
    glyf.glyphOrder = order
    glyf.glyphs = {}
    for name in order:
        pen = TTGlyphPen(glyph_set)
        glyph_set[name].draw(Cu2QuPen(pen, MAX_ERR, reverse_direction=True))
        glyf.glyphs[name] = pen.glyph()
    font["glyf"] = glyf
    font["loca"] = newTable("loca")
    del font["CFF "]
    if "DSIG" in font:
        del font["DSIG"]
    maxp = font["maxp"]
    maxp.tableVersion = 0x00010000
    for field in (
        "maxZones", "maxTwilightPoints", "maxStorage", "maxFunctionDefs",
        "maxInstructionDefs", "maxStackElements", "maxSizeOfInstructions",
        "maxComponentElements",
    ):
        setattr(maxp, field, 0)
    maxp.maxZones = 1
    maxp.maxComponentDepth = 0
    font["head"].glyphDataFormat = 0
    font["post"].formatType = 2.0
    font["post"].extraNames = []
    font["post"].mapping = {}
    font.sfntVersion = "\x00\x01\x00\x00"
    for record in font["name"].names:
        if record.nameID in (0, 7, 13, 14):
            continue  # copyright, trademark and licence travel unchanged
        text = record.toUnicode()
        text = text.replace("STIX Two Math", "Jubarte Math")
        text = text.replace("STIXTwoMath", "JubarteMath")
        text = text.replace("STIX Two", "Jubarte")
        text = text.replace(";STIX;", ";JBRT;")  # the unique ID's vendor token
        record.string = text
    font["name"].setName(
        "Jubarte Math: a Modified Version, in TrueType outlines, of a face under "
        "the SIL Open Font License 1.1; its copyright notice names the original.",
        10, 3, 1, 0x409,
    )
    font.save(OUT)
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes, {len(order)} glyphs)")


if __name__ == "__main__":
    main()
