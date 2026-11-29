<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# jubarte MCP + Agent Skill marketing kit

Status: draft only. Nothing in this folder is published, posted, submitted, or sent.

This folder contains the launch drafts for the planned `jubarte` MCP server and self-contained Agent Skill. All factual numbers trace to `SOURCES.md`.

| File | Use |
| --- | --- |
| `POSITIONING.md` | Audience, message hierarchy, proof points, honest limits, and reusable copy blocks. |
| `LAUNCH_POST.md` | Main launch draft with legal and developer quickstarts. |
| `SOCIAL.md` | X thread, LinkedIn, Bluesky, and Mastodon drafts. |
| `SHOW_HN.md` | Show HN title options, submission text, and first comment. |
| `REDDIT.md` | Rule notes and drafts for r/ClaudeAI, r/LocalLLaMA, r/legaltech, and r/rust. |
| `PRODUCT_HUNT.md` | Listing fields, gallery plan, and maker comment. |
| `LISTINGS.md` | Draft copy for MCP, skill, plugin, marketplace, registry, and directory listings. |
| `DEMO_SCRIPT.md` | Screen recording script using `examples/adoption/08-accept-reject`. |
| `FAQ.md` | Public questions with source-backed answers and stated blockers. |
| `LAUNCH_CHECKLIST.md` | Owners, gates, and measurable pre-publication checks. |
| `SOURCES.md` | Internal evidence ledger and numeric claim map. |
| `README.md` | This index. |

## Draft rules

- Keep every factual number tied to a source key until the final public copy is approved.
- Keep `[DECIDE]` markers until the choice is resolved.
- Do not use customer names, customer quotes, user counts, invented dates, or named people.
- Do not claim byte-for-byte or page-for-page Word identity.
- Do not describe engine benchmark results as MCP server or skill results.
- Only macOS arm64 has the cited Layer 7 measurement; measure every target again on release. [S16]
- Remove internal `[S#]` keys and `[DECIDE]` markers from public copy only after the checklist passes.

## Known unresolved choices

- Public URLs, artifact names, version, release date, and listing owners.
- Validate the native host commands from docs/adoption/skill.md on actual release installs.
- Coping with the evidence spec discrepancy: the conversion results JSON records 860 documents while the evidence spec describes a 600-item conversion sample. [S6] [S8]
- First publication of the new `jubarte-mcp` crate, which needs a manual short-lived bootstrap.
- OpenAI local-MCP directory allow-listing.
- Skill migration notes: the existing repository skill is `jubarte-documents`; the launch skill is `jubarte`.

## Final state

No external action has been taken. The next step is review and resolution of the `[DECIDE]` items, then the checks in `LAUNCH_CHECKLIST.md`.

## Local package evidence

Layer 7 measured macOS arm64 slim at **14,360,646 extracted bytes**, **14,264,672 executable bytes**, with **1,785,786 bytes of total headroom**. These local observations do not establish sizes for other targets or a future tag. Full measured 22,873,718 extracted bytes and is exempt from the byte ceiling; the 512-file limit still applies. [S16]
