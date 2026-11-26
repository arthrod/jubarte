# Hardening plan: jubarte, from the 2026-11-25 inspection

The work in one line: **20 stacked layers (`harden/*`), each one red before and green after, with a measurer that runs outside the code.**

- **Basis:** the inspection ran at `2b186993b`. Since then `main` has moved 3 commits (`f4766d707`, the CodSpeed bench setup), none of which touch the inspected code. Step 0 of every layer re-runs its measurers on the current base, so anything already fixed shows up as green and is closed without work.
- **Findings:** `INSPECTION.md`, in this folder. IDs such as WV1, DL3, FIN1 and D7 refer to that file.
- **Probe paths:** paths like `verify/…` and `mine/…` in the inspection point to the maintainer's local scratch folder and are not in the repo. Task 1 regenerates every fixture deterministically in `tests/hostile/gen.py`.

## Layer tracker

Tick a row when the layer is green, reviewed, and its issue is closed.

| Done | # | Layer | Scope | Reviewer |
|---|---|---|---|---|
| [ ] | 1 | `harden/01-hostile-harness` | Hostile-fixture corpus and probe harness (the red baseline) | M |
| [ ] | 2 | `harden/02-ci-supply-chain` | Release and CI supply chain (SC2, SC3, SC4) | C |
| [ ] | 3 | `harden/03-update-signing` | Self-update verifies signatures and bounds downloads (SC1, F11, F12) | G |
| [ ] | 4 | `harden/04-xml-validity` | XML output validity (WV1, WV3, X2, X3, Q9) | M |
| [ ] | 5 | `harden/05-zip-eocd` | ZIP central directory is validated (DL5, F15, F16) | C |
| [ ] | 5A | `harden/05a-doc-scrub-validate` | `scrub` removes everything it promises; `validate` is Strict-aware; `append` is overflow-safe (DOC1–DOC12) | C |
| [ ] | 6 | `harden/06-md-cell-marks` | Markdown writer never writes a mixed-row final-mark revision, and `convert` validates its own output (WV2) | G |
| [ ] | 7 | `harden/07-sectpr` | Compare keeps unchanged section properties (DL1) | M |
| [ ] | 8 | `harden/08-compare-robust` | Compare input robustness (D1, D14, DL9, F8, Q7-redlines) | C |
| [ ] | 8A | `harden/08a-accept-comments` | Accept/reject tolerate legal table shapes; comments are carried from every story (FIN1–FIN11) | G. The finder was M, so M does not review this layer. |
| [ ] | 9 | `harden/09-lcs-complexity` | Compare complexity on repeated content (D6) | K, or G if K is unavailable |
| [ ] | 10 | `harden/10-render-budget-a` | Render work budget, part A: tables, tabs, lists, wrapping and geometry (D2, D3, D4, D5, D22) | G |
| [ ] | 11 | `harden/11-render-budget-b` | Render work budget, part B: fonts, metafiles, altChunk, JPEG (D9, D10, D11, D12, D13, D23) | C |
| [ ] | 12 | `harden/12-legacy-doc` | Legacy `.doc` reader budget and fidelity (D7, D8, DL12) | M |
| [ ] | 13 | `harden/13-md-apply` | Markdown apply aligns against the right document (DL2, DL3, DL4, DL13) | G |
| [ ] | 14 | `harden/14-edit-ids` | Edit and id hardening (DL7, DL8, DL10, D16, D17, D19, D20, F7) | C |
| [ ] | 15 | `harden/15-cli-safety` | CLI safety (DL6, DL11, D15, F13) | M |
| [ ] | 16 | `harden/16-render-fidelity` | Render fidelity (F1–F6, F9-doc) | K, or G if K is unavailable |
| [ ] | 17 | `harden/17-binding-gates` | Binding and CI quality gates (Q1–Q6, F14, D21) | G |
| [ ] | 18 (last) | `harden/18-differential-fuzz` | Differential fuzzing and hostile seeds (X1, X5), then wait for CI | M, plus a final whole-stack review by C. |

## Arthur's decisions (2026-11-25)

| # | Question | Decision | Where it lands |
|---|---|---|---|
| 1 | `w:moveFrom` text: `w:t` or `w:delText`? | **Verify in Word for Mac and Word for Windows.** | Check `W-MOVE` below, then Task 16, AC7. So far: 12 of 12 Word 16 files in `tests/corpus` write `w:t`, but Word 16 writes the same `Application` string on both platforms, so the corpus cannot tell them apart. |
| 2 | Invalid XML characters in the input | **Strip, with a warning.** | Task 4 (`INVALID_XML_CHAR_STRIPPED`) |
| 3 | `overflow-checks = true` in release | **Assess first.** | Task 14: bench with it off and on, then Arthur decides on the numbers |
| 4 | `case_insensitive` | **Fix it.** | Task 8, AC3 |
| 5 | One XML parser instead of two | **Decide after checking the data.** | Task 18 produces the data; a separate plan if yes |
| 6 | Can Word comment inside a footnote? | **Arthur doubts it.** | Check `W-FNCOMMENT` below. The FIN1 severity in Task 8A follows the result |

## Preflight (before Task 1)

- [ ] Rebuild the release binary, because mbx prunes `target/`: `cargo build --release --bin jubarte`
- [ ] Check the open branches that touch the same code, before their layers start:
  - [ ] `compare/gridcol-no-width` (worktree `.scratch/wt-gridcol`) overlaps FIN4 (`w:gridCol` with no `w:w`) in Task 8A. Merge it first or fold it in, but don't fix it twice.
  - [ ] The `compare/word-windows*` stack (headers and footers, #153–#156) touches the story handling that FIN1's header case needs in Task 8A. Rebase Task 8A on top of it once it merges.
- [x] ~~Arthur creates the trusted-publisher entries~~ Obsolete: OIDC publishing exists since #1642 (corrected 2026-11-25).
- [ ] Reviewer K (grok) needs its xai OAuth fixed. Until then, the layers assigned "K, or G" go to G.
- [ ] Create the stack: `gh stack init` on `main`, with layer names `harden/<nn>-<slug>` as listed in each task.

## Word checks (Arthur)

Under the "Word valid" definition, each check passes when `open file.docx` shows no warning, no error and no repair offer. Rows that ask for both platforms come from decisions 1 and 6.

| ID | What to do | Record | Word for Mac | Word for Windows |
|---|---|---|---|---|
| `W-MOVE` | New document, three paragraphs. Make sure Track Changes is on and moves are tracked: Track Changes Options → *Track moves*. Cut paragraph 1 and paste it after paragraph 3. Save as `move.docx`. | `unzip -p move.docx word/document.xml \| grep -o '<w:moveFrom\b.*</w:moveFrom>' \| grep -oE '<w:(t\|delText)[ >]' \| sort \| uniq -c` | [ ] | [ ] |
| `W-FNCOMMENT` | Insert a footnote, click inside the footnote text, then Review → New Comment. Then do the same inside a header. | Is New Comment enabled or greyed out, in the footnote and in the header? If it is enabled, save the file and run `unzip -p f.docx word/footnotes.xml \| grep -c commentReference`. | [ ] | [ ] |
| Task 4, AC5 | Open `wv1_redline.docx` and `wv3_edited.docx`. | No repair prompt. | [ ] | optional |
| Task 5A, AC6 | Open the scrubbed DOC1 output, then File → Inspect Document. | No properties, no personal information, no custom XML. | [ ] | optional |
| Task 6, AC5 | Open `wv2.docx`, then run Accept All, then Reject All. | Each finishes within 5 s. | [ ] | optional |
| Task 7, AC4 | Open `dl1_redline.docx`. | Line numbers visible, vertical alignment centered. | [ ] | optional |
| Task 8A, AC11 | Open the FIN1 footnote redline. | The comment is in the pane, with no repair prompt. Only applies if `W-FNCOMMENT` showed that Word allows footnote comments. | [ ] | optional |

---

## Stack and reviewers

- **Also covers** the earlier XML-layer review:
  - X1: `validate_xml` and `parse_xdocument` disagree.
  - X2: no XML 1.0 Char/Name checks.
  - X3: `--` inside comments.
  - X4: unbound prefixes are dropped.
  - X5: fuzzing only checks for crashes.
- **Base:** `main`.
- **Stack:** one stack, `harden/*`, one task per layer, bottom to top.
- **Implementer:** Claude.
- **Reviewers:** other corpora only, rotated so that no layer is reviewed by the model that found its bugs where that can be avoided:

  | Code | Model |
  |---|---|
  | **G** | pi GLM |
  | **M** | pi MiniMax |
  | **C** | codex |
  | **K** | grok, once xai OAuth is fixed |

- **CI:** push each layer and move on. Wait for CI only after the last layer, with a 10-minute cap. Until then, the local suite plus the measurers are the evidence.

## Rules that apply to every task

- **Step 0 (RED):** run every AC measurer against `main` and paste the output into the ledger. A measurer that cannot run yet, such as a missing script, counts as RED ("absent").
- **TDD:** write a failing test in the crate (unit or integration), then implement until it passes.
- **Step N-1 (GREEN):** run every AC measurer again and paste the output.
- **Local suite:**

  ```bash
  cargo nextest run --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  cargo fmt --check
  ```

- **Issue first:** before implementing a layer, file its GitHub issue on `arthrod/jubarte`. The body's first line is exactly `@coderabbitai plan`, before any other text. Close the issue when the layer lands.
- **Commit:** end the message with the Co-Authored-By trailer. Run `gh stack add harden/<n>-<slug>` the first time, and `gh stack push` after that.
- **Review:** the assigned reviewer gets the layer's diff *and* the AC list. They must run the measurers and report the output; "looks right" does not count.
- **`WORD-MANUAL` rows** are Arthur's: `open file.docx` in Microsoft Word, then check that no warning, error or repair offer appears. The fixture paths are listed in the ledger. Until Arthur runs them, those rows stay `PENDING-WORD`. They are not marked green.
- **`H` shorthand:** `H` stands for `uv run scripts/hostile_probe.py`, the harness built in Task 1:

  ```bash
  uv run scripts/hostile_probe.py --case <ID>
  ```

  Each case gives one of three results:
  - **PASS:** a typed refusal, or a bounded success.
  - **FAIL:** a panic or abort.
  - **TIMEOUT/OOM:** the process passed its cap. The default caps are 10 s and 512 MB of RSS, enforced from outside the process.

---

### Task 1: Hostile-fixture corpus and probe harness (the red baseline)

**Closes:** none, but this task is the measurer for most of the later ones.

**Files:**
- `tests/hostile/gen.py` (uv script): writes every fixture deterministically into `tests/hostile/out/`, which is gitignored. Small fixtures are committed as bytes.
- `scripts/hostile_probe.py`: runs a case against `target/release/jubarte` with a wall timeout and an RSS cap, and prints PASS or FAIL as JSONL. The RSS cap is enforced by polling the child's RSS every 100 ms and killing it when it goes over (psutil). `setrlimit(RLIMIT_AS)` is not an option: on macOS `ulimit -v` fails with "invalid argument", which I saw during the inspection.
- `tests/hostile/cases.toml`: one row per case.
  - Fields: ID, command, fixture, expected outcome (`refuse:<CODE>`, `ok`, or `ok+validate`) and limits.
  - One case for each of: WV1–3, DL1–6, DL8, DL12, DL13, D1–D15, D22, D23, X2, X3, DOC1, DOC2, FIN1–FIN7, FIN11 and FIN12.
  - The FIN fixtures are rebuilt from scratch in `gen.py`. Reviewer probe files are not copied, because one of them was itself an invalid input (INSPECTION §6, FIN1).

**Acceptance criteria:**
- [ ] **AC1:** The harness runs every case and prints one JSONL row per case. Measure: `H --all | jq -s length` equals the number of rows in `cases.toml`.
- [ ] **AC2:** On `main`, every case listed in INSPECTION §1 as MINE reports FAIL or TIMEOUT. Measure: `H --all --expect-red` exits 0. This is how the baseline is recorded.
- [ ] **AC3:** The harness runs a well-formed control fixture for each command (`compare`, `convert`, `read`, `edit`, `validate`), and every control passes. Measure: `H --controls` reports all PASS. This proves the harness itself is not what fails.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/01-hostile-harness` on `main`. **Reviewer:** M.

---

### Task 2: Release and CI supply chain (SC2, SC3, SC4)

> **Superseded 2026-11-25 by `SECURITY_MIN_PLAN.md` (L2, L3).** Kept for history.

**Files:**
- `.github/workflows/ci.yml`: PR jobs move to GitHub-hosted runners, or to an ephemeral runner label that is never used for publishing.
- `.github/workflows/release.yml`, three changes:
  - `cargo install zipsign --locked` goes in a separate step with no secrets in its env, and the signing step only runs the installed binary.
  - Images are pinned to `@sha256:` digests.
  - ~~The publish jobs run on hosted runners with OIDC trusted publishing~~ Already true since #1642 (corrected 2026-11-25). Superseded by SECURITY_MIN_PLAN.md L2/L3.
- `scripts/ci_policy.py`: a static check of the workflows.

**Acceptance criteria:**
- [ ] **AC1:** No job that `pull_request` can trigger shares a runner label with `publish-*` or `release` jobs. Measure: `uv run scripts/ci_policy.py runners` exits 0. It exits 1 on `main` today.
- [ ] **AC2:** No step that has `ZIPSIGN_PRIVATE_KEY` (or any `secrets.*`) in its env runs `cargo install`, `cargo build`, `pip install` or `pnpm install`. Measure: `ci_policy.py secrets-in-build` exits 0.
- [ ] **AC3:** Every `image:` and `container:` reference is digest-pinned. Measure: `ci_policy.py digests` exits 0.
- [ ] ~~**AC4:** OIDC publishing~~ Obsolete: already in place (#1642).
- [ ] **AC5:** The workflows still parse. Measure: `actionlint` exits 0.

~~**Note for Arthur:** trusted-publisher entries~~ Obsolete: they exist (#1642).

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/02-ci-supply-chain` on 01. **Reviewer:** C.

---

### Task 3: Self-update verifies signatures and bounds downloads (SC1, F11, F12)

> **SC1 part superseded 2026-11-25 by `SECURITY_MIN_PLAN.md` (L1, L4, A1–A6).** F11/F12 stay here as hardening.

**Files:**
- `crates/jubarte-cli/src/update.rs`:
  - fill `RELEASE_KEYS` with the zipsign public key(s);
  - set `FIRST_SIGNED_RELEASE` to the first release CI signed;
  - for releases at or after that one, `signature_required` returns true;
  - a single member-name normalizer is shared by the gate and by extraction;
  - a streaming size cap applies to both the archive and `SHA256SUMS.txt`.
- `zipsign.rs`: `verify_signature` with empty keys becomes an `Err`, not `Ok`.

**Acceptance criteria:**
- [ ] **AC1:** An unsigned archive with a matching SUMS is refused. Measure: the offline updater harness (`crates/jubarte-cli/tests/update_offline.rs`, injected transport) installs it on `main` and refuses it with `SIGNATURE_REQUIRED` after the fix. As a second, independent check, the same harness given the real signed asset from the latest release (fetched once into `.scratch/`) is accepted.
- [ ] **AC2:** A ZIP holding an 8 KiB decoy plus a 1-byte executable (cli-facade F2) is refused by the gate. Measure: the harness case `decoy-member` returns `Err`.
- [ ] **AC3:** A response of `budget+1` bytes is cut off at `budget+1` and not read in full. Measure: the harness's counting reader asserts that bytes read are at most `budget+1`, for both the archive and SUMS.
- [ ] **AC4:** `jubarte update --check` against the live latest release still reports correctly. Measure: run it once manually and record the output. This is the only step that needs the network.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/03-update-signing` on 02. **Reviewer:** G.

---

### Task 4: XML output validity (WV1, WV3, X2, X3, Q9)

**Files:**
- `crates/jubarte-dom/src/xmllinq/serialize.rs`, two changes:
  - characters outside XML 1.0 `Char` are refused at text and attribute write;
  - comments containing `--`, or ending in `-`, are rewritten so the comment stays valid.

  **Decided (Arthur, 2026-11-25): strip, with a warning.** A character outside XML 1.0 `Char` in input text is removed when the part is read. The command still produces its output and reports `INVALID_XML_CHAR_STRIPPED` (part, count) on stderr and in `--json`. The serializer refuses any such character it still meets, as a second line of defense; after the input strip it should never fire. A bad `Name` (element or attribute name) cannot be stripped, so it is refused.
- `crates/jubarte-dom/src/xmllinq/parse.rs`: on input, strip a bad `Char` and record it for the warning; refuse a bad `Name` with a typed error. This closes X2 at the source as well as at the output.
- `crates/jubarte-doc/src/validate.rs`: new rules `XML_INVALID_CHAR` and `XML_BAD_COMMENT`, run over every XML part.
- `crates/jubarte-opc/src/borders.rs`: escape attribute values.

**Acceptance criteria:**
- [ ] **AC0:** `compare` on the WV1 pair exits with the normal success code and prints `INVALID_XML_CHAR_STRIPPED` with the part name and a count of 2. Measure: `H --case WV1-warn` greps stderr and the `--json` output. On `main`: no warning.
- [ ] **AC1:** Redlining a revised doc that contains U+0001 or U+FFFF yields well-formed parts, with neither character in the output. Measure: `H --case WV1` runs `compare`, then `unzip -p r.docx word/document.xml | xmllint --noout -`, and exit 0 is required. On `main` xmllint reports "invalid Char value 1".
- [ ] **AC2:** `jubarte validate` on the *input* fixture reports `XML_INVALID_CHAR`. Measure: `jubarte validate tests/hostile/out/wv1_revised.docx` exits non-zero and its output contains the code. On `main` it reports no findings.
- [ ] **AC3:** A part holding `<!--a--b-->`, round-tripped through `edit`, stays well-formed. Measure: `H --case WV3`, which runs `xmllint --noout` on every part.
- [ ] **AC4:** The fixtures in `tests/fixtures/**/*.docx` give the same `jubarte read` output before and after. Measure: `scripts/golden_read.sh` diffs the outputs and the diff is empty. This proves no regression on valid files.
- [ ] **AC5 `WORD-MANUAL`:** `tests/hostile/out/wv1_redline.docx` and `wv3_edited.docx` open in Word with no repair prompt.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/04-xml-validity` on 03. **Reviewer:** M.

---

### Task 5: ZIP central directory is validated (DL5, F15, F16)

**Files:**
- `crates/jubarte-opc/src/opc/archive.rs` `declared_records` and `crates/jubarte-opc/src/admission.rs`: choose the EOCD that is self-consistent, refuse packages where more than one candidate is consistent, and refuse when the CD entry count does not match the records found. All three conditions must hold for an EOCD to be self-consistent:
  - comment length + 22 + offset = file length;
  - CD offset + CD size = EOCD offset (or the ZIP64 equivalent);
  - entry counts agree.
- Compare the `0x7075` Unicode Path extra field with the central-directory name (F16).
- `opc/mod.rs` `PartFs::open`: apply the same part-name rules as `admit` (F15). This also closes the library-only depth path behind the refuted F1.

**Acceptance criteria:**
- [ ] **AC1:** The fake-EOCD duplicate is refused. Measure: `H --case DL5` (`jubarte read dl5.docx`) exits non-zero with `DUPLICATE_PART` or `BAD_EOCD`. On `main` it prints "SECOND copy".
- [ ] **AC2:** A legal zip comment that contains a stray `PK\x05\x06` inside readable text is still accepted. Measure: `H --case DL5-control` passes.
- [ ] **AC3:** A `0x7075` path that differs from the CD name is refused. Measure: `H --case F16`.
- [ ] **AC4:** `PartFs::open` on `../../etc/passwd` returns `Err`. Measure: a black-box test in `crates/jubarte-opc/tests/partfs_names.rs` that imports only the public API.
- [ ] **AC5:** All 252 fixtures still load. Measure: `scripts/golden_read.sh` diff is empty.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/05-zip-eocd` on 04. **Reviewer:** C.

---

### Task 5A: `scrub` removes everything it promises; `validate` is Strict-aware; `append` is overflow-safe (DOC1–DOC12)

**Files:**
- `crates/jubarte-doc/src/scrub.rs`:
  - remove `docProps/thumbnail.jpeg` and its relationship;
  - remove `customXml/*` and their relationships (make this an option, on by default, matching Word's Document Inspector);
  - strip `dc:contributor` and `app.xml` `Template`, `Company` and `Manager`, plus custom properties (`docProps/custom.xml`);
  - prune every `comments*.xml` part, whether related or not;
  - normalize Strict packages first, the same way `inspect` does (DOC4, DOC9).
- `validate.rs:3363`: translate Strict relationship types before the comment-family checks (DOC3).
- `validate.rs:3559`/`:3617`: accept the subset of `commentsExtensible` that Word writes (DOC5).
- `validate.rs:4041`: `repair` renumbers paraIds only when the finding is word-fatal (DOC6).
- `append.rs:510`/`:588`: checked arithmetic and a typed `ID_SPACE_EXHAUSTED` (DOC2).
- `comments.rs:890` (DOC7, DOC12), `:1137` (DOC11), `comment_settlement.rs` (DOC8): typed errors instead of panics, and behave the way the method docs say.

**Acceptance criteria:**
- [ ] **AC1:** After scrubbing a seeded package, the name is gone from every part. The package is seeded with "Jane Doe" in `customXml`, `core.xml` (`creator`, `lastModifiedBy`, `contributor`), `app.xml` (`Template`, `Company`), `custom.xml`, the thumbnail, an unrelated `word/comments2.xml`, headers, footnotes and `people.xml`. Measure: `H --case DOC1` runs `jubarte scrub`, then `unzip -p out.docx '*' | grep -ac 'Jane'` must print 0, and `zipinfo -1` must not list `docProps/thumbnail.jpeg` or `customXml/`. On `main` it prints 3 or more.
- [ ] **AC2:** A Strict file (`tests/fixtures/strict/Strict01.docx`) scrubs successfully and validates with no error findings. Measure: `jubarte scrub … && jubarte validate out.docx` with exit 0. On `main`, scrub refuses and validate reports `COMMENT_PARTS_INCONSISTENT error`.
- [ ] **AC3:** Across every Word-authored fixture (`tests/fixtures/strict/*`, `tests/corpus/*` whose `app.xml` says Microsoft Office Word), `validate` reports zero error-level findings. Measure: `scripts/validate_word_authored.sh` counts the errors and must print 0. This is the false-positive gate.
- [ ] **AC4:** `repair` on `sd-2517-localized-heading-styles.docx` leaves every `w14:paraId` unchanged. Measure: extract the sorted list of paraIds before and after and diff them; the diff must be empty.
- [ ] **AC5:** `jubarte append A B` with the two extreme ids exits with a typed error and no panic, on both debug and release. Measure: `H --case DOC2-bm` and `H --case DOC2-cm`.
- [ ] **AC6 `WORD-MANUAL`:** open the scrubbed `DOC1` output in Word, then run File → Inspect Document. It should report no document properties or personal information, and no custom XML data.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/05a-doc-scrub-validate` on 05. **Reviewer:** C.

---

### Task 6: Markdown writer never writes a mixed-row final-mark revision, and `convert` validates its own output (WV2)

**Files:**
- `crates/jubarte-markdown/src/markdown/write.rs` `end_row`: when the row is mixed, the cell's final paragraph mark carries no revision. The revision moves onto the runs only, which is the shape Word itself writes.
- `src/bin/jubarte.rs` convert path: run `jubarte_doc::validate` on what it writes. On an error-level finding it fails, or writes the file and exits 2 with the finding (choose to match how `edit` already behaves).

**Acceptance criteria:**
- [ ] **AC1:** Running `convert` on `| {++c++} | d |` followed by `validate` reports no `CELL_FINAL_MARK_REVISION`. Measure: `H --case WV2`. On `main`, validate exits 2.
- [ ] **AC2:** The `{--c--}` variant and the all-cells-changed variant both pass, and in the all-cells case the row still carries `trPr/ins`. Measure: `H --case WV2-del` and `H --case WV2-whole`, plus `unzip -p … | grep -c '<w:trPr><w:ins'` equal to 1.
- [ ] **AC3:** Converting a deliberately broken input (taken from the validate test corpus) makes `convert` exit non-zero. Measure: `H --case convert-selfcheck`.
- [ ] **AC4:** All 46 files in `tests/fixtures/md-roundtrip/*.md` still convert and validate clean. Measure: `scripts/md_roundtrip_validate.sh` exits 0.
- [ ] **AC5 `WORD-MANUAL`:** open `wv2.docx` in Word, then run Accept All and Reject All. Each must return within 5 s.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/06-md-cell-marks` on 05a. **Reviewer:** G.

---

### Task 7: Compare keeps unchanged section properties (DL1)

**Files:**
- `crates/jubarte-redlines/src/comparer/mod.rs:375` and the finalize sectPr builder:
  - start from the revised `sectPr`;
  - emit `w:sectPrChange` only for children that changed;
  - never rebuild from `pgSz` and `pgMar` alone.

**Acceptance criteria:**
- [ ] **AC1:** With the same `sectPr` in both inputs (`footnotePr`, `lnNumType`, `vAlign`, `cols`, `titlePg`, `docGrid`), the output `sectPr` contains every one of those children with identical attributes. Measure: `H --case DL1` diffs the canonicalized `sectPr` XML of revised vs. output, and the diff must be empty. On `main`, only `pgSz` and `pgMar` survive.
- [ ] **AC2:** When only `lnNumType` changes, the output carries `w:sectPrChange` holding the old value. Measure: `H --case DL1-change`, which uses an XPath count.
- [ ] **AC3:** The redline corpus regression is unchanged apart from the expected sectPr additions. Measure: the existing redline golden suite, with its diff limited to `sectPr` subtrees.
- [ ] **AC4 `WORD-MANUAL`:** open `dl1_redline.docx`. Line numbers must be visible and vertical alignment centered.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/07-sectpr` on 06. **Reviewer:** M.

---

### Task 8: Compare input robustness (D1, D14, DL9, F8, Q7-redlines)

**Files:**
- `produce.rs:2152`: clamp `gridSpan` to the 1..=63 range, matching Word's column cap, and refuse anything above it with `TABLE_SPAN_INVALID`.
- `cross_para.rs:1996-2008` `char_weighted_lcs`: route it through `LCS_CELL_CAP`, and fall back to the coarse diff when it is over the cap.
- `produce.rs:252`: replace the silent zip with a checked pairing that returns an error when the two sides differ in length. Case folding goes through a length-preserving comparison: per char, `to_lowercase` collected and compared as strings, keeping the original text for output.
- `document_comparer/mod.rs:432`: validate `date` as `xsd:dateTime`.
- `produce.rs:719` `.expect`: return a typed error instead.

**Acceptance criteria:**
- [ ] **AC1:** `gridSpan=18446744073709551615` makes `compare` refuse with exit 1 (or 2) and a typed code, with no panic. Measure: `H --case D1`. On `main` it exits 101.
- [ ] **AC2:** The compound-token fixture from redlines-core #4 / glm #3 finishes under 512 MB. Measure: `H --case D14`.
- [ ] **AC3 (Arthur, 2026-11-25: fix `case_insensitive`, don't drop it):** A case-insensitive compare of `xﬃy` and `xFFIy` gives an accepted output whose text equals the revised text exactly. Measure: a black-box API test in `crates/jubarte-redlines/tests/casefold.rs`, plus `jubarte read --accepted` on its output.
- [ ] **AC4:** `date="not-a-date"` returns `Err`. Measure: an API test.
- [ ] **AC5:** The redline golden suite is unchanged. Measure: the existing suite.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/08-compare-robust` on 07. **Reviewer:** C.

---

### Task 8A: Accept/reject tolerate legal table shapes; comments are carried from every story (FIN1–FIN11)

**Files:**
- `revision_processor.rs`:
  - `:3383`: an anchor cell without `w:tcPr` gets one created, instead of hitting the `expect` (FIN3).
  - `:3499` and `:3728`: parse `w:gridCol/@w:w` through the same `ST_TwipsMeasure` parser that `finalize/validity.rs` uses (universal measures, plus a missing value). If it cannot be parsed, return a typed `ATTR_OUT_OF_RANGE` and do not panic (FIN4).
  - `:3384-3389`: checked `gridSpan` arithmetic, refused above 63, the same cap Task 8 sets on the compare side (FIN2).
- `comparer/comments.rs`:
  - Resolve the comment family through the main document's relationships, using `revision_processor/comments.rs:630` `family_part`, and stop using the literal names in `FAMILY` (FIN5, FIN7).
  - `extract_events`, `collect_segments` and `drop_orphans` walk every story: headers, footers, footnotes and endnotes. A comment anchored in any of them counts as anchored, and its anchors are carried into that story of the output (FIN1).
  - `:1324`: checked `next_id`, and a typed `ID_SPACE_EXHAUSTED` when it runs out (FIN6).
- `finalize/mod.rs`:
  - `:874-886`: key `old_to_new` by (range kind, old id) (FIN8).
  - `:836-848`: reserve comment ids from every story (FIN9).
  - `:309` and `:363`: a typed internal error instead of `panic!` (FIN10).
- `jubarte-doc/src/validate.rs:3186` and `:3363`: walk every story, and resolve aux parts through relationships, so that FIN1 and FIN7 outputs produce findings and the valid `hd2_a.docx` no longer produces a false one (FIN11).

**Acceptance criteria:**
- [ ] **AC1:** The redline keeps a comment anchored in a footnote. Inputs: `fn_a.docx` and the same file with one body word changed. Measure: `H --case FIN1-fn` checks the output for:
  - `word/comments.xml` exists;
  - `word/footnotes.xml` has 1 `commentReference`;
  - `jubarte validate` exits 0.

  On `main`: 0 comment parts and 0 anchors.
- [ ] **AC2:** Same check for a comment anchored in a header. Measure: `H --case FIN1-hdr`. On `main`: the anchor survives and the comments part is gone.
- [ ] **AC3:** A comments part named `word/comments2.xml` is carried. Measure: `H --case FIN5` checks that the body has 2 `commentReference` and that `validate` reports no findings. On `main`: 0 anchors and 2 warnings.
- [ ] **AC4:** With a renamed `commentsExtended1.xml`, every `w14:paraId` in the comments part has a matching `w15:paraId` in the aux part. Measure: `H --case FIN7` does a set comparison. On `main`, `0000000B` is missing.
- [ ] **AC5:** `accept` exits 0 and writes a file on `h1_celldel_no_tcpr.docx` and on `h2_gridcol_universal.docx`, and `reject` does the same on `h2b_gridcol_now.docx`. For the gridCol cases, a typed refusal (exit 1 or 2) is also acceptable. Measure: `H --case FIN3`, `--case FIN4-accept` and `--case FIN4-reject`, which check that the exit code is not 101. On `main` all three exit 101.
- [ ] **AC6:** `accept` on `ov_gridspan.docx` refuses with a typed code, or writes a `gridSpan` between 1 and 63. Measure: `H --case FIN2` checks for no negative `w:val` anywhere in `document.xml`. On `main` it writes `-2147483648`.
- [ ] **AC7:** `compare ov_a ov_b` writes no negative `w:id`, or refuses with `ID_SPACE_EXHAUSTED`. Measure: `H --case FIN6`.
- [ ] **AC8:** Every move range id stays paired after renumbering. Measure: a unit test on `fix_up_revision_ids` with a shared id. Each `*RangeEnd` must equal its own start's new id.
- [ ] **AC9:** `validate hd2_a.docx` exits 0, and `validate` of the `main`-built FIN1 header output reports `COMMENT_ANCHOR_ORPHAN`. Measure: `H --case FIN11`.
- [ ] **AC10:** The redline golden suite is unchanged apart from fixtures with story comments, which must now carry those comments. Measure: the existing suite, with its diff reviewed.
- **Severity depends on `W-FNCOMMENT`.** Arthur doubts that Word lets you comment inside a footnote, and a WPS Office help page agrees with him. If Word on both platforms refuses, FIN1 drops from S1 to S3: the input then needs another producer, as the header case already does. The layer stays in the stack either way, because the header case writes a dangling `commentReference`.
- [ ] **AC11 `WORD-MANUAL`:** open the AC1 output. The footnote comment must show in the comments pane, with no repair prompt. The footnote comment must show in the comments pane, with no repair prompt.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/08a-accept-comments` on 08. **Reviewer:** G. The finder was M, so M does not review this layer.

---

### Task 9: Compare complexity on repeated content (D6)

**Files:**
- `lcs/correlated_hashes.rs:155-199`: add the interior-run skip that `common_run.rs` has.
- `lcs/common_run.rs:261-283`: fix the skip so it covers the first row and column of a run. glm's report has the details.
- Add a work counter with a cap. Past the cap, fall back to the patience/anchor diff, which is still correct but coarser.

**Acceptance criteria:**
- [ ] **AC1:** For N = 400, 800, 1600 and 3200 repeated paragraphs, the time grows at most about 4× per doubling. Measure: `uv run scripts/bench_repeat.py` prints the ratios and asserts they are at most 5. On `main` the times are 0.2 / 1.1 / 7.4 s, a ratio of about 6.7×.
- [ ] **AC2:** 10,000 duplicate paragraphs complete in under 10 s on a release build. Measure: `H --case D6-10k`.
- [ ] **AC3:** The redline golden suite is byte-identical, which proves the skip does not change any results. Measure: the existing suite.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/09-lcs-complexity` on 08a. **Reviewer:** K, or G if K is unavailable.

---

### Task 10: Render work budget, part A: tables, tabs, lists, wrapping and geometry (D2, D3, D4, D5, D22)

**Files:**
- `crates/jubarte-render/src/convert/table.rs:665`: clamp the span to the grid width.
- `layout.rs:3752`: compute the leader count from the clamped visible width, never from the raw position.
- `lists.rs:88`: limit `ilvl` to 0..=8, and search the existing keys instead of looping over `0..ilvl`.
- `wrap.rs:1022`: replace the suffix re-measure with a running prefix sum.
- `styles.rs:1973`: compose geometry with checked or saturating `f64` math, then refuse anything non-finite.
- Introduce a `RenderBudget` struct, threaded from `InputLimits`.

**Acceptance criteria:**
- [ ] **AC1:** `H --case D2` (`gridSpan=2e9`), `--case D3` (tab at 2e9 with a dot leader) and `--case D4` (`ilvl=4e9`) each PASS within 10 s and 512 MB. On `main` each runs past 30 s, and D2 and D3 exceed 1.3 GB.
- [ ] **AC2:** 20k words in one paragraph converts in under 1.5 s, and the 5k→20k ratio is at most 5×. Measure: `scripts/bench_wrap.py`. On `main`: 0.63 / 2.08 / 6.81 s.
- [ ] **AC3:** The extreme-margins fixture produces a PDF with no `inf` or `nan` tokens, which `qpdf --check` accepts. Measure: `H --case D22`, then `qpdf --check out.pdf`.
- [ ] **AC4:** The render golden PDFs are unchanged, measured by a pixel diff below the existing threshold. Measure: the existing render regression suite.
- [ ] **AC-FIN12:** `jubarte accept` **without** `-q`, on a document carrying `gridSpan=2147483647` and a `w:cellDel`, finishes within 10 s and 512 MB. The confirmation view goes through the same budget. Measure: `H --case FIN12`, which runs with no `-q`. On `main` it reaches 9.6 GB RSS within 8 s.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/10-render-budget-a` on 09. **Reviewer:** G.

---

### Task 11: Render work budget, part B: fonts, metafiles, altChunk, JPEG (D9, D10, D11, D12, D13, D23)

**Files:**

| File | Change |
|---|---|
| `font_table.rs:224` | Share font payloads through `Arc<[u8]>`, keyed by part name. |
| `pdf.rs:1442` | Drive the cmap subset from the codepoints actually used, never by enumerating the font's ranges. |
| `pdf.rs:1470` | Use checked `u16` arithmetic; above 8190 segments, fall back to format 12. |
| `metafile.rs:609` | Bound string reads by the record size. |
| `altchunk.rs:490` | Clamp `colspan` and `rowspan` to 1000 and add a cumulative cell budget. |
| `shape_paint.rs:714` | Run the JPEG through a header parse that checks SOF, size and components; on failure, use a placeholder or the decode path. |

**Acceptance criteria:**
- [ ] **AC1:** Each of `H --case D9-256`, `D10`, `D11`, `D12`, `D13` and `D23` passes within 10 s and 512 MB.
- [ ] **AC2:** The `D11` output has a `/FontFile2` whose cmap parses with an independent tool. Measure: `uv run --with fonttools python -c "..."` loads the extracted font and its cmap length equals the actual table size.
- [ ] **AC3:** The `D23` output renders without decoder errors. Measure: `mutool draw -o /dev/null out.pdf 2>&1 | grep -ci error` prints 0.
- [ ] **AC4:** The render golden suite is unchanged.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/11-render-budget-b` on 10. **Reviewer:** C.

---

### Task 12: Legacy `.doc` reader budget and fidelity (D7, D8, DL12)

**Files:**
- `crates/jubarte-markdown/src/legacy_doc.rs` `FkpIndex::new`:
  - de-duplicate page numbers;
  - put a cap on total runs, tied to `max_story_units`.
- `:1136-1213`: parse each `Prc` once and cache the modifier by index.
- `:612`: don't `trim()`. Preserve edge spaces and a trailing `0x0B` as a hard break (`\` + newline in Markdown, `<w:br/>` in the docx).
- `src/bin/jubarte.rs:3438`: `read` on a `.doc` checks the OLE signature for its hint and does not parse the file.

**Acceptance criteria:**
- [ ] **AC1:** `fkp.doc` (6.5 MB) converts in under 3 s and under 300 MB of RSS. Measure: `/usr/bin/time -l jubarte convert fkp.doc` through `H --case D7`. On `main`: 2.13 GB and 14.5 s.
- [ ] **AC2:** `prc.doc` (4.9 MB) converts in under 1 s. Measure: `H --case D8`. On `main`: 6.2 s.
- [ ] **AC3:** `jubarte read fkp.doc` returns its hint in under 0.5 s. Measure: `H --case D7-read`.
- [ ] **AC4:** `Hello` followed by a `0x0B` converts to a docx containing a `<w:br/>`, and `"  lead  "` keeps its spaces. Measure: `H --case DL12`, plus a grep on `document.xml`.
- [ ] **AC5:** The three files in `tests/fixtures/legacy/*.doc` produce unchanged Markdown, except for the DL12 whitespace. Measure: a golden diff.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/12-legacy-doc` on 11. **Reviewer:** M.

---

### Task 13: Markdown apply aligns against the right document (DL2, DL3, DL4, DL13)

**Files:**
- `crates/jubarte-edit/src/markdown/patch.rs:221`: map accepted-view indices back to original-document positions through the settlement map. Never index the original directly.
- `:726-730`: keep empty cells as positional placeholders.
- `:588` and `:697-703`: allow insertion into the empty source, or return `Err(EMPTY_TARGET)`; never return a silent Ok.
- `crates/jubarte-markdown/src/markdown/write.rs` `row_columns`: use pulldown-cmark's pipe rule.

**Acceptance criteria:**
- [ ] **AC1:** Each of the three DL2–DL4 probes in `../edit-probe` either gives the expected document or returns `Err`. After accept, the paragraph texts must equal the Markdown paragraphs. Measure: a black-box `crates/jubarte-edit/tests/md_apply_alignment.rs` plus the `edit-probe` binary. On `main` all three return Ok and are wrong.
- [ ] **AC2:** Property test: for a random tracked document D and a random Markdown M, if apply returns Ok, then `accept(apply(D, M))` renders to M. Measure: a proptest with 1,000 cases, recording that it fails on `main`.
- [ ] **AC3:** `| a\\|b | c |` with a 3-column delimiter is written as a paragraph, the same as pulldown-cmark. Measure: `H --case DL13`.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/13-md-apply` on 12. **Reviewer:** G.

---

### Task 14: Edit and id hardening (DL7, DL8, DL10, D16, D17, D19, D20, F7)

**Files:**
- `edit/whole.rs:91-123`: track the bookmark ids this transaction created and remove only those.
- `dom/ids.rs:453-470`: story ids can never parse as a body id (give them a prefix, or use the full form when they collide).
- `v2_apply.rs:255`: seed the revision-id allocator from the maximum id across the original document plus the settled one.
- Use `checked_*` arithmetic and a typed `ATTR_OUT_OF_RANGE` at:
  - `sections.rs:246`, `sections.rs:252`
  - `notes.rs:108`
  - `whole.rs:72`
  - `structural.rs:84`
  - opc `numbering.rs:104`
- `locating.rs:255`: index anchors once.
- `unified.rs:1474`: incremental wrapping.
- `unified.rs:234-260`: track line positions.
- **Overflow checks in release (Arthur, 2026-11-25: assess first).** This step comes before anything else in this layer, and nothing is enabled without Arthur's yes on the numbers:
  - [ ] Run the criterion benches (`cargo bench`, the CodSpeed set now on `main`), `scripts/bench_repeat.py` and `scripts/bench_wrap.py` twice each: with the default profile, and with `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true`.
  - [ ] Put the per-bench deltas (median and worst case) in a table in the issue.
  - [ ] Arthur decides. If yes, set `overflow-checks = true` in `[profile.release]` in this layer. If no, the checked arithmetic below is the only guard, and the issue records why.

  The case for it: the inspection found five silent wraps in release builds (DOC2, FIN2, FIN6, D16, D17). Every one of them produced a wrong id or span with no error.

**Acceptance criteria:**
- [ ] **AC1:** A user bookmark named `_jubarte_whole_customer` survives a whole replace. Measure: `H --case DL7`, which counts `bookmarkStart` elements in the output.
- [ ] **AC2:** For every story name in `{p0, p1, p12, t0, cc0}`, `paragraph_place(paragraph_id(story, 0))` round-trips, and `jubarte read` on the `word/p12.xml` fixture prints distinct ids. Measure: `H --case DL8`.
- [ ] **AC3:** The five D16 extremes and the D17 one each give a typed error with no panic, on both a debug and a release build. Measure: `H --case D16-*` and `H --case D17`, using the debug binary, which has overflow checks.
- [ ] **AC4:** A V2 plan that settles `r0` and then inserts never emits a `w:id` that collides with an id in the source. Measure: `H --case DL10` checks that output ids are unique across all revision elements.
- [ ] **AC5:** The 10k-repeat anchor search and the 100k-line unified patch each finish under 2 s. Measure: `H --case D19` and `H --case D20`.
- [ ] **AC6:** Unified hunk headers for repeated text match the line numbers `diff -u` gives. Measure: `scripts/unified_vs_diff.sh`.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/14-edit-ids` on 13. **Reviewer:** C.

---

### Task 15: CLI safety (DL6, DL11, D15, F13)

**Files:**
- `src/bin/jubarte.rs`:
  - a single `refuse_output_is_input(inputs, output)` that compares canonicalized paths *and* (dev, inode), called from every writing command;
  - `--in-place` opens the source with `O_NOFOLLOW`, or resolves it once and commits to the resolved path, re-checking (dev, inode) at commit;
  - `--pages` ranges are clamped to 100,000.
- `edit_template.rs:385`: normalize the quiet flags before template parsing.

**Acceptance criteria:**
- [ ] **AC1:** `compare a.docx b.docx -o a.docx --force` is refused with `OUTPUT_IS_INPUT`, and the sha256 of `a.docx` is unchanged. A hardlink and a symlink to `a.docx` are also refused. Measure: `H --case DL6`, `DL6-hardlink` and `DL6-symlink`.
- [ ] **AC2:** The symlink swap at the staged hook leaves `A` unmodified, and the command fails. Measure: `H --case DL11`, using `JUBARTE_TEST_PUBLICATION_HOOK` with a debug build.
- [ ] **AC3:** `--pages 1-18446744073709551615` exits with a usage error in under 0.1 s. Measure: `H --case D15`.
- [ ] **AC4:** The `-q` and no-`-q` variants of a malformed template give the same exit status and envelope shape. Measure: `H --case F13`, which compares the JSONL with `jq`.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/15-cli-safety` on 14. **Reviewer:** M.

---

### Task 16: Render fidelity (F1–F6, F9-doc)

**Files:**

| File | Change |
|---|---|
| `layout.rs:7893` | Reserve the repeated-header height before splitting a row. |
| `wrap.rs:1182` | Include tracking in measured advances. |
| `styles.rs:2067` | Support N columns, or refuse with `UNSUPPORTED_LAYOUT`. Delete the test that blesses the truncation. |
| `pdf.rs:466` | Honor OS/2 `fsType`: no subsetting means embed the full font, bitmap-only means don't embed outlines, and restricted means don't embed and use a fallback. |
| `pdf.rs:1699` | For glyphs shared by several codepoints, emit distinct CIDs or `/ActualText`. |
| `metafile.rs:1000` | A null brush means no fill. |

For F9, use the result of the `W-MOVE` check below, run in Word for Mac and Word for Windows:
- **Both write `w:t` inside `w:moveFrom`:** the code is right. Fix the `produce.rs:37-41` doc and its §17.3.3.7 citation.
- **Both write `w:delText`:** change `produce.rs:1174` and `:2243-2246`.
- **They differ:** follow `WordPlatform`. The comparer already has a Mac and a Windows mode.

**Acceptance criteria:**
- [ ] **AC1:** On the 3-page repeated-header fixture, no glyph's bounding box falls below the bottom margin. Measure: `pdftotext -bbox` plus `scripts/check_margins.py`.
- [ ] **AC2:** With tracking at 200, every line's extent is at most the available width, and every character is present. Measure: the same script.
- [ ] **AC3:** Five columns give five distinct x-bands of text, or a refusal. Measure: `pdftotext -bbox` clustering.
- [ ] **AC4:** With `fsType=0x0104`, the embedded `glyf` table is the same size as the original. Measure: a fonttools comparison.
- [ ] **AC5:** `pdftotext` on the U+F001/U+FB01 fixture returns both codepoints, in either order. Measure: `pdftotext out.pdf - | xxd`.
- [ ] **AC7 (F9):** For each `WordPlatform`, a test asserts that the text element inside `w:moveFrom` matches what that Word wrote in `W-MOVE`, and that the `produce.rs` doc says the same. Measure: `cargo nextest run -E 'test(move_from_text)'`, plus `rg -n 'delText' crates/jubarte-redlines/src/comparer/produce.rs` agreeing with the recorded result.
- [ ] **AC6:** On the EMF null-brush fixture, the interior pixel is the background colour. Measure: `mutool draw -o p.png`, then a pixel sample.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/16-render-fidelity` on 15. **Reviewer:** K, or G if K is unavailable.

---

### Task 17: Binding and CI quality gates (Q1–Q6, F14, D21)

**Files:**
- `ci.yml`, new jobs:
  - `mcp-ui` (`pnpm install --frozen-lockfile && pnpm vitest run`, then rebuild the card and `git diff --exit-code` the tracked artifact);
  - `python-rust-tests` (fix the linking with `pyo3/auto-initialize` or a test feature);
  - `bindings-deny` (run `cargo deny check` in each binding workspace);
  - `bindings-coverage`, with a floor.
- `scripts/coverage_gate.py`: exclude `tests/` and `**/tests/**` so the denominator matches `codecov.yml`.
- `deny.toml`: version-pinned `skip`s.
- `jubarte-wasm`:
  - set the default budget below 3 GiB;
  - map an OOM to a typed error by checking `memory.grow` headroom before large allocations;
  - use a single error shape.
- `jubarte-rust-inproc/src/main.rs:73-88`: length-prefixed or JSON protocol.

**Acceptance criteria:**
- [ ] **AC1:** On a throwaway branch, a deliberately failing vitest test in mcp-ui turns CI red. Measure: the job's status via `gh run view`.
- [ ] **AC2:** `coverage_gate.py` reports the same percentage as Codecov, within 0.5 pp, for the same lcov file. Measure: run both on one CI artifact.
- [ ] **AC3:** `cargo deny check` passes in all four workspaces. Measure: `scripts/security-check.sh`, which now loops over them.
- [ ] **AC4:** The wasm diff of the 11.6 GiB corpus pair throws a typed `BUDGET_EXCEEDED` instead of trapping. Measure: `node jubarte-wasm/cli/bin/jubarte-redlines.mjs diff big_a big_b` exits with that code.
- [ ] **AC5:** The inproc worker handles `/tmp/a b/c.docx`. Measure: `H --case Q6`.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/17-binding-gates` on 16. **Reviewer:** G.

---

### Task 18 (last): Differential fuzzing and hostile seeds (X1, X5), then wait for CI

**Files:**
- `fuzz/fuzz_targets/xml_differential.rs`: the same bytes go through `validate_xml` and `parse_xdocument`; the target asserts they agree on accept/refuse, and that the serializer's output re-parses to the same tree.
- `fuzz/fuzz_targets/package_roundtrip.rs`: if `admit` accepts the package, then compare(x, x) is valid, convert finishes within budget, and `validate` of every output reports no errors.
- Copy `tests/hostile/out/*` into `fuzz/corpus/*` as seeds.
- A nightly CI job runs each target for 10 minutes.

**Acceptance criteria:**
- [ ] **AC1:** On `main`, a 5-minute run of `xml_differential` finds a disagreement: the X1 bug. Measure: `cargo +nightly fuzz run xml_differential -- -max_total_time=300` produces a crash file, recorded as RED. After Tasks 4 and 5 it runs 30 minutes clean.
- [ ] **AC2:** `package_roundtrip` runs 30 minutes on the hostile seed corpus with no crash, no timeout and no OOM. Measure: the same command with `-rss_limit_mb=1024 -timeout=10`.
- [ ] **AC3:** `H --all` reports every case PASS. Measure: `H --all` exits 0. This is the full green baseline against Task 1's red one.
- [ ] **AC4:** After `gh stack push`, CI is green on every layer, waiting at most 10 minutes with 60 s polls. If a runner is blocked (billing), record that, and the local suite plus `H --all` stand as the evidence.
- [ ] **AC5:** Then handle the PR comments one at a time, per `conejo-merge`.

**Checklist:**
- [ ] Issue filed on `arthrod/jubarte`; the body's **first line** is `@coderabbitai plan`
- [ ] RED: every AC measurer run on this layer's base; output pasted in the ledger
- [ ] Failing test written in the crate
- [ ] Implemented
- [ ] GREEN: every AC measurer passes; output pasted in the ledger
- [ ] Local suite green: `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`
- [ ] Committed with the trailer; `gh stack add` (first time) or `gh stack push`
- [ ] Reviewer ran the measurers and reported their output
- [ ] `WORD-MANUAL` rows handed to Arthur (they stay `PENDING-WORD` until he runs them)
- [ ] Issue closed when the layer lands

**Stack:** `harden/18-differential-fuzz` on 17. **Reviewer:** M, plus a final whole-stack review by C.

---

## Deliberately not in this stack

- **Single XML parser** (merging `validate_xml` into `parse_xdocument`). **Arthur, 2026-11-25: decide after checking the data.** Task 18's differential target produces that data: the count and kinds of disagreements over 30 minutes. Its AC1 output goes to Arthur. If he says yes, it becomes its own plan.
- **`compare_bodies` / `produce_document` dead public surface (F10, Q8 and the env lock).** Deprecate first, then remove in 0.21. That is an API decision for Arthur. Until then, Task 8's checked pairing already makes it fail loudly instead of losing data.
- **Reviewer reports:** all are in. `doc.md` became Task 5A. `redlines-finalize.md` became Task 8A, plus Task 10 AC-FIN12.

## Execution order rationale

1. **Task 1 comes first.** It is the measurer for most of what follows, so it has to exist before anything else can go red-then-green.
2. **Tasks 2–5A come next.** They cover the supply chain, Word validity, the container, and scrub privacy: the S1 items that affect every user.
3. **Tasks 6–15 follow,** ordered so that layers touching the same files sit next to each other. That keeps `gh stack rebase` conflicts local.
4. **Tasks 16–17 are lower severity.** They can be split into a second stack if the first one gets too tall to review.
5. **Task 18 is the CI wait.** Its fuzz targets also check whether the earlier layers hold together.
