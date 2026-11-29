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

This initial layer advertises empty tools and resources, with no prompts.
Document operations, skills and UI resources belong to subsequent layers.
Filesystem confinement is available to those tool handlers through the API below.
The adapter does not depend on `jubarte-cli`.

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
