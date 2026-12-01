<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Install the native Jubarte skill and MCP server

Use a **tagged release that contains the skill assets**. These instructions
are the distribution contract; a source checkout has no bundled executable,
and a generated manifest is not evidence of an accepted public listing.
Set `VERSION` to that release's version, without `v`, and choose your target:

| Target | OS / CPU |
| --- | --- |
| `macos-aarch64` | macOS Apple silicon |
| `macos-x86_64` | macOS Intel |
| `linux-musl-x86_64` | Linux x86_64, static musl |
| `linux-musl-aarch64` | Linux arm64, static musl |
| `windows-x86_64` | Windows x86_64 (`jubarte.exe`) |

Full embeds fonts and includes self-update. Slim omits both; it needs host
fonts for PDF/PNG. Reading, editing, comparing and validating work without
fonts. Run `jubarte doctor --json` to inspect font availability. A render
without an available face returns `FONT_UNAVAILABLE` before publishing output.
Full can exceed 16 MiB; hosts with a 16 MiB skill limit need slim.
Both variants contain the same skill text and MCP Apps card.

**0.21.0 ships full only.** Slim met its byte budget on macOS arm64 alone in
the 0.21.0 build (the other four targets came out between 15.9 and 23.4 MB),
so its assets are held back until it fits on every target
([#335](https://github.com/arthrod/jubarte/issues/335)). The commands below
take `VARIANT=slim` once a release carries it.

## Download and verify

The examples use full on Apple silicon; change `TARGET` and `VARIANT` to
match your machine. Shell snippets use a POSIX shell; Windows users can use
Git Bash and substitute `jubarte.exe` for `jubarte`.

```sh
VERSION=0.21.0 # replace with a tagged release containing these assets
TARGET=macos-aarch64
VARIANT=full
PLATFORM=$(printf %s "$TARGET" | tr '-' '.') # asset names avoid updater tokens
REPO=jandira-tech/jubarte
SUFFIX=
if [ "$VARIANT" = slim ]; then SUFFIX=-slim; fi
set -eu # stop at the first failed download, check or extraction
mkdir -p jubarte-download
cd jubarte-download
gh release download "v$VERSION" --repo "$REPO" \
  --pattern "jubarte-skill$SUFFIX-$VERSION-$PLATFORM.zip" \
  --pattern "jubarte-plugin-$VARIANT-$VERSION-$PLATFORM.zip" \
  --pattern "jubarte-$VARIANT-$VERSION-$PLATFORM.mcpb" \
  --pattern marketplace.json --pattern SHA256SUMS.txt
for file in *.zip *.mcpb; do
  gh attestation verify "$file" --repo "$REPO" || exit 1
done
unzip "jubarte-skill$SUFFIX-$VERSION-$PLATFORM.zip" -d skill
unzip "jubarte-plugin-$VARIANT-$VERSION-$PLATFORM.zip" -d plugin
chmod +x skill/jubarte/bin/jubarte plugin/skills/jubarte/bin/jubarte
```

CLI archives use zipsign once release signing is configured. Skill ZIPs, plugin
ZIPs and MCPBs use `gh attestation verify` as above; they are not zipsigned.
See [signature verification](../SELF_UPDATE.md#skill-and-plugin-provenance).

The source `server.json` has placeholder hashes; use the release's filled
records, not the raw file from the source branch. The source marketplace
(`.claude-plugin/marketplace.json`) is pinned after each release to that
release's archives and their real digests, the ones `SHA256SUMS.txt` lists.
Layer 7 measured macOS arm64 slim at **14,360,646 extracted bytes**,
**14,264,672 executable bytes**, and **1,785,786 bytes of total headroom**.
These are local measurements, not promises for every target or future tag;
see [packaging evidence](../../packaging/README.md) and release `sizes.json`.

## Claude Code plugin marketplace

In Claude Code 2.1.275 or later, install the default slim plugin for macOS arm64
in one step. The command reads the repository's marketplace, which names the
latest release and its archive digests:

```text
/plugin install jubarte-slim-macos-aarch64 --marketplace jandira-tech/jubarte
```

For older Claude Code, use the two-step form with the released marketplace,
whose archive hashes match its release:

```sh
claude plugin marketplace add "https://github.com/jandira-tech/jubarte/releases/download/v$VERSION/marketplace.json"
claude plugin install jubarte-slim-macos-aarch64@jubarte
```

Select the plugin name matching your target and variant (target underscores
become hyphens in plugin names). Choose an existing absolute Document folder
when prompted; change it with `/plugin manage`. The plugin carries the skill
and launches its bundled MCP server.

## Claude Desktop and Smithery via MCPB

On macOS, open the selected bundle in Claude Desktop:

```sh
open "jubarte-$VARIANT-$VERSION-$PLATFORM.mcpb"
```

On Windows, double-click the `.mcpb` or select it through Claude Desktop's
extension installation UI. Set the required Document folder. MCPB declares
OS compatibility; the filename is how you select the matching CPU.

For **Smithery**, supply this same release MCPB through its MCPB upload/import
flow. Download it with the `gh release download` command above. A Smithery
listing and its eventual install command depend on acceptance; no listing
ID or fictional Smithery CLI command is advertised here.

## Gemini CLI extension

Install the extracted wrapper, which includes `gemini-extension.json` and
`GEMINI.md` alongside the binary:

```sh
gemini extensions install "$(pwd)/plugin"
```

The MCP root is Gemini's `${workspacePath}`. Do not install the repository
URL as a binary extension: the checkout does not contain the executable.

## Codex and Agent Skills folders

Register the extracted binary with an existing absolute document folder:

```sh
codex mcp add jubarte -- "$(pwd)/skill/jubarte/bin/jubarte" mcp --root /absolute/documents
```

For Codex skill discovery, copy the entire folder (including the executable)
into a project's Agent Skills directory:

```sh
mkdir -p /absolute/project/.agents/skills
cp -R skill/jubarte /absolute/project/.agents/skills/
```

For other Agent Skills hosts, copy `skill/jubarte/` to their documented skill
directory. The wrapper also contains `.codex-plugin/plugin.json` for hosts
that support that plugin loader; it advertises skill loading only. Configure
MCP explicitly with the command above. skills.sh / agentskills directory
submission is separate from this local folder installation, and is not a
prerequisite for using it. Do not use a source-only listing to obtain a native
binary that is absent from the repository.

## MCP Registry and direct stdio

The release attaches ten `server-VARIANT-PLATFORM.json` records and a default
`server.json` for full macOS arm64. Each record's MCPB URL and `fileSha256`
refer to the exact uploaded bundle. A Registry-aware client can discover the
appropriate `io.github.jandira-tech/jubarte-VARIANT-TARGET` record once it is
published (target underscores become hyphens). Registry acceptance is a
release-time check. Registry installation is pending until the owner configures
`MCP_REGISTRY_NAMESPACE`, `MCP_PUBLISHER_VERSION` (`vX.Y.Z`),
`MCP_PUBLISHER_SHA256` (64 lowercase hex) and OIDC publishing. With the
namespace unset the release skips Registry publication with a warning; with it
set and a pin missing, the Registry job fails. Direct downloads still work.
To obtain the record directly:

```sh
gh release download "v$VERSION" --repo "$REPO" \
  --pattern "server-$VARIANT-$PLATFORM.json"
```

Install its referenced MCPB through an MCPB-capable client, or configure any
stdio client directly:

```sh
/absolute/path/to/skill/jubarte/bin/jubarte mcp --root /absolute/documents
claude mcp add --transport stdio jubarte --scope project -- \
  /absolute/path/to/skill/jubarte/bin/jubarte mcp --root /absolute/documents
```

Stdout is JSON-RPC only. No service listens on a port. See [the MCP contract](mcp.md)
for the root boundary, write behavior, tools, and protocol versions.
