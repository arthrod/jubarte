<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Sources

Status: draft only. This is the internal evidence ledger for the marketing kit.

Bracketed keys such as `[S4]` point to source files. Remove the keys from public copy, not the facts they support. Repository paths are relative to `/Users/arthrod/temp/T/jubarte-redlines/.scratch/wt-size/`; S5 points to the launch plan at `/Users/arthrod/temp/T/jubarte-redlines/.scratch/skill-plan/PLAN.md`, outside that checkout.

## Evidence keys

| Key | Repository file | Lines or fields used | Facts supported |
| --- | --- | --- | --- |
| S1 | `README.md` | SPDX header; lines 12, 14–16, 45–47, 56, 76, 278, 353–367, 1235 | Product framing; native tracked changes; rendering; not affiliated with Microsoft; Word-faithful caveat; repo and issue URLs; Apache-2.0; current host commands; MCP server summary. |
| S2 | `README.md`; `skills/jubarte-documents/SKILL.md` | README lines 14–16; skill lines 7–18 and 207–208 | Read, edit as tracked changes, clean copy, validation, accept and reject workflow; no pandoc, LibreOffice, or Poppler in the existing skill. |
| S3 | `README.md` | lines 353–367 | Current README commands for Claude Code, Codex, and Gemini CLI, using `uvx` and the repository extension. |
| S4 | `docs/adoption/mcp.md` | lines 19–37, 58–81, 93–115, 212 | MCP tool names and arguments; read-only marking; MCP Apps card behavior; root confinement; new output paths; no overwrite unless allowed; `--root` is the root source. |
| S5 | `../skill-plan/PLAN.md` (outside the checkout) | lines 12–22, 26–33, 37–41 | Server placement; rmcp version; protocol dates; skill name and delivery; card; fonts; slim budgets; security limits; targets; markets; blockers. These are plan decisions and limits, not measured products. |
| S6 | `release_info/README.md` | lines 3–5, 47–61, 85–116, 130–138, 152–154, 171–182, 206–208 | Release evidence rules; Word PDF references; sample definitions; `failures` means documents scored zero; scores apply to exactly the named sample; release checker; evidence wording. |
| S7 | `release_info/results_redline_0.20.0_11-23-26_15-58.json` | `sample.n = 600`; `tools.jubarte`: `n = 600`, `mean = 74.109`, `median = 83.1679`, `exact_100 = 41`, `at_least_90 = 98`, `failures = 3`, `version = "jubarte 0.20.0"`, `candidate_reports = "jubarte 0.19.0+39c574cbc"`; `tools.docxodus`: `n = 543`, `not_run = 57`, `mean = 71.673`, `median = 80.3672`; `comparison`: `comparator = "docxodus"`, `median_delta = 0.0491`, `ci95 = [0.0, 0.3412]`, `wins = 314`, `losses = 202`, `ties = 27` | Exact redline evidence. | Docxodus: `tools.docxodus.n = 543`, mean 71.673; not a like-for-like 600-pair mean.
| S8 | `release_info/results_conversion_0.20.0_11-23-26_15-58.json` | `sample.n = 860`; `tools.jubarte`: `n = 860`, `mean = 78.0156`, `median = 81.7172`, `exact_100 = 1`, `at_least_90 = 191`, `failures = 0`, `version = "jubarte 0.20.0"`, `candidate_reports = "jubarte 0.19.0+39c574cbc"`; `tools.soffice`: `n = 860`, `mean = 58.0667`, `median = 55.3892`; `comparison`: `comparator = "soffice"`, `median_delta = 18.5389`, `ci95 = [17.1931, 20.0948]`, `wins = 792`, `losses = 68`, `ties = 0` | Exact conversion evidence. The scored count is 860 in this file even though the evidence spec describes a 600-item conversion sample. |
| S9 | `release_info/README.md`; `release_info/results_redline_0.20.0_11-23-26_15-58.json`; `release_info/results_conversion_0.20.0_11-23-26_15-58.json` | Evidence rules lines 107–116 and 206–208; both results JSON `release`, `generated`, and sample fields | Scope of all benchmark claims: engine release evidence, not MCP server or skill evidence. |
| S10 | `docs/adoption/README.md`; `docs/adoption/install-matrix.md` | README lines 11–16; install matrix lines 15, 20, 29 | Install-size claim: jubarte 0.11.2 release binary added 36 MB to a fresh Ubuntu 24.04 container, with a 14 MB download, measured on 2026-10-04. This is not the new skill package. |
| S11 | `docs/WORD_DIFFERENCES.md` | lines 29, 36–51, 119–134, 538–543 | Word parity rule; pre-existing tracked changes; `accept(redline) ≡ B` and `reject(redline) ≡ A`; Word-mode cases that hide a revision or a comment; cases where Word's result is worse. |
| S12 | `KNOWN_ISSUES.md` | lines 16, 35–51, 59–90, 95–126 | Open issues: mismatched tables, square-wrapped float layout, and CJK text in WebAssembly PDFs without an embedded font. |
| S13 | `examples/adoption/08-accept-reject/README.md`; `examples/adoption/08-accept-reject/changes_jubarte.json` | README lines 13–24, 56–65, 69–93; changes JSON records | Consulting-letter example: compare records 9 revisions; accepted files have no surviving changes; reject returns the original text exactly. |
| S14 | `skills/jubarte-documents/SKILL.md` | lines 2–3, 7–18, 207–208, 490, 522 | Existing skill name, trigger wording, tracked-change edit flow, and agent-facing guardrails. |
| S15 | `AGENTS.md` | Release evidence, Word PDF comparison, and scratch-work sections | A jubarte failure scores zero; Word PDFs are references; compare jubarte PDFs with Word PDFs using `--revisions word`; no inline comment icon; scratch work stays under `.scratch/`; fidelity gates precede speed claims. |

## Numeric claim map

| Claim | Key |
| --- | --- |
| `jubarte mcp --root DIR`; one executable; absolute root; no network; no child processes | S5 |
| rmcp 3.12.0; MCP protocol 2026-07-28 and legacy 2025-11-25 | S5 |
| Slim budgets: 15,728,640; 24,576; 500 lines; 262,144; 131,072; 16,146,432; 16,777,216; 128 files | S5 |
| Release sample and scores: 600 pairs, 74.109, 71.673, 3 failures | S7 |
| Conversion sample and scores: 860 documents, 78.0156, 58.0667, 0 failures | S8 |
| Consulting-letter example: 9 revisions | S13 |
| Install-size comparison: 36 MB, 14 MB, 0.11.2, 2026-10-04 | S10 |
| Apache-2.0; not affiliated with Microsoft; Word-faithful caveat | S1 |

## Editorial numbers

The brief specifies a 90-second screen recording, a six-post X thread, and named deliverables. Timecodes, numbered lists, and post numbers in this kit are production structure, not factual claims about jubarte. They are not cited to repository evidence.

## Layer 7 measured artifact evidence (S16)

Source: [packaging/README.md](../../packaging/README.md), "Observed macOS arm64
measurements for 0.20.0". Original local evidence is retained in
`.scratch/skill-plan/runs/L7-report.md` and `L7-fix-report.md` in the maintainer
checkout. The checked package contained 9 files. Slim: 14,360,646 extracted
bytes, 14,264,672 executable bytes, 1,785,786 bytes remaining against the
16,146,432-byte total budget. Full: 22,873,718 extracted bytes, 22,777,744
executable bytes. Full is exempt from the byte ceiling (#270), retaining the
512-file limit. These are local measurements, not all-target release evidence.

S3 above is a historical snapshot of the Python adapter instructions. The
native commands now live in [docs/adoption/skill.md](../adoption/skill.md).
S4's historical Python tool arguments also differ from the native adapter;
use [docs/adoption/mcp.md](../adoption/mcp.md) when resolving public copy.
Unresolved draft tool-name and migration decisions must be reviewed before
publication; this kit remains draft only.
