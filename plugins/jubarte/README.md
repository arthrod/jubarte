<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->
# Jubarte for Claude

An MCP server for Word documents. It reads, edits, compares, validates and
renders `.docx` files with Jubarte's Word-faithful engine; every edit comes
back as a clean copy plus a tracked-changes redline that opens in Word.

Install: `/plugin install jubarte --marketplace jandira-tech/jubarte`.
Claude asks for the one folder Jubarte may read and write. The server runs
through [uv](https://docs.astral.sh/uv/): `uvx --from jubarte-docx[mcp]==0.21.0 jubarte-mcp`.

Tools: `docx_text`, `docx_edit`, `docx_compare`, `docx_render`,
`docx_changes`, `docx_accept`, `docx_reject`, `docx_inspect`,
`docx_validate`, `docx_comments`, `docx_audit`, `docx_capabilities` and
`docx_view` (a document card in hosts that draw MCP Apps). The jubarte
skill comes with the server.

Source, documentation and the native per-platform bundles:
https://github.com/jandira-tech/jubarte. Apache-2.0, Jandira Technologies, LLC.
