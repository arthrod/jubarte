<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->
<!-- mcp-name: io.github.jandira-tech/jubarte -->
# jubarte-mcp

An MCP server for Word documents. It reads, edits, compares, validates and
renders `.docx` files with [Jubarte](https://github.com/jandira-tech/jubarte)'s
Word-faithful engine, and every edit comes back as a clean copy plus a
tracked-changes redline that opens in Microsoft Word.

```sh
uvx jubarte-mcp --root ~/Documents/contracts
```

`--root` is the one folder the server may read and write (the current
directory when omitted). Nothing else is installed: this package depends on
`jubarte-docx[mcp]`, the engine with its MCP server, at the same version.

## Add it to a client

Claude Code:

```sh
claude mcp add jubarte -- uvx jubarte-mcp --root "$PWD"
```

Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.jubarte]
command = "uvx"
args = ["jubarte-mcp", "--root", "/path/to/documents"]
```

Gemini CLI:

```sh
gemini extensions install https://github.com/jandira-tech/jubarte
```

Claude Desktop, Cursor, VS Code and any client that takes a JSON server
entry:

```json
{
  "mcpServers": {
    "jubarte": {
      "command": "uvx",
      "args": ["jubarte-mcp", "--root", "/path/to/documents"]
    }
  }
}
```

Claude Desktop users can also install the signed `.mcpb` bundle for their
platform from the [releases](https://github.com/jandira-tech/jubarte/releases):
it carries the native engine and needs no Python.

## Tools

`docx_text` (the agent view: Markdown with paragraph ids, revisions and
comments), `docx_edit` (a JSON plan of anchored edits, written as a clean
copy and a Word redline), `docx_compare` (two documents into a
tracked-changes redline), `docx_render` (PNG pages), `docx_changes`,
`docx_accept`, `docx_reject`, `docx_inspect`, `docx_validate`,
`docx_comments`, `docx_audit`, `docx_capabilities` and `docx_view` (an MCP
App card in hosts that draw them).

Apache-2.0. Jandira Technologies, LLC.
