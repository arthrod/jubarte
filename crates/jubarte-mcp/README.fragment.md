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
Document operations, filesystem confinement, skills and UI resources belong
to subsequent layers. The adapter does not depend on `jubarte-cli`.

Startup and transport errors returned to the CLI are printed to stderr. The
crate deliberately installs no tracing subscriber: rmcp's tracing events are
silent unless an embedding application installs one. Any such subscriber must
write to stderr, never stdout. `JUBARTE_TIMEOUT` limits bounded CLI tasks and
is ignored by the session-long MCP server.

`resolve_root(&Path) -> Result<PathBuf, Error>` validates and canonicalizes an
existing absolute directory. Filesystem confinement is a later layer; resolving
the root alone is not a confinement guarantee.

rmcp uses only `server` and `transport-io`, with default features disabled.
The unused `macros` feature is deferred until a layer actually needs it.

Run the layer's acceptance tests with:

```sh
NEXTEST_TEST_THREADS=4 cargo nextest run --offline --features mcp --test it_mcp -E 'test(mcp_protocol)'
```
