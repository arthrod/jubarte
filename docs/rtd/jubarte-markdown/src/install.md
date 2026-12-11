<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Install and features

```sh
cargo add jubarte-markdown
```

The library is `jubarte_markdown`. It has no default features.

| Feature | Adds |
|---|---|
| `render` | the layout pass (jubarte-render, and jubarte-doc's `render`): `page_texts`, `with_page_markers`, and `<!-- page N of M -->` lines in reads. Without it those items do not exist |
| `embedded-fonts` | forwards jubarte-render's `embedded-fonts`: the 17 embedded font programs. Without them a page marker is refused with `FONT_UNAVAILABLE` when its document's family is on no source |
| `test-support` | helpers the other crates' tests share; forwards jubarte-doc's `test-support`; no stability promise |
