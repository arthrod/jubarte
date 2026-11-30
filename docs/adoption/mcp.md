<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Native MCP server

The `jubarte-mcp` Rust crate is an adapter over the engine libraries. The
facade executable enables it with feature `mcp`; both native skill variants
include it. Start the server with an existing absolute document directory:

```sh
jubarte mcp --root /absolute/documents
```

For Claude Code's marketplace, Claude Desktop MCPB, Gemini CLI extension,
Codex, MCP Registry, Agent Skills folders, Smithery via MCPB and direct stdio,
follow [the installation commands](skill.md). The former Python MCP adapter
has a different tool contract; the table below describes the native server.

Full embeds fonts. Slim uses host fonts for PDF/PNG and can return
`FONT_UNAVAILABLE` without writing output. Run `jubarte doctor --json` or
`docx_doctor` to inspect fonts; read/edit/compare/validate need no host fonts.

## Tools

Inputs below use paths relative to the root; all output paths must be new.
Use `tools/list` for the complete input and output schemas.

| Tool | Principal inputs | Result |
| --- | --- | --- |
| `docx_read` | `file`, optional `view`, `range` | Markdown with IDs and `source_sha256` |
| `docx_edit_plan` | `file`, inline hash-bound `plan`, `out`, optional `dry_run` | Checked plan report and a new redline DOCX; dry run writes nothing |
| `docx_compare` | `original`, `revised`, `out`, optional `author`, `datetime`, `mode` | New tracked DOCX |
| `docx_accept`, `docx_reject` | `file`, `out`, `ids` or `all` | New resolved DOCX |
| `docx_changes` | `file`, optional `author` array | Logical changes with IDs, kinds and authors |
| `docx_comments_list` | `file`, optional `author`, `latest` | Comment records with refs and thread data |
| `docx_comments` | `file`, `action`, `out`, `author`, action-specific fields | Add, reply or resolve in a new DOCX |
| `docx_validate` | `file` | Structured Ring-1 validity findings |
| `docx_convert` | `file`, `out`, `to`, optional `revisions`, `dpi` | PDF, PNG, Markdown or DOCX; PNG `out` names a page stem |
| `docx_diff` | `old`, `new`, optional comparison fields | Paragraph patch |
| `docx_scrub` | `file`, `out`, optional selectors | New DOCX with selected metadata removed |
| `docx_capabilities` | none | Engine capability manifest |
| `docx_doctor` | none | Font mode, missing families/styles and search directories |
| `docx_view` | optional `path` or `paths`, `pages`, `dpi` | Document card or bounded DOCX listing; at most five rendered pages total across all documents per call, otherwise `INVALID_ARGUMENT` |
| `docx_preview` | `path`, optional `view` | Card Markdown, counts and source hash |
| `docx_image` | `path`, `id`, optional `view`, `sha256` | A card image, optionally source-hash guarded |

Read-only tools carry `readOnlyHint`. Results contain `ok`, `code`,
`message`, `data`, `outputs`, `warnings` and `durability_uncertain`; clients
must check these fields rather than infer success from the presence of text.
Three card tools differ on success only: their `structuredContent` is the bare
data object. `docx_view` returns the card data, or `files` and `truncated`
when it lists documents; `docx_preview` returns the card Markdown, counts and
source hash; `docx_image` returns `path` and `id` beside the image. A failure
of any tool, these three included, is the `ok: false` envelope. An edit
plan with a stale source hash publishes nothing.

## Root and publication boundary

`--root` is required and absolute. Handle-relative file access rejects
traversal, absolute tool paths, escaping symlinks, junctions, special files
and aliases. Writes need an explicit new output path and cannot overwrite
existing files. One heavy job runs at a time behind a bounded queue;
cancellation before commit prevents publication. The server opens no network
port, starts no child process, and does not write a font index.

For Word PDF comparisons, explicitly select `revisions: "word"` on
`docx_convert` (CLI `--revisions word`). This copies Word's rendering quirks;
see [Word differences](../WORD_DIFFERENCES.md).

## Protocol, skill and card

rmcp 3.12.0 serves the 2026-07-28 discovery path and the legacy 2025-11-25
initialize path. Stdout carries JSON-RPC; diagnostics go to stderr.
The immutable skill uses `skill://jubarte/SKILL.md` and its references, with
`directoryRead: true`, a 300000 ms TTL, public cache scope and complete results.
The folder and MCP delivery use identical skill bytes.

Hosts with MCP Apps support can render `ui://jubarte/document.html` with
`text/html;profile=mcp-app`. Both variants embed the same compressed card.
Hosts without MCP Apps can still use text results. Local resource/digest and
wire tests do not prove a successful interactive install in each host; those
checks remain part of the tagged release and listing review.

MCP Registry installation is pending until the owner configures three
repository variables and OIDC publishing: `MCP_REGISTRY_NAMESPACE`,
`MCP_PUBLISHER_VERSION` (the pinned `mcp-publisher` release, as `vX.Y.Z`) and
`MCP_PUBLISHER_SHA256` (that archive's 64-character lowercase SHA-256). With
the namespace unset, the release skips Registry publication with a warning;
with the namespace set and either pin missing or malformed, the Registry job
fails. Direct release downloads work either way.
