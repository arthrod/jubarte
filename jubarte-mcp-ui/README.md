<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# jubarte-mcp-ui

The document card that `jubarte-mcp` serves to MCP Apps hosts as
`ui://jubarte/document.html`. When a host such as Claude, VS Code, ChatGPT
or Antigravity calls `docx_text`, `docx_compare`, `docx_edit` or `docx_view`,
it shows the document as paginated paper, with tracked changes, the
Tracked/Original/Accepted views and the discussions, inline or in a side
panel.

The view is jubarte-app's reader (`reader/`, copied from jubarte-app) dressed
in the desk's stylesheet (`src/desk/styles.css`, unchanged), around the
[MCP Apps](https://github.com/modelcontextprotocol/ext-apps) bridge. It is
private to this repository: nothing here is published to npm. The build
writes one self-contained HTML file into the Python package, which commits
it.

## Build

```sh
cd jubarte-mcp-ui
pnpm install
pnpm build   # writes ../jubarte-python/python/jubarte/ui/document.html
pnpm test    # vitest for src/, node:test for the copied reader
```

The build is reproducible, so the same sources give the same bytes. After
changing anything here, rebuild and commit `document.html` with the change.

## Server budgets and discovery

Before reading via any read tool (`docx_text`, `docx_view(path)`,
`docx_preview`, `docx_changes`, `docx_comments`, `docx_validate`,
`docx_audit`, `docx_inspect`), the server admits at most 64 MiB of
compressed DOCX bytes, 4,096 ZIP entries, 32 MiB of total declared
uncompressed XML bytes, and 1 GiB of total declared binary bytes. Which
side a part falls on is sniffed from its content first (UTF-32, UTF-8 and
UTF-16 BOMs, `<` with or without a BOM after optional whitespace), and
second from its declared content type: whatever the engine could read as
markup stays on the bounded side. Every binary part is then replaced in
memory by a tiny stand-in of the same name — a 1x1 PNG for image-typed
parts (the reader embeds pictures however small they are), empty bytes
for other binary parts larger than 1 MiB; small non-image binaries are
kept, so tools that read them keep their fidelity — while content types
and relationships are
kept, so the engine still sees each picture and the picture placeholders
keep working. Classification and budgets read only the central directory
and the first 512 bytes of each part's zip stream, so a binary part never
costs engine work however large it declares itself; when a binary part
forces a rebuild, the XML parts — already bounded by the 32 MiB XML budget —
are then read whole and repackaged with the stand-ins. The rebuild stamps a fixed DOS date on
every entry, so it is deterministic, and `docx_inspect` reports the
user's file sha256, not the rebuild's. These are input budgets, separate
from the resulting Markdown size. Only the content types are parsed
before the engine runs, with DTDs refused. The engine still validates
the package. Rendered Markdown and the serialized UTF-8 preview response
must each fit 2 MiB. `docx_text` also returns picture stand-ins. Above
8 MiB of XML `docx_text` omits the page markers (a notice in its answer
says so) but returns the full text. Time, not bytes, bounds a call: each
read tool runs its engine call in a worker process and waits at most
`JUBARTE_MCP_DEADLINE_S` seconds (default 30 s); on expiry only the worker
it killed is replaced, and the tool answers with an error
naming the deadline (very long paragraphs are slow, see issue #189). The
pool holds `JUBARTE_MCP_WORKERS` workers (default 2, minimum 1): a call
takes an idle worker, starts one if the pool has room, or waits for one,
so one slow document does not block the other tools. With N workers, more
than N concurrent slow documents queue: a call that cannot get a worker
before its own deadline answers with a busy-pool error naming
`JUBARTE_MCP_WORKERS` instead of waiting longer. A worker whose
serialized reply would exceed `JUBARTE_MCP_MAX_REPLY_BYTES` (default
64 MiB) sends a short error instead, and the parent reads at most that
plus a margin, so an oversized reply is a tool error, never an unbounded
allocation; the deadline covers the whole call, including reading and
decoding the reply. A worker watches its parent and exits when the parent
dies, whatever the signal, and the server kills its workers on a clean
shutdown and on SIGTERM; a worker that dies mid-call reports `engine
worker crashed (exit code N)`, and the next call recovers on a fresh
worker. A
refused document must be made smaller outside these MCP tools, unless
the error names the deadline — then a smaller paragraph, not a smaller
document, is what helps; switching read tools does not bypass admission.
`docx_audit` has its own smaller XML budget of 1 MiB, and its refusal
names the budget that refused. `docx_inspect` answers are bounded to
1 MiB of serialized JSON (a normal picture fixture returns 170 KiB).

Automatic discovery uses descriptor-relative, no-follow directory traversal
where available. Otherwise it scans by path, checking each folder's identity
and containment before and after listing. Every surviving non-link entry must still
exist inside root with the identity seen during the scan before any entries
from that folder are published or traversed. A mismatch drops the whole
folder and marks the result incomplete; file links are skipped. Content
reads go through the native root capability. Directory
or entry permission errors mark a discovery result as incomplete
(`truncated: true`), while files deleted during enumeration are skipped.

## What the build guarantees

- One file and no fetches. Hosts render the view under a default-deny CSP
  (`font-src 'self'`, no `data:`). Scripts and styles are inlined, and the
  fonts are registered from bytes with `FontFace`, which is not a fetch. The
  reader's own `@font-face` rules point at `/fonts/…` on the app's server, so
  the build drops them, and it fails if they move.
- Licences travel with it. The file opens with the full licence text of every
  npm package Rollup bundled, found from the bundle's module list, and of
  the three fonts. A bundled package without a licence file fails the build.
- Links stay outside the card. An in-document anchor scrolls the card; a web
  or mail link goes to the host (`ui/open-link`); anything else is ignored.

## Layout

| Path | What |
| --- | --- |
| `src/document.html`, `src/view.js`, `src/view.css` | the card |
| `src/pick.js` | which document a tool call shows; needs no tool name |
| `src/fonts.js`, `src/fonts/` | Manrope, JetBrains Mono, Source Serif 4 (OFL-1.1) |
| `src/desk/` | jubarte-app's stylesheet and icon |
| `reader/` | jubarte-app's reader and its vendored Premirror |
| `THIRD_PARTY_NOTICES.md` | what comes from other projects |

## License

Apache-2.0, except the vendored and font files listed in
`THIRD_PARTY_NOTICES.md`.
