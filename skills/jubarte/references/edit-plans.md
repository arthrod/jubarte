<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Edit plans

A plan is JSON: `schema_version`, `source_sha256` (the `sha256:` line of
`jubarte read`), `author`, optional `date`, and `operations`. Operations
apply all or none, without `--skip-failed`: anything ambiguous fails the
whole plan and nothing is written. With `--skip-failed`, every operation
that passes is applied; the ones that fail, and every operation of their
`group`, are left out, the run exits 0 when at least one operation landed,
and the failed ones go to `PLAN.failed.json` (`FILE_plan.failed.json` for
operation flags): a plan to fix and run on the output. Parse or schema
failures may leave stdout empty: read stderr. Execution reports name the
operation when one applies; plan-level refusals name none. Refusal codes:
`ANCHOR_NOT_FOUND`, `AMBIGUOUS_ANCHOR` (with the match count),
`OVERLAPPING_EDITS`, `UNSUPPORTED_STRUCTURE`, `UNSUPPORTED_IMAGE`,
`STALE_SOURCE`, `EXISTING_REVISIONS`, `REVISION_CONFLICT`,
`UNKNOWN_CHANGE`, `AMBIGUOUS_CHANGE`, `PARAGRAPH_RESOLVED`,
`UNKNOWN_COMMENT`, `COMMENT_NOT_IN_BODY`, `COMMENT_NOT_YOURS`
(`COMMENT_NOT_YOURS` on the CLI too), `CHANGE_NOT_YOURS`,
`REDACTION_LEAK`, `UNSUPPORTED`, `INVALID_PLAN`, `INVALID_EDIT`,
`LOCKED_CONTROL`, `UNKNOWN_STYLE`, `AUTHOR_REQUIRED`, `OUTPUT_EXISTS`,
`NO_CHANGES_REQUESTED`. Use `--dry-run` to preview. A group that shares a
`group` name stands or falls together under `--skip-failed`; without it a
group changes nothing extra.

## Selectors

An id as `read` prints it: `p12`, `header1.p0`, `footnotes.p2`,
`t0.row1.cell2`, `c5.text` (the text a comment covers). Or `{"index": N}`,
`{"starts_with": "..."}`, `{"contains": "..."}`; the last two must match
exactly one paragraph. Those three search the body unless they name a
story: `{"story": "footer1", "contains": "Page"}`. The expired
`"body:p:12"` spelling is refused; use the settled spelling (`p12`, `r12`,
`c12`). A bare `12` is refused the same way.

`find` must occur exactly once in the paragraph unless `occurrence`
(1-based) picks one; overlapping occurrences count (`aa` occurs twice in
`aaa`). A range crossing a tab, break, field, hyperlink, or content
control in the source is refused (`UNSUPPORTED_STRUCTURE`); edit the words
on either side. Tabs and line breaks are accepted in new text on this
binary: `replacement`, `text`, and rewrite text carrying `\t` or `\n`
pass `--dry-run` with status `ok` (verified on 0.20.0). Two inserts at the
same position keep plan order; a replace and an insert inside its range
conflict (`OVERLAPPING_EDITS`).

## Top-level revision policy

`resolve_revisions` is not an operation kind. It is top-level plan policy,
beside `operations`, selecting which existing revisions to settle before
the new edits apply:

```json
{
  "schema_version": 1,
  "source_sha256": "<the sha256: line of jubarte read>",
  "author": "Claude",
  "existing_revisions": "keep",
  "resolve_revisions": {"accept": {"ids": ["r12"]}, "reject": {"authors": ["Bob"]}},
  "operations": [
    {"kind": "replace", "paragraph": "p1", "find": "his or her", "replacement": "their"}
  ]
}
```

`{}` selects every change and an empty list none. Both sides of a move
resolve together; a change whose `inside` holder is resolved away goes with
it. The changes `resolve_revisions` leaves still follow
`existing_revisions`. To keep some of them instead, list them with
`jubarte changes FILE` (one change per line: `r12`, kind, target, author,
paragraph, text; `--json` prints the same short `id`, also in `ref`, plus
`inside`) and resolve a selection: one change with
`jubarte edit FILE -p r12 --accept` (or `--reject`), several with
`jubarte accept FILE -o OUT --id r12 --author "Ann"` (flags repeat, a
change must match every flag).

Existing revisions: when `summary.revisions > 0` the plan needs
`"existing_revisions"`: `"keep"` tracks your edits beside theirs (what
Word does when you type on a received redline), `"accept"` or `"reject"`
flattens first and reports `base_sha256`; the default refuses. Under
`keep`, text edits inside another author's insertion succeed: replacing
or deleting the inserted words passes `--dry-run` with exit 0 and status
`ok` for both its author and another author (a same-author reword folds
into the insertion; another author's splits it, reported as
`split_revisions`). What stays refused under `keep` is deleting, merging,
or reformatting a paragraph whose mark or properties they changed, and
filling a control until the tracked emitter handles fills; resolve those
changes first with `resolve_revisions` or `edit -p r12 --accept`.

## Operation kinds

- `replace` (`find` + `replacement`, optional `format`, `whole`,
  `occurrence`). Without `whole` or `format`, only the words that differ
  are edited, so the rest keeps its runs and formatting; words that all
  change are one change, and a kept word between two changed spans splits
  them. A character the document has where `replacement` carries a plain
  look-alike stays (a curly quote, a non-breaking space). To change only
  a quote's style, use `"whole": true`. `whole: true` shows the old text
  deleted and the new text inserted, as typing over a selection would.
  When the comparer cannot regroup a long replacement, the operation stays
  word-level and its report line carries a `message` saying why; the `ctx`
  field in the report shows exactly what you asked for. A replace that
  changes nothing reports a `message` saying so.
- `insert` (`after` | `before` | `position: start|end`, plus `text`).
  Inserted text takes the formatting of the run it lands in: `after` and
  `end` extend the preceding run, `before` and `start` join the following
  one. To insert bold or highlighted text, give the operation a `format`
  (`{"bold": true}`, `{"highlight": "yellow"}`); only the new text
  changes. `replace` and `insert` take `format` (`bold`, `italic`,
  `underline`, `highlight`, `font`, `size_pt`, `color` as `FF0000` or
  `auto`, `strike`, `caps`): only the new text changes.
- `delete` (`find`, optional `occurrence`). Deletes the anchor's text.
- `comment` (`find` optional: whole paragraph; `through` covers every
  paragraph from `paragraph` to that one; `text` required). Comments on
  inserted text sit inside the insertion in the redline (Word shows them
  normally). An operation may attach a `comment` directly to the changed
  text (`replace`, `insert`, `insert_paragraph` take an optional
  `comment`); it is anchored to the new words:
  `{"kind": "replace", "paragraph": "p0", "find": "hello",
  "replacement": "hi", "comment": "see note"}` passes `--dry-run` with
  exit 0 and status `ok` (verified on 0.20.0).
- `reply_comment` (`comment_id`, `text`), `resolve_comment`
  (`comment_id`, `done` default true; false reopens), `edit_comment`
  (`comment_id`, `text`; keeps the comment's author), `delete_comment`
  (`comment_id`; replies and anchors go with it). Acting on another
  author's comment is allowed and noted. Deleting your own comment whose
  thread holds a foreign reply is allowed by default (the report notes the
  deleted reply, e.g. `c1 is by "Bob"; their reply was deleted with c0`)
  but refused under `"others": "keep"` (`COMMENT_NOT_YOURS`, exit 3:
  `deleting c0 deletes c1, a reply by "Bob"` — resolve the thread instead).
  `resolve`, `restore`, `strike`, `comment`, and `reply` stay available
  there. `"others": "keep"`
  (`--keep-others`, `JUBARTE_KEEP_OTHERS=1`) refuses deleting, rewording,
  resolving, or reopening their comment (`COMMENT_NOT_YOURS`): reply
  instead. The same guard refuses accepting or rejecting their tracked
  changes (`CHANGE_NOT_YOURS`): restore a deletion, strike an insertion,
  or comment. `"rewrite_others_comments": true` is accepted and ignored;
  it does not decide anything.
- `insert_paragraph` (`runs` with `bold`/`italic`/`underline`/`highlight`;
  copies the anchor's paragraph properties, or those of the paragraph
  `like` selects; optional `comment`). `position: before|after`.
- `delete_paragraph` (optional `comment`, kept on the deleted text in the
  redline only; the clean copy has no paragraph to hold it). Refuses a
  paragraph carrying a section break or the only paragraph of a table
  cell. When an identical paragraph sits next to it, the comparer may
  delete the twin instead, so the plan is refused
  (`UNSUPPORTED_STRUCTURE`) rather than leave the comment on text that
  stays.
- `format_paragraph` (`style` id or name, `alignment`
  `left|center|right|justify`, `line_spacing` such as `1.15`,
  `space_before`/`space_after` in points). A tracked property change: the
  redline keeps the old style, alignment, and spacing for reject. Unknown
  styles are refused with `UNKNOWN_STYLE` and the list of defined style
  ids.
- `fill_control` (names a `control`, takes exactly one value):
  `{"kind": "fill_control", "control": {"tag": "Name"}, "text": "..."}` /
  `{"alias": "Country"}` + `choice` / `"p3.cc0"` + `checked: true` /
  + `date: "YYYY-MM-DD"`. `control` is an id from `read --json`'s
  `controls`, or `{"tag": ...}` / `{"alias": ...}`; it must match one
  control. The field-to-control-kind contract:
  | Field | Control kinds | Notes |
  |---|---|---|
  | `text` | text, rich-text, combo-box | display text is written |
  | `choice` | drop-down, combo-box | a list item's value or display text; the display text is written; a choice outside the list is `INVALID_EDIT` and names the allowed values |
  | `checked` | checkbox | written with Word's glyph |
  | `date` | date picker | `YYYY-MM-DD`, in the control's own date format, with English month and day names; anything else is `INVALID_EDIT` |
  Each `fill_control` takes exactly one value field. Concrete operations
  (each passes `--dry-run` with exit 0 and status `ok` on 0.20.0):
  `{"kind": "fill_control", "control": "cc3", "choice": "One"}` (a list
  item's value),
  `{"kind": "fill_control", "control": "cc2", "checked": true}`,
  `{"kind": "fill_control", "control": "p0.cc0", "date": "2026-10-02"}`.
  The control keeps its tag, alias, and lock; the placeholder flag goes, as
  when a person types into it. A block-level control becomes one paragraph
  with its first paragraph's properties. In the redline the fill shows as
  tracked text without the control around it: the comparer unwraps controls
  in changed paragraphs, as Word Compare does. Bookmarks and comment
  ranges inside a control survive the fill around the new text.
  `LOCKED_CONTROL` when the control's content is locked;
  `UNSUPPORTED_STRUCTURE` for picture, group, repeating-section, and
  building-block controls, controls around table rows or cells, and
  controls holding a footnote, endnote, or comment reference. Under
  `"existing_revisions": "keep"` a fill is refused
  (`UNSUPPORTED_STRUCTURE`) until the tracked emitter writes fills; accept
  or reject the existing revisions first. Do not edit or delete a paragraph
  whose control you fill in the same plan (`OVERLAPPING_EDITS`); text
  outside a run-level control in the same paragraph can still be edited.
- `merge_paragraphs` (joins the next paragraph onto this one; optional
  `separator`, usually `" "`). Keeps the second paragraph's properties
  (what Word's accept of a deleted paragraph mark does); the redline
  deletes the first paragraph's mark and inserts only the separator. It
  refuses a paragraph carrying a section break or not followed by a plain
  paragraph. Do not format, delete, or insert after a merged paragraph in
  the same plan (`OVERLAPPING_EDITS`).
- `rewrite` (`text`: the paragraph's whole new text; only the words that
  differ are edited, so the rest keeps its runs and formatting). Needs no
  anchors. New words take the formatting of the run before them.
  Structural whitespace stays where it is; tabs, breaks, and symbols stay.
  Write tabs and line breaks in `text` as JSON escapes (`"text":
  "hi\tthere\nmore"`): that rewrite passes `--dry-run` with exit 0 and
  status `ok` (verified on 0.20.0); the source range carrying them is what
  refuses, not the new text.
  It is refused where a `replace` would be: a changed word inside a link
  or a field refuses a `rewrite` too. A changed field or link text can
  refuse the operation.
- `insert_table` (`rows`: cell text row by row, every row the same length;
  optional `position` `before|after`, `header_row`, `widths_dxa` per column
  in twentieths of a point, and `style`, a table style id or name,
  `TableGrid` by default). Anchors on a body paragraph outside any table
  (nested tables are `UNSUPPORTED_STRUCTURE`). Cells take the anchor's
  paragraph style and run formatting. When widths are omitted, the text
  width is split evenly across columns. A table that would end the body or
  touch another table gets an empty separator paragraph beside it, as Word
  requires. Ragged rows, or `widths_dxa` whose count differs from the
  columns, are `INVALID_EDIT`; an unknown style is `UNKNOWN_STYLE` and
  `TableGrid` is added to the styles when the document lacks it.
- `list` (`paragraphs`: a list of selectors, not `paragraph`;
  `kind_of_list` `bullet|decimal|lower_letter`, `level` 0-8, `restart`
  default true). Numbers body paragraphs directly and gives
  `ListParagraph` to those without a style. `restart: false` continues the
  list of the nearest preceding numbered paragraph in that list's format,
  and is refused (`UNSUPPORTED_STRUCTURE`) when there is none. Do not
  delete, format, or merge a paragraph you list in the same plan
  (`OVERLAPPING_EDITS`). The redline marks each paragraph's properties as
  changed, and also the `ListParagraph` definition when the plan added it.
- `watermark` (`text`; optional `color` as six hex digits, `diagonal`,
  `font`; no paragraph: writes Word's own diagonal text watermark into
  every default header; one per document). Header content, not a tracked
  change: the clean copy and the redline both carry it untracked. A first
  section without a default header gets one; a later section without its
  own inherits the previous header, as in Word. A document that already
  holds a watermark, or a second `watermark` in the plan, is refused
  (`UNSUPPORTED_STRUCTURE`).
- `format_run` (`find` + `format`; `occurrence`, 1-based, picks one of
  several matches). Restyles existing text as a tracked formatting change.
- `insert_footnote` (`after` plus the note's `text`; body paragraphs only;
  optional `occurrence`).
- `insert_image` (`image_base64` of a PNG, JPEG, GIF, BMP, or TIFF file,
  `position` `before|after`, optional `content_type`, `width_emu` with
  914400 per inch, `alt`; body paragraphs only).
- `page_setup` (no `paragraph`; `section` `last|all`, `page`
  `letter|a4|{"width_dxa", "height_dxa"}`, `orientation`
  `portrait|landscape`, `margins_dxa` with any of top, right, bottom, left,
  header, footer at 1440 per inch).
- `redact` (`find`; optional `occurrence`). Replaces each character with one
  block `█` in both outputs, untracked, so the other side never sees what
  was there. Fails closed with `REDACTION_LEAK` when the text still occurs
  anywhere in either output (a comment, another paragraph, a header, the
  document properties); the message names the parts, never the text. Redact
  every copy in the same plan. A short `find` can match an unrelated
  attribute value and be refused: the check fails closed.
- `settings` (any of `track_revisions`, `update_fields` as booleans and
  `protection` `{"edit": "readOnly|comments|trackedChanges|forms|none",
  "enforcement": true}`; no paragraph; one per plan; two `settings` in one
  plan are `OVERLAPPING_EDITS`). `false` removes `w:trackRevisions` or
  `w:updateFields`; `"edit": "none"` removes the restriction.
  `protection` has no password (`password` is refused with `UNSUPPORTED`):
  it is Word's "enforce without password", which any user can turn off; it
  does not provide password-protected enforcement. This `update_fields`
  asks Word to recompute fields on open; the plan's top-level
  `"update_fields": true` writes Jubarte's results now (see
  [commands](commands.md#fields-and-tables-of-contents)).
- `insert_toc` (`position` before|after, `levels` 1-9, default 3, optional
  `title` styled `TOCHeading`). Inserts a `TOC \o "1-N" \h \z \u` field in
  the body. Pair it with top-level `"update_fields": true`: the clean
  copy's TOC is then filled from the `Heading1`..`HeadingN` paragraphs, and
  every `PAGEREF`, `REF`, `NUMPAGES`, and `SEQ` result is written, before
  the redline is compared; the report lists them under `fields`. Without
  it the TOC stays empty until Word updates its fields. `update_fields`
  is refused (`INVALID_PLAN`) with `existing_revisions: "keep"`;
  `insert_toc` alone works there and is tracked as an insertion.
- `strike` / `restore` on another author's change. These create your
  tracked text changes while retaining the other author's revision, and
  need `"existing_revisions": "keep"`:
  `{"kind": "strike", "revision": "r12", "comment": "Reason"}` inserts your
  tracked deletion inside their insertion (a replacement's insertion only;
  every insertion mark of a multi-mark change, e.g. `r10+11`); `restore`
  re-inserts their deleted words beside their deletion (a replacement's
  deletion only; every deletion mark, e.g. `r12+13`), which stays. The
  `revision` field is required (an id as `changes` lists it: `r12`,
  `header1.r3`); `comment` is optional, one comment on the struck or
  restored words.
- `edit replace|rewrite|insert|delete` typed actions and the
  `template`/`apply` desired-text PlanV2 workflow are separate command
  surfaces over the same engine; see [commands](commands.md#edit-file-plan-or--p-flags).

## Authorship

Compare, edit, and add sign with explicit attribution and timestamps, never
with the input document's metadata: a plan carries its own `author`
(and optional `date`); flags use `-a`/`--author` and `-d`/`--datetime`
(default now). A JSON plan carries its own attribution. An `edit` or `add`
write that adds markup requires `-a` (or `JUBARTE_AUTHOR`): without one it
is `AUTHOR_REQUIRED` (exit 2) and nothing is written.
