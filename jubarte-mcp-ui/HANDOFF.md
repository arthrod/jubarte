<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Handoff: the document card fits its frame (#314)

State on 2026-11-29. The card (`ui://jubarte/document.html`, served by
`jubarte mcp` and by the Python `jubarte-mcp`) now adapts to the width the host
gives it, from a 360 px phone to a 1440 px desktop.

## What changed

| Where | What |
| --- | --- |
| `src/view.js` | A single page sits in the middle of its column (`fit()` sets `left`). Columns side by side start their pages at one height, row by row when they wrap (two on a row, one below, around 800–1000 px): `alignColumns()`, re-run by a `ResizeObserver` on every column and by `document.fonts.ready`. The layout controls (Single / 2 columns / 3 columns / Swap) show only while two documents or more are open. The output meta line is built from `.meta-part` spans, so it wraps between parts instead of inside one. The file list shows each file's size. The host's `safeAreaInsets` become the `--safe-*` CSS variables. |
| `src/view.css` | Body padding follows the safe-area variables. A file's label shrinks with its cell and wraps a long name: the row is a `<button>`, and a bundled stylesheet makes every button `nowrap`, so the label resets `white-space`. `--align` pushes a column's pages down to the lowest top. Under 480 px the padding is tighter and the file grid has one column. |
| `src/pick.js` | `fileSize(bytes)` gives `B`, `KB` or `MB`, and `""` for anything else. |
| `src/document.html` | `nav.column-controls` starts out `hidden`. |
| `tsconfig.json`, `pnpm typecheck` | `tsc --checkJs` over `view.js`, `pick.js`, `fonts.js` and `pictures.js`, each marked `// @ts-check`. CI runs it before `pnpm test` (the Type-Safety check, #313). |
| `src/responsive.test.js` | jsdom tests: the controls, the meta parts, the file sizes and the safe-area variables. All four were RED before the change. |
| `e2e/responsive.e2e.mjs` | The measurer in real Chrome: list, single, three-document and uneven-header states (a long file name) at 360, 768, 900 and 1440 px, 16 cases in all. Each case checks:<br>• nothing scrolls sideways or sits past the frame's edge;<br>• each page is drawn at its own width or its column's, never smaller, and is centred;<br>• columns that share a row start their pages at one top;<br>• the controls show only with two documents or more. |

## Rebuild and repin, after any change under `src/`

The card's bytes are pinned twice, by hash and by size, in three files:
`crates/jubarte-mcp/src/ui.rs`, `tests/mcp/ui.rs` (`PIN`, `RAW_BYTES` and the
`assert_eq!(bytes.len(), …)`), and `scripts/sync_ui_card.py` (`PIN`).

1. `pnpm build` writes `jubarte-python/python/jubarte/ui/document.html`. It is
   tracked, and CI checks that it is reproducible.
2. Put the new sha256 and byte count into the three files.
3. `python3 scripts/sync_ui_card.py` writes `crates/jubarte-mcp/assets/document.html.gz`.
4. `cargo build --bin jubarte --features mcp`. Without `mcp` there is no
   `jubarte mcp`.

If step 2 is missed, the server refuses to start with "embedded UI card failed
integrity verification".

JSDoc type casts change the source but not the bundle, so they need no repin.

## Running the checks

```sh
pnpm typecheck && pnpm test                       # tsc, vitest, reader tests
JUBARTE_MCP=/path/to/wrapper node --test e2e/responsive.e2e.mjs
cargo nextest run --features mcp --test it_mcp    # from the repository root
cargo nextest run -p jubarte-mcp
```

`JUBARTE_MCP` names an executable that starts the server over stdio. For the
Rust server, use a two-line script that runs `target/debug/jubarte mcp "$@"`.
Without it, the harness takes `jubarte-python/.venv/bin/jubarte-mcp`, which
needs `jubarte-docx[mcp]`, the MCP SDK, installed in that venv.

Results on 2026-11-29 against the Rust server, after codex's review (which found the wrapped-row case and the missing lower bound on page width; the long-name state then exposed the clipped file list):

- typecheck: 0 errors;
- vitest: 295 passed, and the reader's tests 283 passed;
- `responsive.e2e.mjs`: 16 of 16;
- `it_mcp`: 120 passed, and the `jubarte-mcp` unit tests 33 passed.

## Known gaps

- **`e2e/card.e2e.mjs` speaks the Python server's arguments.** It calls
  `docx_compare` with `modified` and `docx_changes` with `path`, where the Rust
  server takes `revised` and `file`. Run against `jubarte mcp`, four of its
  five tests fail on those names, not on the card. Run against the Python
  server it needs the MCP SDK in the venv, and this machine's venv lacks it.
  This predates #314. Fixing it means reading each tool's `inputSchema` from
  `h.tools`, or one argument map per server.
- **The alignment leaves a gap.** To line up the pages, a column with a short
  header gets empty space above its page. The alternative, one shared header
  row, would need a grid across the columns.
- **Pages are small at 360 px.** Letter-size pages scale to about 0.4 to fit.
  The text is readable only after zooming, which the host allows, or in the
  Single layout.
- **A " ·" can dangle.** When the meta line wraps, the separator can end the
  first line. Putting the separator inside the following span would fix it.

## Next ideas

- Collapse the three views (Tracked / Original / Accepted) into a menu under
  400 px.
- On a phone, let `displayMode: "fullscreen"` (MCP Apps host context) switch
  to Single.
- Take a screenshot per state in `responsive.e2e.mjs` (`JUBARTE_E2E_SHOTS`),
  so a reviewer can see what the measurer measured.

## Where the work stands (2026-11-29, session stopped on request)

Stack #308 (`gh stack`), arthrod/jubarte, top three layers from this session:

| PR | Branch | Commit(s) | What |
| --- | --- | --- | --- |
| #315 | `skill/review3` | `15f08ee63`, `3b5fc205f`, `babfeacc5` | Review round 3 on #294: Type-Safety check (`pnpm typecheck`, pyrefly), cargo-deny, Sonar S8541/S8544 |
| #316 | `skill/card-fit` | `35fbfdc34` | The card fits its frame (#314), this handoff |
| #317 | `skill/review4` | `896f19114` | `check_skill_package.py` refuses a record whose mode contradicts its name |
| #318 | `skill/card-review` | `dbe9e6f23` | Codex's review of #316: wrapped rows align, shrunken pages refused, long names wrap |

Not done yet:

- **CI on #318 was not watched to the end.** When stopped: 13 pass, 15 pending,
  2 fail. Both failures are expected, not code: `commits are signed off` (DCO is
  red on every PR; never sign off for Arthur) and `CodSpeed Macro Runners`
  (runner prerequisite). Check the pending ones: `gh pr checks 318 --repo arthrod/jubarte`.
- **CodeRabbit re-review** was requested on #315–#318 (`@coderabbitai review`);
  its new comments, if any, still need a verdict and a reply each, one at a time.
- **Codex's findings are posted on #314 only** (with `dbe9e6f23`). They still
  need a reply on #316.
- Owner-only: landing 0.21.0 on jandira-tech (`land/<date>`, Arthur's go-ahead),
  the MCP Registry variables, the first crates.io publish of `jubarte-mcp`,
  OpenAI allow-listing, posting the launch kit.

Scratch for this work (gitignored): `.scratch/card-responsive/` (`rebuild.sh`,
review logs under `review/`, PR bodies `pr31*.md`, screenshots) and
`.scratch/card-check/mcp.sh` (the Rust-server wrapper for `JUBARTE_MCP`).
