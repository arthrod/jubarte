<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

The stdio Model Context Protocol adapter for Jubarte. Build the facade with
`cargo build --features mcp`, then run `jubarte mcp --root /absolute/directory`.
The `mcp` feature is opt-in; ordinary CLI builds do not depend on rmcp.
The root must be an existing absolute directory and is canonicalized before
the server starts. Invalid roots produce a diagnostic on stderr and a failing
exit status.

The synchronous `serve_stdio(&ServeOptions)` entry point owns a current-thread
Tokio runtime. It supports modern `server/discover` and direct requests using
protocol `2026-07-28` with per-request metadata, and legacy `initialize` using
`2025-11-25`. Standard output contains only newline-delimited JSON-RPC; closing
standard input shuts down the server.

The adapter exposes the document tools below, the embedded Jubarte skill and
the MCP Apps document card, with no prompts. It calls only
engine libraries, never `jubarte-cli`, child processes, or network services.

## Document tools (Layer 4)

All paths are strings relative to the configured root. Outputs must be new;
there is no overwrite flag. An existing output returns `EXISTS` with
`X exists; choose a new out path (this server never replaces files)`. This also
applies if another process creates the destination after staging; the existing
file stays intact. The shared gate admits every tool before its engine
work moves to `spawn_blocking`, carrying the permit until publication finishes.
Request cancellation is checked before work, before staging, and before each
commit. Cancelling synchronous engine work does not stop its thread.

| Tool | Arguments | Result data |
| --- | --- | --- |
| `docx_read` | `file`, `view` (`tracked`, `clean`, `original`), `range` (CLI paragraph selection) | Markdown with p/r/c ids and source SHA-256 |
| `docx_edit_plan` | `file`, inline `plan` with mandatory `source_sha256`, `out`, `dry_run` | Edit report; publishes the redline DOCX, or nothing for dry run |
| `docx_compare` | `original`, `revised`, `out`, `author`, `datetime`, `mode` (`word`, `word-windows`) | New tracked DOCX path |
| `docx_accept` | `file`, `out`, `ids` or `all` (all by default) | New accepted DOCX path |
| `docx_reject` | `file`, `out`, `ids` or `all` (all by default) | New rejected DOCX path |
| `docx_changes` | `file`, optional `author` array of exact names (repeatable CLI `--author`; empty selects all) | Logical change records, as CLI JSONL records in an array |
| `docx_comments_list` | `file`, optional `author` and `latest` (last matching comment per thread, like CLI `--latest`) | Comment records including required `ref` (`cN`) and numeric `id` |
| `docx_comments` | `file`, required `action` (`add`, `reply`, `resolve`), `out`, `author`; optional `datetime`; add takes `paragraph`, `find`, `text`; reply takes `comment_id`, `text`; resolve takes `comment_id`, `done`; `comment_id` accepts listing `ref` (`cN`), numeric `id` or its string, normalized to `cN` | New DOCX path |
| `docx_validate` | `file` | Ring-1 findings; findings make the result an error |
| `docx_convert` | `file`, `out`, `to` (`pdf`, `png`, `md`, `docx`), `track_changes` (`all`, `accept`, `reject`), `author`, `datetime`; render options `revisions`, `revision_palette`, `dpi` | Render report or new output path |
| `docx_diff` | `old`, `new`, `author`, `datetime`, `columns` | CLI paragraph patch text |
| `docx_scrub` | `file`, `out`, optional `author_alias`, `rsids`, `docprops`, `comments` | New scrubbed DOCX path; no selectors means scrub all metadata |
| `docx_capabilities` | none | Engine capability manifest, identical to CLI `capabilities --json` |
| `docx_doctor` | none | Render `font_doctor` report, identical to CLI `doctor --json` |

`tools/list` gives JSON Schema 2020-12 input/output schemas and annotations.
Every result has `structuredContent` and a text block containing the same JSON:
`ok`, `code`, `message`, `data`, `outputs`, `warnings`, `durability_uncertain`.
Success uses `OK`. Refusals use `isError: true`, with codes including
`INVALID_ARGUMENT`, `INVALID_DOCX`, `STALE_SOURCE`, `FONT_UNAVAILABLE`,
`PATH_REFUSED`, `EXISTS`, `TOO_LARGE`, `BUSY`, `CANCELLED`, and edit-engine codes.
Unknown tools or malformed protocol envelopes use JSON-RPC errors.
Publication failures retain committed paths, cleanup warnings, and durability
uncertainty; never retry assuming an error means nothing was committed.

Read, changes, comments-list, validate, diff, capabilities and doctor advertise
`readOnlyHint: true`. `docx_comments` adds, replies or resolves and advertises
`readOnlyHint: false`; use `docx_comments_list` to list comments. All
tools advertise `destructiveHint: false`, `openWorldHint: false`, and
`idempotentHint: true`: repeated writes cannot overwrite an existing output.

Dates omitted from compare/diff/conversion/comment mutation or an edit plan
(including a null plan date) use the current UTC time at whole-second precision,
like the CLI. For reproducible byte comparisons, pass one explicit datetime to
both MCP and the CLI. Scrub preserves existing revision dates; it does not
create revision timestamps or accept a datetime argument.
Author defaults to `Jubarte` except comment mutations, which require an author.

PNG output follows the CLI: `out: "pages.png"` publishes
`pages-page-01.png`, etc., using document page numbers. All pages are staged
before any commit; a pre-existing page refuses the set. Atomic no-clobber
commits can still fail after earlier pages were published; the result records
those paths. `revisions: "custom"` requires `revision_palette`, using the CLI
palette syntax. Rendering flags are refused for Markdown/DOCX output.

The full facade's `embedded-fonts` feature supplies embedded faces; the MCP
crate itself does not enable them. Slim renders with no usable fonts return
`FONT_UNAVAILABLE` before any output is staged. MCP startup permanently disables
persistent font-index writes for its process via
`jubarte_render::convert::disable_font_index_writes`; in-memory caching remains.
Markdown conversion and comparison load local image bytes through `Root::read`, decoding
percent escapes before confinement. Escaping or unreadable images refuse the
operation; URLs are never fetched. Embedded data/drawing payloads stay in memory.


## Embedded skill (Layer 5)

Discovery advertises `io.modelcontextprotocol/skills` with `directoryRead: true`
and the Resources capability. `skills/list` returns the `jubarte` skill;
`skills/get` takes `{"uri":"skill://jubarte/SKILL.md"}`. Its description and
other frontmatter fields come from the packaged `SKILL.md`.

The complete manifest contains `SKILL.md` and every Markdown reference, with
SHA-256 digests (`sha256:` plus lowercase hex) and byte sizes. `resources/read`
returns their original UTF-8 text with MIME type `text/markdown`.
`resources/list` lists the skill manifest with its frontmatter name and description.
`resources/directory/read` lists direct children of `skill://jubarte` and
`skill://jubarte/references` (without trailing slashes). Directory entries
use `inode/directory`; file entries include sizes. Unknown skills, resource
URIs, and non-directory URIs passed to directory read return `-32602`.

On protocol `2026-07-28` all four responses have `resultType: "complete"`,
`ttlMs: 300000`, and `cacheScope: "public"`. The same methods work after legacy
`2025-11-25` initialization; rmcp omits the modern result and cache fields for
those peers. The manifest contains no executable or `ui://` entry.

Malformed parameters for `skills/get`, `resources/read`, and
`resources/directory/read` return `-32602` (Invalid params). Unknown methods
retain `-32601` (Method not found).

The canonical instructions live in `skills/jubarte/` at the repository root.
Run `python3 scripts/sync_skill.py` after editing them, then
`python3 scripts/sync_skill.py --check` to verify the crate's byte-identical
copy at `crates/jubarte-mcp/skill/jubarte/`. Cargo includes that directory and
`build.rs` in the published package. The build script walks files in sorted
order, refuses non-Markdown files and symlinks, validates UTF-8, parses YAML
frontmatter using the already-locked saphyr package, and generates
`include_bytes!` entries. YAML parsing is a build dependency only.
The process constructs one immutable catalog on first use; serving it never
reads the skill from the runtime filesystem.

## Confinement API (Layer 3)

`confinement::Root` holds `jubarte_edit::publication::OutputRoot` for the
server lifetime. `read(&permit, path)` opens a regular file through that handle
and rejects inputs above `MAX_INPUT_BYTES` (512 MiB) with `INPUT_TOO_LARGE`,
including files that grow during the read. Input names accept ordinary host
punctuation and Unicode; exports retain the stricter portable-name policy.
Traversal, absolute/Windows namespaces, NULs and reserved device names are
refused. Capability resolution prevents symlinks
from escaping the root; regular in-root hard links remain readable.

`publish_new(&permit, path, bytes, &context.ct)` stages verified bytes and checks the
rmcp request cancellation token before staging and immediately before commit.
For separate computation/staging/commit phases, use `prepare_new` and then
`PendingOutput::commit(&context.ct)`. Both `read` and `prepare_new` also require
`&JobPermit` from this root's gate; a pending output borrows it until commit or
drop. A permit from another root is refused. Dropping the pending output cleans up
staging and the directories this job created, deepest-first and best effort.
Pre-existing or substituted directories are preserved. Existing destinations are always refused, including
input aliases, symlinks and files with multiple hard links. Atomic no-clobber
installation also refuses a destination created after staging. Publication
errors retain committed paths, durability uncertainty and cleanup warnings.
Cancellation arriving after the final checkpoint cannot undo a commit.

At root open, the server creates one private `.jubarte-staging/` container.
Each server holds an exclusive advisory lock in a random owner directory for
its lifetime; pending outputs retain that owner too. Startup inspects only
this container, locks dead owners, and removes marked staging through held
no-follow handles. Cleanup is iterative, capped at 32 levels and 4096 entries
across all owners, and best effort with one stderr diagnostic. Legacy staging
outside this container is left alone because it has no trustworthy owner lock.
The container is refused by MCP reads and writes. Unix container, owner and
staging directories use `0700`; lock, marker and byte files use `0600`.
If private staging is unavailable, reads remain available and writes refuse.

All heavy tool handlers must share `Root::jobs()`: acquire a `JobPermit`
before starting computation, then move it, the request token and an
`Arc<Root>` into the blocking worker. Keep the permit until the worker has
finished publication. One job runs and four wait; the fifth waiter receives
`confinement::Error::Busy`. Cancelled or dropped waiters release capacity;
losing an async request does not release a permit owned by its running worker.
Synchronous engine work has no cooperative cancellation hook: cancelling its
request token does not stop the worker or free its permit. While that cancelled
worker remains alive, queued and newly arriving jobs receive `STALLED` immediately. `BUSY` means only queue saturation; do not retry a
`STALLED` worker in a tight loop.
The gate recovers when the worker exits. If it never exits, the client must
restart the server; timing out a `spawn_blocking` join cannot kill its thread.
The async handler must pass the request token unchanged and move its permit
into the worker. Cancellation before commit still prevents publication.
The module starts no child processes and makes no network calls.

These are filesystem capabilities, not an OS process sandbox. The trusted
root and private staging must not be controlled by an attacker with the
server's own OS credentials. Reads preflight known devices and check the
opened handle again; Unix nonblocking opens prevent raced FIFOs from hanging.
The Windows escape matrix in `tests/mcp/confinement_windows.rs` covers directory
and file reparse points, hard links, namespace/device names, publication races,
and swaps of roots, parents, staging and inputs. Windows may refuse directory
renames while handles are open; those tests assert either refusal or confinement.
The Windows runner must allow `symlink_dir`/`symlink_file` creation. Runtime
verification on Windows and Linux belongs to the layer-8 CI jobs; cross-checking
these tests on macOS is not runtime evidence.

Startup and transport errors returned to the CLI are printed to stderr. The
crate deliberately installs no tracing subscriber: rmcp's tracing events are
silent unless an embedding application installs one. Any such subscriber must
write to stderr, never stdout. `JUBARTE_TIMEOUT` limits bounded CLI tasks and
is ignored by the session-long MCP server.

`resolve_root(&Path) -> Result<PathBuf, Error>` validates and canonicalizes an
existing absolute directory. Resolving the root alone is not a confinement
guarantee; `confinement::Root` supplies the filesystem capability.

rmcp uses only `server` and `transport-io`, with default features disabled.
The unused `macros` feature is deferred until a layer actually needs it.

Run the layer's acceptance tests with:

```sh
NEXTEST_TEST_THREADS=4 cargo nextest run --offline --features mcp --test it_mcp -E 'test(mcp_)'
```

## Document card

`docx_view` takes `path` or `paths` (one to three root-relative paths, mutually
exclusive). Omitting both lists documents. Each shown document contributes the
same markup as `docx_read` to the model-visible text content. The card displays
independent Tracked/Original/Accepted views in up to three columns; Single keeps
the last path, and Swap changes the companion order. It requests fullscreen for
multiple columns and stacks them in narrow hosts.

Opt into PNG content blocks with `pages: [1]` (one to five 1-based pages, applied to
each document, at most five rendered pages total across all documents) and optional `dpi` (1–150, default 96). The renderer uses
`RevisionStyle::Word` directly, writes no files and starts no subprocesses.
Markup across documents is limited to 2 MiB and the serialized result to 8 MiB
(`TOO_LARGE`). Invalid/missing pages return `INVALID_ARGUMENT`. Missing fonts
preserve markup and report `render_error.code: FONT_UNAVAILABLE` for the affected
document, with no PNGs. Omit `pages` for a text-only response.

The app-only `docx_preview` and `docx_image` helpers read each column's projection
and pictures. Pictures carry that column's path, view and source hash.
