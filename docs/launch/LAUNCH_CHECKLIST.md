<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Launch checklist

Status: draft only. Do not publish, submit, post, contact anyone, or create listings until every gate passes and every `[DECIDE]` is resolved.

Each gate names an owner and a measurer. `[DECIDE]` means the owner is not assigned or the decision is not made.

## Copy and facts

- [ ] Owner `[DECIDE]` confirms every factual number in this kit matches `SOURCES.md`. Measurer: grep every numeric claim, then read the cited repository file. [S6] [S7] [S8] [S9] [S10] [S13]
- [ ] Owner `[DECIDE]` resolves or removes every `[DECIDE]`. Measurer: `rg '\[DECIDE' .` in this folder returns no unresolved marker in any public copy.
- [ ] Owner `[DECIDE]` removes internal `[S#]` keys from anything posted publicly. Measurer: `rg '\[S[0-9]+\]' .` on the public copies only.
- [ ] Owner `[DECIDE]` confirms no banned hype words from the brief appear in public copy. Measurer: case-insensitive grep for the five listed words across the public copies.
- [ ] Owner `[DECIDE]` confirms no customer names, customer quotes, user counts, invented dates, or named people appear. Measurer: human read-through plus grep for names.
- [ ] Owner `[DECIDE]` confirms every benchmark claim says “engine,” not “MCP server” or “skill.” Measurer: read every paragraph containing a score. [S9]
- [ ] Owner `[DECIDE]` confirms the conversion sample count is stated from the results JSON and the spec discrepancy is handled. Measurer: compare `sample.n` in the results JSON with the evidence spec. [S6] [S8]

## Product and artifact

- [ ] Owner `[DECIDE]` builds full and slim packages from the source checkout for every launch target. Measurer: artifact table with checksums. [S5]
- [ ] Owner `[DECIDE]` measures slim artifacts after extraction and refuses an oversized package. Measurer: executable at or below 15,728,640 bytes; `SKILL.md` at or below 24,576 bytes and under 500 lines; references at or below 262,144 bytes; notices and manifests at or below 131,072 bytes; total at or below 16,146,432 bytes; at most 128 files. [S5]
- [ ] Owner `[DECIDE]` tests that a `uvx` launch is refused in the packaged skill. Measurer: command transcript with exit status. [S5]
- [ ] Owner `[DECIDE]` tests that a font-less slim render fails with typed `FONT_UNAVAILABLE` before publication. Measurer: command transcript with exit status and no output file. [S5]
- [ ] Owner `[DECIDE]` verifies the embedded card digest and the `ui://jubarte/document.html` serving path. Measurer: digest comparison and MCP client screenshot. [S5]
- [ ] Owner `[DECIDE]` tests modern discovery and the legacy initialize path on the wire. Measurer: raw JSON-RPC transcript. [S5]
- [ ] Owner `[DECIDE]` verifies stdout carries JSON-RPC only and diagnostics go to stderr. Measurer: separated stream capture. [S5]
- [ ] Owner `[DECIDE]` verifies root confinement: traversal, absolute paths, escaping symlinks, junctions, special files, and aliases are refused. Measurer: negative test transcript. [S5]
- [ ] Owner `[DECIDE]` verifies writes require a new path and cannot replace an existing file through the server. Measurer: overwrite attempt transcript. [S4] [S5]
- [ ] Owner `[DECIDE]` verifies cancellation before commit prevents publication. Measurer: cancellation test transcript. [S5]
- [ ] Owner `[DECIDE]` confirms the first `jubarte-mcp` crate publication has a manual bootstrap owner. Measurer: recorded owner and token lifetime. [S5]

## Evidence and rendering

- [ ] Owner `[DECIDE]` confirms the release evidence files are present and unedited. Measurer: release checker and file hashes. [S6] [S9]
- [ ] Owner `[DECIDE]` cites the exact sample files used for each score. Measurer: results JSON `sample.csv` and `sample.sha256` fields. [S6] [S7] [S8]
- [ ] Owner `[DECIDE]` confirms every PDF compared with a Word PDF uses `--revisions word`. Measurer: command transcript or scorer configuration. [S15]
- [ ] Owner `[DECIDE]` confirms no inline comment icon is enabled in any public image or demo. Measurer: screenshot review. [S15]
- [ ] Owner `[DECIDE]` keeps the honesty section in the launch post and social drafts. Measurer: read-through of boundaries paragraphs. [S1] [S11] [S12]

## Demo

- [ ] Owner `[DECIDE]` stages the demo inputs under a fresh demo folder following the repository scratch-work policy. Measurer: folder listing. [S15]
- [ ] Owner `[DECIDE]` runs the consulting-letter compare from the repository example and confirms 9 revisions. Measurer: `changes_jubarte.json` line count and example README. [S13]
- [ ] Owner `[DECIDE]` runs accept and reject and confirms no changes in accepted output and exact original text in rejected output. Measurer: `jubarte changes` output and empty text diff. [S13]
- [ ] Owner `[DECIDE]` runs `jubarte validate` on the accepted DOCX. Measurer: command exit status and findings. [S2] [S4]
- [ ] Owner `[DECIDE]` renders with `--revisions word` when a Word PDF is shown or implied. Measurer: command transcript. [S15]
- [ ] Owner `[DECIDE]` reviews the final recording for personal names, personal information, and banned words. Measurer: transcript and captions.

## Listings and communities

- [ ] Owner `[DECIDE]` generates every manifest from one target table. Measurer: manifest diff review. [S5]
- [ ] Owner `[DECIDE]` records checksums for each target and variant. Measurer: checksum table.
- [ ] Owner `[DECIDE]` verifies the rules in a real browser for each community before any post. Measurer: saved URLs and rule screenshots.
- [ ] Owner `[DECIDE]` gets moderator permission before posting to r/ClaudeAI. Measurer: modmail approval.
- [ ] Owner `[DECIDE]` sets the required flair before posting to r/legaltech, and uses only the designated self-promotion venue. Measurer: flair screenshot and thread URL.
- [ ] Owner `[DECIDE]` verifies the current self-promotion rule and submission cadence before an r/rust submission. Measurer: rule screenshot and submission log.
- [ ] Owner `[DECIDE]` records acceptance, rejection, or pending status for every listing. Measurer: status table.
- [ ] Owner `[DECIDE]` does not treat a generated manifest as an accepted listing. Measurer: acceptance records. [S5]
- [ ] Owner `[DECIDE]` confirms no launch availability depends on the OpenAI local-MCP directory. Measurer: launch channel list. [S5]

## Final gate

- [ ] Owner `[DECIDE]` performs one final read-through of all drafts in this folder.
- [ ] Owner `[DECIDE]` confirms nothing was posted, submitted, contacted, or published during drafting. Measurer: absence of thread URLs, listing URLs, sent messages, and release tags.
- [ ] Owner `[DECIDE]` approves the final public copy set and records what was changed from these drafts.
- [ ] Owner `[DECIDE]` publishes only after the final gate passes. Measurer: recorded publish actions.
