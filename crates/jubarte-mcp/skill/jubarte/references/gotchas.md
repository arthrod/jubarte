<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Gotchas

## Read exactness

- Copy anchors from `read` output; do not retype. Smart quotes, non-breaking
  spaces, tabs (`\t`), and Symbol bullets (U+FFFC) are literal.
- A bare number (`12`) is refused; use the settled spelling (`p12`, `r12`,
  `c12`). Ids need no quotes in bash, zsh, or csh.
- `read --json` and `read --for-edit` keep validity counts even under `-q`.

## Plans that get refused

- `find` must occur exactly once per paragraph without `occurrence`.
- A range crossing a tab, break, field, hyperlink, or content control in
  the source is refused; edit the words on either side. A changed word
  inside a link or field refuses a `rewrite` too.
- Two inserts at the same position keep plan order; a replace plus an
  insert inside its range is `OVERLAPPING_EDITS`.
- `delete_paragraph` refuses section-break paragraphs and single-paragraph
  table cells. `merge_paragraphs` refuses section breaks and non-plain
  followers; do not touch the merged paragraph otherwise in the same plan.
- `insert_table` anchors on a body paragraph outside any table; ragged
  rows or a `widths_dxa` count mismatch is `INVALID_EDIT`.
- `redact` fails closed: `REDACTION_LEAK` names the parts (never the
  text) when the text survives anywhere in either output. Redact every
  copy in the same plan; a short `find` can match an attribute value.
- `settings` writes `word/settings.xml` in both outputs alike (not a
  revision); two `settings` in one plan is `OVERLAPPING_EDITS`. It takes
  no password.
- Under `"existing_revisions": "keep"`, replacing or deleting the words
  of another author's insertion succeeds (verified: `--dry-run` exit 0,
  status `ok`, for both its author and another author), but do not delete,
  merge, or reformat a paragraph whose mark or properties they changed,
  nor fill a control until the tracked emitter handles fills; resolve or
  accept/reject those first. Also pair
  `insert_toc` with top-level `"update_fields": true` only on a clean
  file; under `keep`, `update_fields` is refused and `insert_toc` alone
  is tracked as an insertion.
- A `delete_paragraph` comment lives on the deleted text in the redline
  only. Comments on inserted runs are in the file; the current renderer
  paints balloons for comments on inserted paragraphs but not yet for
  comments inside inserted runs.
- Comments on another author's text are allowed and noted; accepting or
  rejecting their changes, or deleting, rewording, resolving, or
  reopening their comments, needs a reply instead when `"others": "keep"`.
- `accept`/`reject` keep both sides of a move together; a change whose
  `inside` holder is resolved away goes with it. Accepting a deleted
  paragraph mark joins it to the next paragraph, as Word does.
- `convert --track-changes accept|reject` and `accept`/`reject` offer
  `--keep-nested-comment` (default off). Offer it when removing a revision
  would remove an entire comment anchor and its replies: it keeps the
  thread on an empty untracked anchor at the removed text's position
  instead of dropping it. Partial overlaps keep the existing behavior. A
  kept thread reads `kept c0 and its reply c1 on an empty anchor in p1`,
  so the report confirms the preservation.
- Without `--skip-failed`, operations apply all or none. With it, each
  passing operation lands, failed ones and their groups are left out, and
  the remaining failures in `PLAN.failed.json` still need fixing on the
  output before the requested edit is complete.

## Verification

- Page count is the renderer's layout, not Word's; treat a one-page
  difference as possible on dense documents. Compare against Word with
  `--revisions word` (Word's own markup); the default `conventional`
  style (red strike, blue underline, green moves) is easier to read.
- `--report` lists every font and whether it was substituted;
  `--fail-on-substitution` turns that into exit 4 for CI.
- A `validate` audit finding's `location` is the paragraph id to edit.
  `validate --rules a11y,style,structure --strict` fails on warnings too.
- Parse/schema refusals may leave stdout empty; read stderr for the
  reason. Execution refusals report on stdout; plan-level refusals may
  have no operation.
- Keep the original the user gave you (`cp contract.docx
  contract.orig.docx`) and validate against it.
- `check` in this build only runs `--expect` contracts whose
  `source.sha256` names the file's own bytes.
- `jubarte accept review/redline.docx -o check.docx` then `jubarte read
  check.docx` must show the text of `jubarte read review/clean.docx`. That
  is the accepted-output consistency check: it confirms the two outputs
  agree, not by itself that every edit was tracked. An untracked
  modification present in both outputs would also agree, so assess
  tracked-edit provenance separately: validate the redline against the
  preserved original and the intended author
  (`jubarte validate review/redline.docx --original contract.orig.docx
  --author Claude`). Under `existing_revisions: keep`, accept only your
  own changes (`jubarte accept review/redline.docx --author Claude -o
  check.docx`, the author the plan names).
- `validate --original --author` also fails on another author's comment
  you deleted, reworded, resolved, or reopened, and on a comment or reply
  not signed with `--author` (`FOREIGN_COMMENT`).

## Slim builds and fonts

- Reading, editing, comparing, and validating need no fonts. Page layout
  does: an edit plan with `update_fields: true` pages the document and can
  fail with `FONT_UNAVAILABLE`; `read` without `--no-page-markers` tries a
  layout and falls back to estimated page markers; PDF/PNG rendering uses
  an open substitute for a missing family and refuses one it has none for.
- `$JUBARTE_FONT_DIR`, when set, overrides the platform directory (no
  fallback between them): macOS `~/Library/Application Support/jubarte/fonts`,
  Windows `%APPDATA%\jubarte\fonts`, Linux `$XDG_DATA_HOME/jubarte/fonts`
  or its fallback (`~/.local/share/jubarte/fonts`). A read never fails
  for want of a font, but its page markers can then be estimates. `read
  --no-page-markers` leaves the markers out, yet still lays the document
  out to count its pages when the file caches no page breaks.
- `jubarte doctor` (`--json`; over MCP, `docx_doctor`) says what this
  build can draw with: whether the fonts are compiled in (`embedded`), the
  folders searched, and the open substitute families and styles found or
  missing. The slim build has no embedded fonts: a render that needs a face
  no source has exits 1 with `FONT_UNAVAILABLE` and writes nothing. Install
  the family or its substitute (Carlito, Liberation), or point
  `JUBARTE_FONT_DIR` at a folder that holds one. Reading, editing (except
  `update_fields`), comparing and validating need no font.
