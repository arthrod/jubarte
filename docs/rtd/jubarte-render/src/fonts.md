<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Fonts

Layout follows the fonts a document asks for. For each family and style it
uses, the renderer records which step found the face (a `FontStep`):

| Step | The face came from |
|---|---|
| `Embedded` | a font the document embeds |
| `Explicit` | the family itself, installed on the system or in jubarte's font folder |
| `AltName` | the `w:altName` the document's font table gives |
| `Theme` | a theme font slot |
| `WordSubstitution` | the face Word substitutes for the family |
| `OpenFallback` | a bundled metric-compatible face: Carlito for Calibri, Liberation Sans for Arial, Liberation Serif for Times New Roman, Liberation Mono for Courier New |
| `Generic` | the generic family the font table names (roman, swiss, modern, fixed) |
| `Unknown` | the last resort for a family nothing else knows |

`docx_to_pdf_report` returns the PDF with this font report
(one `FontReportEntry` per family and style); `font_report_json`
writes it as JSON. `jubarte debug FILE --check render` prints the fonts
asked for and what was loaded for each.

## Where fonts come from

| Variable | Effect |
|---|---|
| `JUBARTE_FONT_DIR` | jubarte's own font folder; without it, `~/Library/Application Support/jubarte/fonts` (macOS), `$XDG_DATA_HOME/jubarte/fonts` or `~/.local/share/jubarte/fonts` (Linux), `%APPDATA%\jubarte\fonts` (Windows) |
| `JUBARTE_FONT_INDEX` | the persistent font index, which remembers where each family was found; empty or `off` turns it off. Without it, `font-index.tsv` beside the font folder |
| `JUBARTE_SYSTEM_FONTS` | `off` skips the system, Word, Windows and cloud-font folders: a render then draws with the embedded faces, the document's own and `$JUBARTE_FONT_DIR` alone, so it depends on no font the machine happens to have. Read once per process |

From a source checkout, `scripts/install.sh --fonts-only`
(`scripts/install.ps1` on Windows) installs the supplemental fonts into
that folder.

WebAssembly has no installed fonts: there, `docxToPdf` paints with the fonts
a document embeds and the bundled faces, so Chinese, Japanese or Korean text
without an embedded font is not painted.

## The embedded faces are a feature

The 17 embedded programs (Carlito, Liberation Sans, Liberation Serif and
Liberation Mono, and Jubarte Math for equations, 7.5 MB) are behind the `embedded-fonts` feature;
`convert::EMBEDDED_FONTS` says whether this build carries them. A build
without them (the slim Agent Skills binary) is smaller, and takes each
catalogue slot's face from the machine instead, in this order:

1. the file Word draws on this machine (the family itself);
2. an installed face of the slot's own family and style;
3. an installed face of its open substitute, same style: Carlito for
   Calibri, Aptos, Aptos Display and Calibri Light; Liberation Sans for
   Arial, Verdana and Symbol; Liberation Serif for Times New Roman,
   Cambria, Georgia and Book Antiqua; Liberation Mono for Courier New and
   Consolas.

A family no source provides is refused, never guessed at: every
conversion (`docx_to_pdf`, `render`, `docx_to_png`,
`docx_render_report`) returns `ConvertError::FontUnavailable { family,
bold, italic }` before a page is written, and nothing panics. Its code is
`ConvertError::FONT_UNAVAILABLE`, the start of its `Display`, which also
names the open substitute to install.

`convert::font_doctor()` reports what this build on this machine can draw
with: whether the programs are embedded, the folders searched, and for
each of the four substitute families which of regular, bold, italic and
bold-italic are embedded, found installed, or missing.
`font_doctor_text` lays it out as `jubarte doctor` prints it.
