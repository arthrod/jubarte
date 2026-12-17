<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# jubarte-fonts

The fonts the jubarte DOCX engine's renderer needs to draw the documents
Microsoft Word draws.

The engine embeds a handful of Latin fonts. A Japanese, Chinese or
mathematical document asks for a family the engine does not have, and the
renderer falls back to a face that does not paint the text. This package
carries those fonts, in one place, and `jubarte-wasm` registers them with
the engine when it loads: the Node build reads them from disk, the browser
build fetches them.

It is an **optional** dependency. Without it the engine works as before,
with the fonts it embeds; with it, the documents that need more are drawn
with the right ones.

## Using it

`jubarte-wasm` loads the pack by itself. Nothing to do:

```js
const jubarte = require("jubarte-wasm");
const pdf = jubarte.docxToPdf(docxBytes);
```

The pack can also be loaded by hand, in Node:

```js
const pack = require("jubarte-fonts");
for (const font of pack.fonts()) {
  jubarte.registerFont(font.family, font.bold, font.italic, font.bytes);
}
```

`fonts()` returns one `{family, bold, italic, bytes}` entry per font the
manifest lists.

## The manifest

`manifest.json` is the pack's index:

```json
{
  "version": "0.1.0",
  "fonts": [
    { "family": "MS Mincho", "bold": false, "italic": false, "file": "fonts/NotoSerifJP-Regular.ttf" }
  ]
}
```

Each entry names:

| Field | What it is |
| --- | --- |
| `family` | the Word family name the entry stands in for |
| `bold` | whether the file is the family's bold face |
| `italic` | whether the file is the family's italic face |
| `file` | the font file, relative to the package folder |

A file is registered under the family name, so Word's own fonts are drawn
with the pack's stand-ins: a document that asks for `MS Mincho` is drawn
with the pack's `MS Mincho`.

## The fonts this pack carries

| Font | Word family it stands in for |
| --- | --- |
| Noto Sans JP | `MS Gothic`, `MS PGothic`, `MS UI Gothic`, `Yu Gothic`, `Yu Gothic UI`, `Meiryo` |
| Noto Sans JP (light) | `Yu Gothic Light` |
| Noto Serif JP | `MS Mincho`, `MS PMincho`, `Yu Mincho` |
| Noto Sans TC | `Microsoft JhengHei`, `PMingLiU`, `MingLiU` |
| Lato | `Lato` (and `Lato Light`) |
| Montserrat | `Montserrat` |
| Roboto | `Roboto` |

## Building the fonts

The programs in `fonts/` are a build output, not source: they are not in
git. `build_fonts.py` makes them from the pinned google/fonts sources —
`fonts.lock.json` names the commit, and what every face is made of — and
each family's licence lands beside it:

```
uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py
```

`--check` verifies the files that are there against the lock, and builds
nothing.

## Licence

The package holds two kinds of thing, under two licences:

- **the code** — the manifest, the loader and these pages — is under the
  [Apache License 2.0](LICENSE), © Jandira Technologies, LLC;
- **the font binaries** are under the
  [SIL Open Font License 1.1](https://scripts.sil.org/OFL), and keep their
  own copyright notices. They are listed, with their sources and the
  licence text, in this package's
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and each family keeps
  its licence in `fonts/OFL-<family>.txt`.

See [NOTICE](NOTICE).
