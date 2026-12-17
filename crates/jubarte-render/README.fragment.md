<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

The render product of the [jubarte]({{repository}}) DOCX engine: it lays
a Word document out page by page and writes a PDF, or one PNG per page. The
layout engine is its own and aims at Microsoft Word's output; it does not
call Word or LibreOffice. Tracked changes and comments are drawn in one of
three styles: jubarte's conventional colours (the default), Word's, or a
custom palette.

## Where it sits

`jubarte-dom` → `jubarte-opc` → `jubarte-redlines` / `jubarte-render` →
`jubarte-doc` → `jubarte-markdown` → `jubarte-edit` → `jubarte-cli` / `jubarte-mcp` → `jubarte`

`jubarte-render` sits on `jubarte-dom` and `jubarte-opc`, beside
`jubarte-redlines`. The document, Markdown and edit layers use it behind
their `render` features.

## When to use this crate

Depend on `jubarte-render` when DOCX to PDF or PNG is what you need. It does
not compare documents and does not read Markdown: Markdown reaches PDF
through `jubarte-markdown`, which writes a DOCX first. For comparing and
rendering together, depend on the facade crate [`jubarte`](https://crates.io/crates/jubarte).

## Install

```sh
cargo add jubarte-render@{{version}}
```

or in `Cargo.toml`:

```toml
[dependencies]
jubarte-render = "{{version}}"
```

The jubarte crates are released together at one version and pin each other
exactly, so depend on the same version of every jubarte crate you use.
Minimum supported Rust version: 1.94.

## Cargo features

`embedded-fonts` is on by default. Set `default-features = false` to
use only document-embedded and installed fonts.

| Feature | What it adds |
|---|---|
| `embedded-fonts` | The 17 embedded font programs (Carlito, Liberation Sans, Serif and Mono, and Jubarte Math for equations, 7.5 MB). Without them a render takes its faces from the machine and refuses a family neither installed nor covered by an open substitute with `FONT_UNAVAILABLE`; `convert::font_doctor` says what the machine has. |
| `perf-profile` | Forwards to `jubarte-opc/perf-profile`: stage counters and timers. Diagnostic only. |
| `test-support` | Hidden helpers for jubarte's own tests; not a public API. |

## Example

```rust,no_run
use jubarte_render::convert::{PdfOptions, RevisionStyle, docx_to_pdf, docx_to_pdf_with, docx_to_png};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let docx = std::fs::read("redline.docx")?;

    // Default options: tracked changes in the conventional colours.
    std::fs::write("redline.pdf", docx_to_pdf(&docx)?)?;

    // Tracked changes drawn the way Microsoft Word prints them.
    let word = PdfOptions { revisions: RevisionStyle::Word, ..PdfOptions::default() };
    std::fs::write("redline-word.pdf", docx_to_pdf_with(&docx, word)?)?;

    // One PNG per page, at 96 dpi.
    for (n, png) in docx_to_png(&docx, PdfOptions::default(), 96.0)?.iter().enumerate() {
        std::fs::write(format!("page-{}.png", n + 1), png)?;
    }
    Ok(())
}
```

## Modules

- `convert`: DOCX to PDF and PNG (`docx_to_pdf`, `docx_to_pdf_with`,
  `docx_to_png`, `docx_to_pdf_report`), the options (`PdfOptions`,
  `RevisionStyle`, `CommentPlacement`), page diffs (`diff_render`) and the
  font report.
- `registered`: font programs a caller registers at run time under the Word
  family they stand in for (`register_font`, `registered_font_count`,
  `clear_registered_fonts`, re-exported at the crate root). A registered
  face answers when no file on the machine has the family; an installed
  file keeps priority. Only TrueType (`glyf`) programs are accepted.
- Re-exported from the layers below: `opc` and `admission` (`jubarte-opc`);
  `xmllinq`, `namespaces` and `util` (`jubarte-dom`).

## Fonts

A run is drawn with the font the document embeds for it, else the installed
font of that name, else the substitutes Word would use, else a face bundled
in this crate that keeps the original's metrics (Carlito for Calibri,
Liberation Sans for Arial, Liberation Serif for Times New Roman, Liberation
Mono for Courier New). A substitute can change the layout, so install the
fonts your documents name for output closest to Word's. `JUBARTE_FONT_DIR` adds a font folder, and `JUBARTE_FONT_INDEX` moves
the persistent font index (`off` disables it). `JUBARTE_SYSTEM_FONTS=off`
skips the system, Word and cloud-font folders: a render then uses the
embedded faces and `JUBARTE_FONT_DIR` alone.

The crate bundles 17 font programs under `assets/fonts/`: Carlito and the
Liberation Sans, Serif and Mono families, each in four styles, and Jubarte
Math, STIX Two Math in TrueType outlines, for equations when the machine
has no Cambria Math. They are
compiled in by the `embedded-fonts` feature. A build without it takes each
face the programs stood for from the machine instead, and refuses a family
neither installed nor covered by its open substitute with
`FONT_UNAVAILABLE` (`ConvertError::FontUnavailable`) before writing a
page. `convert::font_doctor` reports what such a build finds on a machine.
The `FONT_UNAVAILABLE` guarantee covers missing catalogue faces, not missing
script glyphs. CJK/Thai/Devanagari/Thaana without a covering document or
installed fallback face paint `.notdef` blanks, even if a Latin substitute
is available. `doctor` lists the installed styles of the known script
fallback candidates in `script_families`; an empty `host` means missing.
Neither this list nor the substitute list proves coverage of every glyph.

The fonts keep
their own licence: both families are under the SIL Open Font License 1.1,
with their copyright notices in
[`LICENSE-Carlito`](assets/fonts/LICENSE-Carlito) and
[`LICENSE-Liberation`](assets/fonts/LICENSE-Liberation), which ship in the
crate beside the fonts.

## License

The code is [Apache-2.0](LICENSE), except two files adapted from
markdown2pdf under the MIT License; the bundled fonts keep the licenses
named above. `THIRD_PARTY_NOTICES.md`, which ships with the crate,
names them and carries their notices.
