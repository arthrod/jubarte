<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# jubarte-font-pack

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
const pack = require("jubarte-font-pack");
for (const font of pack.fonts()) {
  jubarte.registerFont(font.family, font.bold, font.italic, font.bytes);
}
```

`fonts()` returns one `{family, bold, italic, bytes}` entry per font the
manifest lists, and an empty array when the manifest lists none.

## The manifest

`manifest.json` is the pack's index:

```json
{
  "version": "0.1.0",
  "fonts": [
    { "family": "MS Gothic", "bold": false, "italic": false, "file": "fonts/NotoSansJP-Regular.ttf" }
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
with the pack's stand-ins: a document that asks for `MS Gothic` is drawn
with the pack's `MS Gothic`.

## The fonts this pack will carry

None ship yet: this version is the pack's skeleton, its manifest lists no
font, and `fonts/` is empty. These are the families it will carry, and
the Word family each stands in for:

| Font | Word family it stands in for |
| --- | --- |
| Noto Sans JP | `MS Gothic`, `Yu Gothic`, `Yu Gothic Light` |
| Noto Serif JP | `MS Mincho`, `Yu Mincho` |
| Noto Sans TC | `Microsoft JhengHei` |
| Lato | `Lato` |
| STIX Two Math | `Cambria Math` |

## Licence

The package holds two kinds of thing, under two licences:

- **the code** — the manifest, the loader and these pages — is under the
  [Apache License 2.0](LICENSE), © Jandira Technologies, LLC;
- **the font binaries**, when they arrive, are under the
  [SIL Open Font License 1.1](https://scripts.sil.org/OFL), and keep their
  own copyright notices. They will be listed, with the licence text, in this
  package's `THIRD_PARTY_NOTICES.md`.

This version ships no font binary, so it carries no third-party notice yet.
See [NOTICE](NOTICE).
