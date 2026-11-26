# jubarte-redlines: inspection of the units not yet mapped

- **Commit:** `2b186993b` (branch `view/list-indents`), version `0.20.0`.
- **Date:** 2026-11-25.
- **Already covered in the earlier XML review, so not repeated here:**
  - `jubarte-dom` `xmllinq/parse.rs`
  - `jubarte-opc` `admission.rs`
  - the fuzz targets

  Those findings are carried into the plan: the `validate_xml` vs `parse_xdocument` differential, the missing XML 1.0 Char/Name checks, `--` in comments, unbound prefixes being dropped, and fuzzing that only checks for crashes.
- **Covered here:** every other unit:

  | Unit | Paths |
  |---|---|
  | redlines comparer | core: LCS, produce, cross-para; finalize |
  | render | layout and PDF |
  | edit | |
  | doc | |
  | markdown | including the `.doc` reader |
  | opc and dom | the rest of each |
  | CLI and facade | `src/bin`, `crates/jubarte-cli` |
  | bindings | python, wasm, inproc, mcp-ui |
  | CI / release | workflows, deny, coverage gate |

## How this was produced

1. **Other-corpus review.** One reviewer per unit, each working from a shared brief (`BRIEF.md`): read-only, every finding needs a failure scenario and an independent measurer. Reports are in this folder, one file per unit.

   | Report | Reviewer |
   |---|---|
   | `cli-facade.md`, `edit.md`, `render-layout.md` | codex |
   | `render-pdf.md` | codex (rerun) |
   | `redlines-core.md` | codex (rerun) |
   | `redlines-core-glm.md` | GLM, a second opinion on the same unit |
   | `opc-dom.md`, `bindings-ci.md` | GLM |
   | `markdown.md`, `doc.md`, `redlines-finalize.md` | MiniMax |

2. **My own reproduction.** I rebuilt the release binary at this commit (`jubarte 0.20.0+2b186993b`) and reran the cheap measurers. Probe inputs are in `verify/`, `../word-probe/`, `../edit-probe/` and the reviewers' `probe*` folders.

3. **Status labels used below:**

   | Label | Meaning |
   |---|---|
   | **MINE** | I reproduced it myself with the release CLI or a probe crate. |
   | **REV** | The reviewer reproduced it, or traced it end to end; I did not rerun it. |
   | **PLAUS** | Traced in part; the reachability or the impact still needs proof. |
   | **REFUTED** | I ran it and it does not happen as claimed. |

4. **Not done: the Word open check.** You declined computer-use access to Word, so no output was opened in Microsoft Word. Every "Word" impact below is inferred from one of three things:
   - the OOXML spec;
   - `xmllint`;
   - the repo's own `validate` rules, which encode known Word failures (for example `#1669`).

   **The "Word valid" check under your definition (open the file in Word with no warning) is still yours to run.** Each such row in the plan says so.

## Severity scale

| Sev | Meaning |
|---|---|
| **S1** | Ships a file that is not Word valid, silently loses or alters content in a legal document, or compromises the release/update chain. |
| **S2** | A small hostile input crashes or exhausts the process: a panic, an abort, more than 1 GB, or more than 10 s. A refusal is fine; this is not. |
| **S3** | Wrong but recoverable behavior: rendering fidelity, misleading API, wrong line numbers, protocol inconsistency. |
| **S4** | Hygiene: dead public surface, stale docs, gaps in quality gates that do not themselves ship a defect. |

---

## 1. Ranked summary

### S1: Word validity, silent data loss, supply chain

| ID | Unit | Location | Finding | Status |
|---|---|---|---|---|
| WV1 | redlines + doc | output serializer; `jubarte-doc/src/validate.rs` | A revised doc containing U+0001 or U+FFFF is redlined with the raw character in `document.xml`. `xmllint`: "PCDATA invalid Char value 1". **`jubarte validate` reports "no findings."** | **MINE** |
| WV2 | markdown | `markdown/write.rs:3311`, `:3396-3401`, `end_row` `:2762`, `:3353-3361` | Markdown→docx revises a table cell's final paragraph mark while the row carries no revision (mixed row). The repo's own rule `CELL_FINAL_MARK_REVISION` (error, `#1669`: "Accept All or Reject All never returns") fires on `convert`'s own output, and `convert` still prints SUCCESS. | **MINE** (`verify/cell.md`; `validate` exit 2) |
| WV3 | dom | `xmllinq/serialize.rs:721`, `:836` | Comments are serialized verbatim, so `<!--a--b-->` from a part is written back as invalid XML. | REV (opc-dom F3); same root cause as the earlier XML review |
| DL1 | redlines | `comparer/mod.rs:375` | Every redline drops unchanged `w:sectPr` children; only `pgSz` and `pgMar` survive. Lost: `footnotePr`, `lnNumType`, `vAlign`, and others. | **MINE** |
| DL2 | edit | `markdown/patch.rs:221` | Markdown apply (strict mode) uses accepted-view indices against the original document. Example: `"A\n\nC"` against `[deleted-para, A, B]` gives `[C, B]`. | **MINE** |
| DL3 | edit | `markdown/patch.rs:726-730` | Empty table cells are dropped before alignment, so edits land in the wrong cell. Example: `\|   \| A \|` against `A\|B` gives `[A, ""]`. | **MINE** |
| DL4 | edit | `markdown/patch.rs:588`, `:697-703` | An insertion into a blank document returns Ok and inserts nothing. | **MINE** |
| DL5 | opc | `opc/archive.rs:708` `declared_records`; `admission.rs:572` | The duplicate-part refusal is bypassed by a fake EOCD in the zip comment. `jubarte read` then silently shows the second copy of `word/document.xml`. | **MINE** |
| DL6 | cli | `src/bin/jubarte.rs:3321`, `:437` | `compare a.docx b.docx -o a.docx --force` overwrites the input `a.docx`. Without `--force` it is refused with `OUTPUT_EXISTS`. | **MINE** |
| DL7 | edit | `edit/whole.rs:91-123` | Whole-replacement cleanup deletes every bookmark whose name starts with `_jubarte_whole_`, including ones the user owns. | REV |
| DL8 | dom | `ids.rs:453-470` | A story part named `p<digits>` prints the same id as body paragraph N. `-p p12` then edits the wrong paragraph, and `expect.rs:966` overwrites a HashMap entry. | REV (probe `ids`) |
| DL9 | redlines | `produce.rs:252` | With `case_insensitive` (Rust API only; no CLI flag), comparing `ﬃ` with `FFI` truncates revised text: the zip drops the longer side. Flagged independently by codex and glm. | REV ×2 |
| DL10 | edit | `edit/v2_apply.rs:255-256` | V2 reuses revision ids freed by settlement inside the same transaction. | REV |
| DL11 | cli | `src/bin/jubarte.rs:2117`, `:1967` | `--in-place` checks the symlink target at staging time but commits to the old target, which is a TOCTOU window. | REV (needs the publication test hook) |
| DL12 | markdown | `legacy_doc.rs:612`, `:1775` | `.doc`→markdown `trim()`s paragraphs: leading/trailing spaces and a trailing manual line break are lost. | REV |
| DL13 | markdown | `write.rs:846-870`, `:742-825` | The writer's table detection (`row_columns`) disagrees with pulldown-cmark on escaped pipes, so a Markdown paragraph is written as a table with changed text. | REV |
| SC1 | cli | `crates/jubarte-cli/src/update.rs:50-54`, `:301`; `zipsign.rs` | Self-update never checks a signature: `RELEASE_KEYS = &[]` and `FIRST_SIGNED_RELEASE = None`. The only integrity check is SHA256SUMS from the same release, so anyone who can swap the asset can swap the sum. No release has been signed either: `ZIPSIGN_PRIVATE_KEY` is not set anywhere (corrected 2026-11-25; see SECURITY_MIN_PLAN.md C1). | **MINE** (read) |
| SC2 | CI | `ci.yml` (all jobs), `release.yml:480-483`, `:529-532` | **LATENT (corrected 2026-11-25, SECURITY_MIN_PLAN.md C2):** jandira-tech sets `LINUX_RUNNER=ubuntu-latest` and has no self-hosted runner; the risk is the 27 `|| 'self-hosted'` fallbacks a fork or a deleted variable falls back to. As first written: the repo is public. PR CI and the `publish-crates` / `publish-pypi` jobs run on the same persistent `self-hosted` runner, so a fork PR can persist on the box that later holds registry credentials. | **MINE** (read) |
| SC3 | CI | `release.yml` "Sign archives" step | `ZIPSIGN_PRIVATE_KEY` is in the env of the same step that runs `cargo install zipsign`. Every dependency build script of zipsign can read the private key. | **MINE** (read) |
| SC4 | CI | `release.yml:109-110`, `:123`, `:138-139`, `:283` | Release binaries are built in `rust:1-alpine` and `manylinux_2_28_*` pinned by tag, not by digest. A moved tag gives a trojaned binary that is then *signed*. | **MINE** (read) |
| FIN1, FIN5 | redlines | `comparer/comments.rs` | `compare` silently drops comments that are anchored in footnotes or headers (FIN1), or whose part is not named `comments.xml` (FIN5). See §6. | **MINE** |

### S2: hostile input crashes or exhausts the process

| ID | Unit | Location | Input | Result | Status |
|---|---|---|---|---|---|
| D1 | redlines | `produce.rs:2152` | `gridSpan=18446744073709551615` | `compare` panics (capacity overflow), exit 101 | **MINE** |
| D2 | render | `convert/table.rs:665` | `gridSpan=2000000000` | `convert` runs more than 30 s and reaches 1.67 GB | **MINE** |
| D3 | render | `convert/layout.rs:3752` | tab `pos=2000000000` with `leader="dot"` | more than 30 s, 1.35 GB (without a leader it is fine) | **MINE** |
| D4 | render | `convert/lists.rs:88` | `ilvl=4000000000` | more than 30 s of CPU spin (`(0..ilvl).rev()`) | **MINE** |
| D5 | render | `convert/wrap.rs:1022` | one paragraph of 5k / 10k / 20k words | 0.63 / 2.08 / 6.81 s, which is quadratic | **MINE** |
| D6 | redlines | `lcs/correlated_hashes.rs:155-199`, `lcs/common_run.rs:261-283` | repeated paragraphs, 400 / 800 / 1600 | 0.2 / 1.1 / 7.4 s, which is cubic. glm measured 144 s at 10k duplicates on a debug build. | **MINE** + REV ×2 |
| D7 | markdown | `legacy_doc.rs:1414-1481` (FKP expansion) | 6.5 MB `.doc` | **2.13 GB RSS**, 14.5 s. Extrapolates to about 25 GB at the 64 MiB input cap. `jubarte read x.doc` pays the same cost just to print a hint. | **MINE** |
| D8 | markdown | `legacy_doc.rs:1136-1213` (Prc re-scan) | 4.9 MB `.doc` | 6.2 s of CPU; about 60 s at the cap | **MINE** |
| D9 | render | `convert/font_table.rs:224` | N font aliases of one embedded font | N copies retained, so 256 aliases is about 4 GiB | REV |
| D10 | render | `convert/pdf.rs:1442` | format-12 cmap group 0..0xFFFFFFFF | 4.29 billion callback visits from 28 bytes | REV |
| D11 | render | `convert/pdf.rs:1470` | 8,190 BMP aliases to one glyph | the format-4 length overflows `u16`: a panic in debug, a malformed `/FontFile2` in release | REV |
| D12 | render | `convert/metafile.rs:609` | WMF `EXTTEXTOUT` with count 65535 | reads past the record boundary: allocation amplified about 10,000 times | REV |
| D13 | render | `convert/altchunk.rs:490` | HTML altChunk with a large `colspan` | uncontrolled XML expansion, in the tens of GB | REV |
| D14 | redlines | `cross_para.rs:1996-2008` (`char_weighted_lcs`) | compound tokens | an uncapped `(n+1)×(m+1)` DP table that bypasses `LCS_CELL_CAP` | REV ×2 |
| D15 | cli | `src/bin/jubarte.rs:897` | `--pages 1-18446744073709551615` | expands into a `Vec` before any document is read | REV |
| D16 | edit | `edit/sections.rs:246`, `:252`; `notes.rs:108`; `whole.rs:72`; `structural.rs:84` | i64/u64 extremes in `pgMar`, `gutter`, footnote id, bookmark id | `abs()` or `+1` overflows: a panic with overflow checks; a silent wrap in release (`lto="thin"` and no `overflow-checks`) | REV |
| D17 | opc | `numbering.rs:104` | `abstractNumId=i64::MAX` | the `+1` overflows | REV |
| D18 | opc | `opc/mod.rs:1226` `remove_untargeted_part` | many parts | quadratic and recursive | PLAUS |
| D19 | edit | `edit/locating.rs:255-260` | V1 anchor search | attacker-controlled quadratic work | REV |
| D20 | edit | `markdown/unified.rs:1474-1488` | a long unified patch | quadratic rewrap | REV |
| D21 | wasm | `jubarte-wasm/.cargo/config.toml:13-16`; `src/lib.rs:137-160` | a real corpus diff | the default budget is above the wasm32 4 GiB ceiling, and an OOM is an uncatchable trap (measured peak 11.6 GiB) | REV/PLAUS |
| D22 | render | `convert/styles.rs:1973` | finite but extreme margins × run scale | `inf`/`NaN` reaches PDF operators | REV |
| D23 | render | `convert/shape_paint.rs:714` | a truncated 12-byte JPEG | an invalid image XObject is emitted | REV |
| FIN2–4, FIN6, FIN12 | redlines / cli | `revision_processor.rs`, `comparer/comments.rs` | `accept`/`reject` panic on legal shapes (a cell without `tcPr`, `gridCol w:w="12pt"`). Integer wraps write negative `gridSpan` and comment ids. `accept` reaches 9.6 GB while building its own confirmation view. See §6. | see §6 | **MINE** |

### S3: wrong but recoverable

| ID | Unit | Location | Finding | Status |
|---|---|---|---|---|
| F1 | render | `convert/layout.rs:7893` | Repeated table headers are added after the row has already used the space, so continuation rows overflow the bottom margin. | REV |
| F2 | render | `convert/wrap.rs:1182` | Character wrapping measures without tracking but paints with it, so text overflows or is clipped. | REV |
| F3 | render | `convert/styles.rs:2067` | Five custom columns silently become four, and a test blesses the truncation. | REV |
| F4 | render | `convert/pdf.rs:466` | OS/2 `fsType` (no-subsetting / bitmap-only) is ignored, which is a font-licensing exposure. | REV |
| F5 | render | `convert/pdf.rs:1699` | ToUnicode maps one glyph to one codepoint, so U+F001 and U+FB01 (same glyph) extract as the same text. | REV |
| F6 | render | `convert/metafile.rs:1000` | An EMF null brush paints white and erases what is underneath. The WMF path handles it correctly. | REV |
| F7 | edit | `markdown/unified.rs:234-260` | Unified-patch hunk line numbers are wrong when text repeats. | REV |
| F8 | redlines | `document_comparer/mod.rs:432` | The Rust API accepts `date="not-a-date"`, which puts a schema-invalid `w:date` in the output (S1 for API callers). | REV |
| F9 | redlines | `produce.rs:37-41`, `:1174`, `:2243-2246` | `w:moveFrom` runs carry `w:t`, while the crate's own test doc claims `w:delText` (citing §17.3.3.7) and says moves are off by default. The doc and the code contradict each other; which one Word wants is an open question. | PLAUS (glm) |
| F10 | redlines | `produce.rs:124` / `comparer/mod.rs:93` | The public `compare_bodies` path silently discards non-text content and uses the old O(n·m·min) atom LCS with O(n)-deep recursion. It is dead in production but still `pub`. | REV ×2 |
| F11 | cli | `update.rs:617`, `:659` | Self-update's duplicate and inflation checks normalize member names differently from extraction, so a decoy member passes the gate. | REV |
| F12 | cli | `update.rs:306`, `:419` | The update size cap is enforced after the download, and `SHA256SUMS.txt` has no size bound. | REV |
| F13 | cli | `edit_template.rs:385` | A leading `-q` changes the template usage-error protocol and exit status. | REV |
| F14 | wasm | `jubarte-wasm/src/lib.rs:106-119`, `:326-330` | Two error shapes come from one function; the repo's own `cli/bin/jubarte-redlines.mjs:457` parses only one. | REV |
| F15 | opc | `opc/mod.rs:530`, `:1014` | Library-only: `PartFs::open` accepts `../` and absolute part names that `admit` refuses, and writes them back. | REV |
| F16 | opc | `opc/archive.rs:505-700` | The local header's `0x7075` Unicode Path extra field is not compared, so the anti-cloaking check is incomplete. | PLAUS |

### S4: hygiene and quality gates

| ID | Location | Finding | Status |
|---|---|---|---|
| Q1 | `jubarte-mcp-ui/package.json`; `.github/workflows/*` | The mcp-ui vitest suite (26 files) never runs in CI. The tracked 3.1 MB build artifact shipped in the wheel is never rebuilt or checked. | **MINE** (grep) |
| Q2 | `jubarte-python/src/lib.rs:1868-2010`; `ci.yml:455-500` | The python crate's Rust unit tests never run, and as configured they cannot link. | REV/PLAUS |
| Q3 | `scripts/coverage_gate.py:53-65` vs `codecov.yml:50-56` | The coverage-floor denominator includes about 40 % test code that Codecov excludes, so the floor is weaker than it reads. | REV |
| Q4 | `scripts/security-check.sh:10-12`; `deny.toml:57-75` | cargo-deny license and source policy never runs on the shipped binding graphs, and name-only `skip`s disable the duplicate ban for 9 crates. | REV |
| Q5 | `Cargo.toml:14-17`; `ci.yml:206-207`, `:278` | The binding workspaces are outside the root workspace: no coverage floor, and their `redlines`/`pdf` feature builds are untested. | REV |
| Q6 | `jubarte-rust-inproc/src/main.rs:73-88` | The bench worker's protocol mis-splits paths that contain spaces. | REV |
| Q7 | opc `settings.rs:255` `set_child`; `numbering.rs:467` `cycle_cjk`; redlines `produce.rs:719` `assemble_ancestor_unids` | Public API functions panic on: an unknown element name, an empty slice (division by zero), and a Dom without pre-assigned Unids. | REV |
| Q8 | `lcs/lcs_algorithm.rs:465`; `lcs/step_h.rs:388` | `std::env::var` is called in hot loops, taking the global env lock. `paragraph_window.rs:471` already shows the `OnceLock` fix. | REV |
| Q9 | `opc/borders.rs:191-215` | `Border::xml` writes attribute values unescaped. This is latent until a caller passes a document value. | PLAUS |
| Q10 | `dom/unid.rs:51` | Stale comment about the Unid layout. | REV |

### REFUTED

| Claim | Why it is refuted |
|---|---|
| opc-dom F1: "a settings.xml nested 200k deep overflows the stack" | `read`, `compare`, `convert` and `edit` all refuse it at admission with "XML nests deeper than 256". It can only be reached by a library caller that uses `PartFs::open` without `admit`, which is F15 above. I am keeping it as a library-API hazard, not a CLI crash. |

---

## 2. Detail by unit

Each finding below gives its failure scenario and an independent measurer, which is a command whose outcome proves the behavior from outside the code. Full reproductions are in the unit reports.

### 2.1 Word validity (WV)

**WV1: control characters pass straight through to `document.xml`, and `validate` misses them.**

- **Scenario:** `revised.docx` contains `x&#1;y` in the source or `x￿y` (a reader that decodes entities lets it into the DOM). Run `jubarte compare orig.docx revised.docx -o r.docx`. `r.docx` contains a raw U+0001.
- **Impact on Word:** Word refuses the file, or offers repair, because XML 1.0 forbids this character.
- **Why validate misses it:** `jubarte validate r.docx` says there are no findings, because it checks structure but never checks the Char production.
- **Measurer:**

  ```bash
  unzip -p r.docx word/document.xml | xmllint --noout -
  ```

  Today it exits non-zero with "PCDATA invalid Char value 1". The fix must make two independent observers agree: xmllint passes, *and* `jubarte validate` reports the bad input.
- **Fix:** one character filter at the serializer, plus a `validate` rule. This ties to the earlier review: `parse_xdocument` accepts what `validate_xml` should refuse.

**WV2: a mixed row with one changed cell.**

- **Scenario:** convert this Markdown:

  ```
  | a | b |
  |---|---|
  | {++c++} | d |
  ```

  The cell's final paragraph mark gets `<w:ins/>`, and the row has no `trPr/ins`.
- **Measurer:** `jubarte validate cell.docx`. Today it exits 2 with `CELL_FINAL_MARK_REVISION`.
- **Second gap:** `convert` should run its own validator before printing SUCCESS. It doesn't, and that is a separate defect in its own right.

**WV3: comments.** `<!--a--b-->` in any part is round-tripped verbatim.

- **Measurer:** after any edit that rewrites that part, run `xmllint --noout` on it.
- **Fix:** escape the comment (split `--` into `- -`) or drop the comment. It must never be written verbatim.

### 2.2 Silent data loss (DL)

**DL1: section properties.**

- **Scenario:** both documents carry a final `sectPr` with:
  - `footnotePr`
  - `lnNumType w:countBy="1"`
  - `vAlign w:val="center"`

  One body word changes. The output `sectPr` holds only `pgSz` and `pgMar`.
- **Impact:** the redline loses line numbering and vertical alignment. A reviewer comparing the PDFs sees layout changes that nobody made.
- **Measurer:** extract the `sectPr` from both outputs and compare the sets of child elements. Every child that is unchanged between orig and revised must be present in the output.

**DL2–DL4: Markdown apply (strict mode).** All three return `Ok`, so a caller has no way to tell anything went wrong.

- **Probe:** `../edit-probe/` (a cargo crate calling `jubarte::markdown::apply_markdown_strict`).
- **Measurer:** accept the output, then compare its paragraph texts with the Markdown's paragraphs. They must be equal, or the call must return `Err`.

**DL5: duplicate part through a fake EOCD.**

- **Probe:** two `word/document.xml` entries, plus a zip comment of:

  ```python
  b'x'*8 + b'PK\x05\x06' + struct.pack('<HHHHIIH', 0, 0, 1, 1, 0, 0, 0xFFFF)
  ```

- **Result:** `jubarte read` shows "SECOND copy" with no refusal.
- **Root cause:** both the archive reader and admission trust the *last* EOCD signature without checking it:
  - the comment length must reach the end of the file;
  - the central-directory offset plus its size must equal the EOCD offset;
  - the entry count must match.
- **Measurer:** `jubarte read probe.docx` exits non-zero with `DUPLICATE_PART` or `BAD_EOCD`.

**DL6: output overwrites an input.**

- **Measurer:** take `sha256` of `a.docx`, then run `compare a.docx b.docx -o a.docx --force`. It must be refused (a new `OUTPUT_IS_INPUT`), and the hash of `a.docx` must not change.
- **Scope:** apply the guard to every writing command, and compare by canonicalized path *and* by inode.

**DL7–DL13: see the table.** Each unit report has a ready probe:

| Finding | Probe source |
|---|---|
| DL7 | edit.md F4 |
| DL8 | opc-dom.md F4, `probe ids` |
| DL9 | redlines-core.md #2, and glm #5 |
| DL10 | edit.md F6 |
| DL11 | cli-facade.md F5, using `JUBARTE_TEST_PUBLICATION_HOOK` |
| DL12 | markdown.md #5, `makedoc.py` |
| DL13 | markdown.md #4 |

### 2.3 Supply chain (SC)

**SC1: self-update.**

- **Problem:** CI already signs with zipsign, but the client ships with empty keys. That makes the signature step ceremony only.
- **Measurer:** an offline harness with an injected HTTP client serves a newer release: an unsigned archive with a matching SUMS. Today it installs. After the fix it must refuse with `SIGNATURE_REQUIRED`.
- **Related:** F11 (member-name normalization mismatch) and F12 (cap applied after the download) belong to the same updater hardening work.

**SC2–SC4: CI.**

- **Measurer:** a policy check (`zizmor` or `actionlint` plus a repo script) run in CI. It fails if any of these hold:
  - `pull_request` jobs and publish jobs share a runner label;
  - a secret sits in the env of a step that also runs `cargo install` or `pip install`;
  - an image reference has no `@sha256:` digest.

### 2.4 Resource exhaustion (D)

All of these share one root cause: **numeric attributes and binary-format counts go straight into `Vec::with_capacity`, `repeat` or `0..n` loops with no budget.** The crates already have `InputLimits`, but it budgets bytes and nesting, not derived work.

- **Fix pattern:** one shared `WorkBudget` (cells, glyphs, runs, iterations), plus clamps that match what Word allows:

  | Value | Clamp |
  |---|---|
  | `gridSpan` | at most 63 (Word's column cap) |
  | `ilvl` | 0–8 |
  | tab position | within the page width |
  | font aliases | share one payload by `Arc` |
  | cmap traversal | driven by the codepoints actually used |
  | WMF strings | bounded by the record size |
  | `.doc` FKP page numbers | de-duplicated |
  | `.doc` Prc | parsed once and cached |

- **Measurer:** one table-driven harness, `scripts/budget_probe.py` or a Rust integration test. It runs each hostile fixture under `/usr/bin/time -l` with a 10 s / 512 MB cap and asserts either a refusal with a typed error or bounded success. Today's values are in the table above (they are the "red" state).

### 2.5 Quality gates (Q)

- **Q1–Q5:** none of these ship a defect today, but each one is why a later defect would ship unnoticed.
- **Measurer for each:** the CI job exists and is red when a deliberately broken test is introduced on a throwaway branch.

---

## 3. Open questions for Arthur

1. **F9 `moveFrom`: should it carry `w:t` or `w:delText`?**
   - The code and the crate's own doc contradict each other.
   - I don't know from memory which form Word writes, and I have not checked a Word-authored move in this session.
   - Please produce a move in Word, unzip it and look. The fix is either "change the code" or "change the doc", and Word's own output decides which.
2. **`case_insensitive`: make the API safe, or drop the option?** It is API-only, so we could make case folding length-preserving (compare by grapheme) or remove the option. I recommend fixing it, because the python and wasm bindings may expose it later.
3. **Word open checks.** WV1, WV2 and WV3 need your manual `open file.docx` in Word, because access was denied. The plan marks those acceptance rows `WORD-MANUAL`.
4. **Single XML parser** (from the earlier review). Unifying `validate_xml` and `parse_xdocument` is a design decision. The plan proposes doing it after the targeted fixes. Your call.

---

## 4. Reports that landed late

- **`doc.md` (MiniMax).** Its findings are integrated in §5. I confirmed the top items with the CLI.
- **`redlines-finalize.md` (MiniMax).** Integrated in §6. I reran 7 of its 10 claims. One probe was flawed (FIN1); I rebuilt it, and the finding still holds. My reruns also produced two new findings, FIN11 and FIN12.

## 5. `jubarte-doc` (validate, scrub, append, comments): findings

| ID | Sev | Location | Finding | Status |
|---|---|---|---|---|
| DOC1 | **S1** | `crates/jubarte-doc/src/scrub.rs:214` (`word_parts` touches only `word/*.xml`), `:361`, `:223` | `scrub` leaves identifying data behind: `customXml/*`, `docProps/thumbnail.jpeg` (a rendered image of page 1), `dc:contributor`, `app.xml` `<Template>` (a user path), and any comments part the main document does not relate. `scrub` still prints SUCCESS. | **MINE**: "Jane Doe" survives in `customXml/item1.xml`, `core.xml` and `thumbnail.jpeg` (`verify/mkscrub.py`) |
| DOC2 | S2 | `append.rs:510` (`highest.max(-1) + 1`), `:588` | `jubarte append A B`, where A has `bookmarkStart w:id="9223372036854775807"` or `commentReference w:id="4294967295"`: panics (debug) or wraps ids silently (release). | REV (ran it) |
| DOC3 | S3 | `validate.rs:3363` `check_comment_family_packaging` | `validate` reports an **error** on a genuine Word Strict save, because the `.rels` types are not translated from Strict. | **MINE**: `validate tests/fixtures/strict/Strict01.docx` gives `COMMENT_PARTS_INCONSISTENT error` |
| DOC4 | S3 | `scrub.rs:112` | `scrub` refuses every ISO Strict package ("no main document part"). | REV |
| DOC5 | S3 | `validate.rs:3559`, `:3617` | False `COMMENT_METADATA_MISMATCH` on a real Word 16 file. Word writes a `commentsExtensible` subset. | REV |
| DOC6 | S3 | `validate.rs:4041`, `traits()` `:181` | `repair` renumbers `w14:paraId`/`textId` on a non-fatal warning. That changes the repo's own stable paragraph keys in files Word opens cleanly. | REV |
| DOC7 | S3 | `comments.rs:890` `set_thread` | An unknown parent *clears* an existing reply link, which contradicts the method's own doc. | REV |
| DOC8 | S4 | `comment_settlement.rs:175`, `:107` | The public `AnchorChanges::records` can hit an `expect` or `assert!` panic. | PLAUS |
| DOC9 | S3 | `scrub.rs:223` | A comments part the main document does not relate is never pruned, and `scrub` then refuses with a misleading code. | REV |
| DOC10 | S4 | `validate.rs:2378-2405` | The dangling-`r:id` walk only covers parts whose names end in `.xml`. | REV |
| DOC11 | S3 | `comments.rs:1137` `store_people` | `w15:presenceInfo/@userId` is set to the author's display name. | REV |
| DOC12 | S4 | `comments.rs:890` vs `:812` | `set_thread` and `adopt` disagree on thread shape. | REV |

**Where these fit in the ranking.** DOC1 is the second most consequential finding of the inspection, after SC1:
- `scrub` exists to make a document safe to share.
- It reports success.
- It still leaks the author's name and a picture of page 1.

DOC3, DOC5 and DOC6 are the other half of WV1. `validate` misses real violations (WV1), and it also reports errors on files Word opens (DOC3, DOC5). Both directions undermine the tool used to decide whether a file is "Word valid".

---

## 6. redlines finalize, accept/reject and comment carry: findings

- **Source:** `redlines-finalize.md` (MiniMax). It covers `comparer/finalize/**`, `revision_processor.rs`, `comparer/comments.rs` and `document_comparer/styles.rs`.
- **My reruns:** release CLI `0.20.0+2b186993b`. Outputs are in `verify/fin/`. I reran 7 of the 10 claims.
- **One reviewer probe was flawed.** For FIN1, input B (`mine/hd2_b.docx`) already had a header anchor and no comments part. That makes B a broken input, so the broken output proved nothing. I rebuilt the probe so that both inputs are valid: B is A with one body word changed (`verify/fin/mk_hd.py`). The finding still holds, and the footnote case turns out to be worse.
- **One reviewer claim was incomplete.** FIN2 only writes the negative `gridSpan` with `-q`. Without `-q`, `accept` renders its own output for the confirmation view and blows up (FIN12).
- **Two findings are new from my reruns:** FIN11 and FIN12.

| ID | Sev | Location | Finding | Status |
|---|---|---|---|---|
| FIN1 | **S1** | `comparer/comments.rs:1682-1758` (`carry_comments`), `:292` (`extract_events` reads only `word/document.xml`), `:1517` (`drop_orphans`) | `compare` loses every comment anchored outside the main body.<br>• **Footnote:** the comment and its anchor both disappear from the redline.<br>• **Header:** `comments.xml` is deleted but the anchor triplet stays in `header1.xml`, which leaves a dangling `commentReference`. The repo's own table classes `COMMENT_ANCHOR_ORPHAN` as Word-fatal.<br>In both cases `compare` prints SUCCESS and `validate` reports no findings. | **MINE**. Both inputs valid: `verify/fin/f4fn.docx` (footnote: 0 comment parts, 0 anchors) and `f4c.docx` (header: 1 anchor, no comments part) |
| FIN2 | S2 | `revision_processor.rs:3389` | `accept` on a cell with `gridSpan=2147483647` next to a `w:cellDel` cell. The `i32` addition wraps in release builds and writes `<w:gridSpan w:val="-2147483648"/>`. `validate` reports **no findings** on it. | **MINE** (`f3q.docx`, with `-q`) |
| FIN3 | S2 | `revision_processor.rs:3383` | `accept` panics, exit 101, when the anchor cell of a `w:cellDel` group has no `w:tcPr`. ECMA says `w:tcPr` is optional, and Word omits it. | **MINE** |
| FIN4 | S2 | `revision_processor.rs:3728`, `:3499` | `accept` and `reject` panic, exit 101, on `w:gridCol w:w="12pt"`, which is a legal universal measure. They also panic on a `w:gridCol` with no `w:w`. The compare path already normalizes this in `finalize/validity.rs`, but accept/reject run without that sweep. | **MINE** (both commands) |
| FIN5 | S1 (rare shape) | `comparer/comments.rs:44` (`FAMILY`), `:66`, `:99`, `:1294` | The comment family is found by the literal name `word/comments.xml`, not through the relationship. When the comments part has another name, `compare` drops every comment, prints SUCCESS, and leaves the part orphaned. `revision_processor/comments.rs:630` (`family_part`) already resolves it correctly. Word always uses the conventional name, so this needs another producer or a hand-built file. | **MINE**. `validate` then reports `COMMENT_UNANCHORED` and `COMMENT_METADATA_MISMATCH` |
| FIN6 | S2 | `comparer/comments.rs:1324-1329` | In `union_comments_xml`, `max(b_ids)+1` wraps `i64`. A colliding comment is renumbered to `w:id="-9223372036854775808"` in both `comments.xml` and the body. | **MINE** |
| FIN7 | S3 | `comparer/comments.rs:1403` | The aux-part merge iterates the conventional names in `FAMILY[1..]`. When `commentsExtended` has another name, the renumbered comment gets no `w15:commentEx` entry, so its thread parent and resolved state are lost. `validate` reports nothing. | **MINE**: `ua`/`ub` gives paraIds `0A, 0B` in comments but only `0A` in `commentsExtended1.xml` |
| FIN8 | S3 | `finalize/mod.rs:874-886` | `fix_up_revision_ids` keys its map by the old id string alone. A `moveFromRangeStart` and a `moveToRangeStart` that share an id get their ends mis-paired, which also produces a duplicate id. | REV (API harness `mine/rsprobe`). CLI reachability is not shown |
| FIN9 | S4 | `finalize/mod.rs:836-848` | Comment ids are reserved only from the main body root, so a minted revision id can equal a header comment id. | PLAUS |
| FIN10 | S4 | `finalize/mod.rs:309`, `:363` | `panic!` on an unknown `pt:Status`. The reviewer could not reach it from the CLI. | PLAUS |
| FIN11 | S3 | `jubarte-doc/src/validate.rs:3186` (`check_comment_graph`), `:3363` | `validate` checks only the main part and the conventional aux-part names. It reports a **false** `COMMENT_UNANCHORED` on a valid file whose only comment is anchored in a header or footnote: `hd2_a.docx` gives exit 2. It also **misses** orphan anchors in those parts (FIN1) and unmerged renamed aux parts (FIN7). This is the same blind spot as the comparer's. | **MINE** |
| FIN12 | S2 | `src/bin` `write_output` → `confirmation_view` → `agent_view` → `jubarte_render::convert::table::table_block` | Without `-q`, `accept` renders the document it just wrote to build the confirmation view. On FIN2's output, RSS reaches **9.6 GB within 8 s**. This happens in the CLI's success path after `accept` has done its work: D2's render blow-up, reached through `accept`. | **MINE** (stack sample in `verify/fin/f3.sample`) |

**Where these fit in the ranking:**
- **FIN1 is S1 and the most consequential item in this section.** Comments in footnotes are a normal Word feature. A redline that silently drops them, with SUCCESS from `compare` and no findings from `validate`, is the same failure class as DL1.
- **FIN5 is also S1 by definition, but it is rare** (a non-Word producer). Rank it below FIN1.
- **FIN3 and FIN4 come next.** They are panics on shapes Word itself writes: no `tcPr`, and a universal measure.
- **FIN2, FIN6 and FIN12** need hostile values.

**A note on headers.** I believe Word's UI does not let you insert a comment in a header or footer. Footnotes and endnotes do allow comments. So the realistic FIN1 trigger is the footnote case. The header case needs a non-Word producer. I have not checked this belief in Word.
