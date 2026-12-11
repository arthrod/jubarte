<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Install and features

```sh
cargo add jubarte-render
```

The library is `jubarte_render`. The `embedded-fonts` feature is on by default. Use `default-features = false` to leave the 17 font programs out and rely on document-embedded and installed fonts.

| Feature | Adds |
|---|---|
| `embedded-fonts` | the 17 embedded font programs (Carlito, Liberation Sans, Serif and Mono, and Jubarte Math for equations, 7.5 MB). Without them a render takes each face from the machine and refuses a family on no source with `FONT_UNAVAILABLE`; see [Fonts](fonts.md) |
| `perf-profile` | stage counters and timers; forwards jubarte-opc's `perf-profile`. Diagnostic only |
| `test-support` | the font-resolution helpers the other crates' tests reach; no stability promise |

The PDF renderer is pure Rust. What it paints depends on the fonts it can
find; see [Fonts](fonts.md).
