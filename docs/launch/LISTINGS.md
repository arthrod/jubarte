<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Marketplace and directory listings

Status: draft only. No listing is submitted, and no manifest is published. Resolve every `[DECIDE]` first.

All entries use the same facts. A valid package is not the same as an accepted listing; acceptance is a separate decision for each market. [S5]

## Shared listing fields

**Name:** jubarte

**Short description:** A self-contained DOCX engine for agents. Compare, edit, validate, and render Word documents with native tracked changes. [S1]

**Long description:** jubarte runs as one `jubarte mcp --root DIR` executable and as a self-contained Agent Skill folder. The stdio server confines paths to an absolute root, writes new output paths, opens no network port, and starts no child processes. Full packages embed fonts. Slim packages leave PDF and PNG rendering to host fonts, while read, edit, compare, and validate still work. [S4] [S5]

**Repository:** `https://github.com/jandira-tech/jubarte` [S1]

**License:** Apache-2.0 [S1]

**Version:** `[DECIDE: launch version]`

**Artifact URL:** `[DECIDE: per-target artifact URLs and checksums]`

**Screenshots:** use the gallery plan in `PRODUCT_HUNT.md`.

**Support:** public issue tracker at `https://github.com/jandira-tech/jubarte/issues` [S1]

---

## stdio MCP server

| Field | Draft |
| --- | --- |
| Artifact | Platform binary invoked directly, with no launcher. [S5] |
| Command | `"$JUBARTE_BINARY" mcp --root "$DOCUMENT_ROOT"` [S5] |
| Transport | stdio; JSON-RPC only on stdout, diagnostics on stderr. [S5] |
| Protocol | 2026-07-28 path plus legacy 2025-11-25 initialize path. [S5] |
| SDK | rmcp 3.12.0. [S5] |
| Limits | Absolute root required; no network, no child processes; bounded queue; one heavy job at a time. [S5] |
| Status | `[DECIDE: publish target and host matrix.]` |

**Listing copy:** One executable that gives an agent read, compare, tracked-change edit, accept/reject, validate, and render tools for DOCX files. Every path stays under an absolute root. [S4] [S5]

---

## Agent Skill folders

| Field | Draft |
| --- | --- |
| Names | `jubarte` for the full package; `[DECIDE: exact slim package name]` |
| Folder | `jubarte/` with `SKILL.md`, references, and `bin/jubarte[.exe]`. [S5] |
| Text | One byte-identical `SKILL.md` and reference set for folder and MCP delivery. [S5] |
| Full | `jubarte-render/embedded-fonts` on by default. [S5] |
| Slim | No embedded fonts; PDF and PNG rendering needs host fonts. [S5] |
| Status | `[DECIDE: which listing accepts a folder plus binary.]` |

**Slim size budget, not a measured size:** executable at or below 15,728,640 bytes; `SKILL.md` at or below 24,576 bytes and under 500 lines; references at or below 262,144 bytes; notices and manifests at or below 131,072 bytes; total at or below 16,146,432 bytes; at most 128 files. [S5]

**Listing copy:** A folder an agent can open when the task is a Word document. It carries the workflow, references, and the binary that performs it. [S14] [S5]

---

## Claude Code plugin + marketplace

| Field | Draft |
| --- | --- |
| Plugin name | `[DECIDE: final plugin id]` |
| Server entry | stdio command pointing at the bundled binary with an absolute `--root`. [S5] |
| Marketplace entry | generated from the same target table as the other packages. [S5] |
| Caveat | The current README installs with `/plugin install jubarte-slim-macos-aarch64 --marketplace jandira-tech/jubarte`, which runs the bundled binary. `[DECIDE: confirm the final install command.]` [S3] [S5] |
| Status | `[DECIDE: marketplace owner and acceptance.]` |

**Listing copy:** Add jubarte as a project MCP server for DOCX review. Keep all agent file access under one root. [S4] [S5]

---

## Claude Desktop `.mcpb`

| Field | Draft |
| --- | --- |
| Bundle | `.mcpb` with `server.type: "binary"`. [S5] |
| Binary | The bundled executable is invoked directly; no launcher. [S5] |
| Card | The built document card is embedded and served at `ui://jubarte/document.html`. [S5] |
| Status | `[DECIDE: bundle name, signature policy, and distribution URL.]` |

**Listing copy:** A desktop MCP bundle for reading and reviewing tracked changes in Word documents, with a paginated document card where the host supports MCP Apps. [S4] [S5]

---

## Gemini CLI

| Field | Draft |
| --- | --- |
| Current command in README | `gemini extensions install "$(pwd)/plugin"` [S3] |
| Launch call | The bundled binary, which the README's `plugin` folder already carries. [S5] |
| Caveat | The repository command and the launch plan differ. `[DECIDE: final Gemini CLI command.] [S3] [S5]` |
| Status | `[DECIDE: extension manifest owner.]` |

**Listing copy:** Use jubarte from Gemini CLI for DOCX compare, edit plans, changes, validation, and rendering. [S3] [S4]

---

## Codex plugin

| Field | Draft |
| --- | --- |
| Current command in README | `codex mcp add jubarte -- "$(pwd)/skill/jubarte/bin/jubarte" mcp --root DIR`, where `DIR` is the absolute documents folder [S3] |
| Launch call | The bundled binary, as the README already shows; read tools carry the MCP read-only hint, so hosts can approve only writes. [S4] [S5] |
| Status | `[DECIDE: plugin manifest owner and final command.] [S3]` |

**Listing copy:** A DOCX tool server for Codex with read-only tools separated from file-writing tools. [S4]

---

## MCP Registry `server.json`

| Field | Draft |
| --- | --- |
| Manifest | `server.json`, generated from the target table. [S5] |
| Package type | `mcpb`. [S5] |
| Binary | Platform executable invoked directly. [S5] |
| Status | `[DECIDE: namespace and submission owner.]` |

**Listing copy:** jubarte MCP server: compare, edit, validate, and render Word documents over stdio with an absolute file root. [S4] [S5]

---

## skills.sh / Agent Skills listings

| Field | Draft |
| --- | --- |
| Artifact | Full and slim skill packages. [S5] |
| Skill name | `jubarte`. [S5] |
| Trigger text | Word document, `.docx`, tracked changes, redline, compare these documents, accept all changes, render to PDF, comment on clause. [S14] |
| Caveat | The existing skill in the repository is named `jubarte-documents`; the launch plan names the new skill `jubarte`. `[DECIDE: migration notes for existing users.] [S14] [S5]` |
| Status | `[DECIDE: listing submission.]` |

**Listing copy:** Give your agent a DOCX workflow it can follow: read, edit as tracked changes, verify, accept or reject, and render. [S14]

---

## Smithery

| Field | Draft |
| --- | --- |
| Package | MCPB. [S5] |
| Install | Bundled binary, no launcher. [S5] |
| Card | Embedded document card included. [S5] |
| Status | `[DECIDE: listing owner and final package URL.]` |

**Listing copy:** Run jubarte as a local stdio MCP server for tracked-change DOCX work. The server keeps file access under a root you choose. [S4] [S5]

---

## OpenAI local-MCP directory

| Field | Draft |
| --- | --- |
| Status | Blocked on partner allow-listing. Do not plan launch availability around it. [S5] |
| Owner action | `[DECIDE: who requests allow-listing and when.]` |
| Listing copy, if accepted | jubarte: a local binary that gives an agent DOCX compare, tracked-change edit, accept/reject, validate, and render tools. [S4] [S5] |

---

## Pre-submission checks

- `[DECIDE]` Generate every manifest from one target table; do not hand-edit per market. [S5]
- `[DECIDE]` Verify checksums for each target and variant.
- `[DECIDE]` Confirm the slim artifact meets every budget before it is called slim. [S5]
- `[DECIDE]` Test that a `uvx` launch is refused in the packaged skill. [S5]
- `[DECIDE]` Test that a font-less slim render fails with a typed `FONT_UNAVAILABLE` before anything is published. [S5]
- `[DECIDE]` Record which listings were accepted, rejected, or left pending; do not treat generated files as accepted listings. [S5]

## Local package evidence

Layer 7 measured macOS arm64 slim at **14,360,646 extracted bytes**, **14,264,672 executable bytes**, with **1,785,786 bytes of total headroom**. These local observations do not establish sizes for other targets or a future tag. Full measured 22,873,718 extracted bytes and is exempt from the byte ceiling; the 512-file limit still applies. [S16]

MCP Registry installation is pending until the owner configures three
repository variables and OIDC publishing: `MCP_REGISTRY_NAMESPACE`,
`MCP_PUBLISHER_VERSION` (the pinned `mcp-publisher` release, as `vX.Y.Z`) and
`MCP_PUBLISHER_SHA256` (that archive's 64-character lowercase SHA-256). With
the namespace unset, the release skips Registry publication with a warning;
with the namespace set and either pin missing or malformed, the Registry job
fails. Direct release downloads work either way.

Set `JUBARTE_BINARY` to the bundled executable and `DOCUMENT_ROOT` to an
existing absolute document directory before running the command.
