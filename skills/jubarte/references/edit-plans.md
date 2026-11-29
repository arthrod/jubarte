# Edit plans

A plan is JSON: `schema_version`, `source_sha256` (the `sha256:` line of
`jubarte read`), `author`, optional `date`, and `operations`. Operations
apply all or none; exit 3 refuses the plan and writes nothing. Parse or
schema failures may leave stdout empty: read stderr. Execution reports
name the operation when one applies; plan-level refusals name none.
Refusal codes: `ANCHOR_NOT_FOUND`, `AMBIGUOUS_ANCHOR` (with the match
count), `OVERLAPPING_EDITS`, `UNSUPPORTED_STRUCTURE`,
`UNSUPPORTED_IMAGE`, `STALE_SOURCE`, `EXISTING_REVISIONS`,
`REVISION_CONFLICT`, `UNKNOWN_CHANGE`, `AMBIGUOUS_CHANGE`,
`PARAGRAPH_RESOLVED`, `UNKNOWN_COMMENT`, `COMMENT_NOT_BY_YOU`
(`COMMENT_NOT_YOURS` on the CLI), `CHANGE_NOT_YOURS`, `REDACTION_LEAK`,
`UNSUPPORTED`, `INVALID_PLAN`, `INVALID_EDIT`, `LOCKED_CONTROL`,
`UNKNOWN_STYLE`. Use `--dry-run` to preview, `--skip-failed` to land
what passes (`PLAN.failed.json` holds the rest).

## Selectors

An id as `read` prints it: `p12`, `header1.p0`, `footnotes.p2`,
`t0.row1.cell2`, `c5.text` (the text a comment covers). Or `{"index": N}`,
`{"starts_with": "..."}`, `{"contains": "..."}`; the last two must match
exactly one paragraph. Those three search the body unless they name a
story: `{"story": "footer1", "contains": "Page"}`.

`find` must occur exactly once in the paragraph unless `occurrence`
(1-based) picks one; overlapping occurrences count (`aa` occurs twice in
`aaa`). A range crossing a tab, break, field, hyperlink, or content
control is refused (`UNSUPPORTED_STRUCTURE`); edit the words on either
side. Run text is plain: no `\t` or `\n` inside `text`/`replacement`.
Two inserts at the same position keep plan order; a replace and an insert
inside its range conflict.

## Operation kinds

- `replace` (`find` + `replacement`, optional `format`, `whole`, `occurrence`).
  Without `whole` or `format`, only the words that differ are edited, so
  the rest keeps its runs and formatting; words that all change are one
  change. `whole: true` shows the old text deleted then the new text
  inserted, as typing over a selection would.
- `insert` (`after` | `before` | `position: start|end`, plus `text`).
  Takes the formatting of the run it lands in; pass `format` for new
  formatting. `replace` and `insert` take `format` (`bold`, `italic`,
  `underline`, `highlight`, `font`, `size_pt`, `color` as `FF0000` or
  `auto`, `strike`, `caps`): only the new text changes.
- `delete` (`find`, optional `occurrence`). Deletes the anchor's text.
- `comment` (`find` optional: whole paragraph; `through` covers every
  paragraph from `paragraph` to that one; `text` required).
- `reply_comment` (`comment_id`, `text`), `resolve_comment`
  (`comment_id`, `done` default true; false reopens), `edit_comment`
  (`comment_id`, `text`; keeps the author's name), `delete_comment`
  (`comment_id`; replies and anchors go with it). Acting on another
  author's comment is allowed and noted, unless `"others": "keep"`
  (`--keep-others`, `JUBARTE_KEEP_OTHERS=1`) refuses it
  (`COMMENT_NOT_YOURS`); reply instead. The same guard refuses accepting
  or rejecting their tracked changes (`CHANGE_NOT_YOURS`).
- `insert_paragraph` (`runs` with `bold`/`italic`/`underline`/`highlight`;
  copies the anchor's paragraph properties, or those of the paragraph
  `like` selects; optional `comment`). `position: before|after`.
- `delete_paragraph` (optional `comment`, kept on the deleted text in the
  redline only). Refuses a paragraph carrying a section break or the only
  paragraph of a table cell.
- `format_paragraph` (`style` id or name, `alignment`
  `left|center|right|justify`, `line_spacing` such as `1.15`,
  `space_before`/`space_after` in points). Unknown styles are refused
  with `UNKNOWN_STYLE` and the list of defined style ids.
- `fill_control` (names a `control`, takes exactly one value):
  `{"kind": "fill_control", "control": {"tag": "Name"}, "text": "..."}` /
  `{"alias": "Country"}` + `choice` / `"p3.cc0"` + `checked: true` /
  + `date: "YYYY-MM-DD"`. `control` is an id from `read --json`'s
  `controls`, or `{"tag": ...}` / `{"alias": ...}`; it must match one
  control. `LOCKED_CONTROL` when the control's content is locked;
  `UNSUPPORTED_STRUCTURE` for picture, group, repeating-section, and
  building-block controls, controls around table rows or cells, and
  controls holding a footnote, endnote, or comment reference. Do not edit
  or delete a paragraph whose control you fill in the same plan.
- `merge_paragraphs` (joins the next paragraph onto this one; optional
  `separator`, usually `" "`). Refuses section breaks and non-plain
  followers; do not format, delete, or insert after a merged paragraph in
  the same plan.
- `rewrite` (`text`: the paragraph's whole new text; only the words that
  differ are edited). Tabs, breaks, and symbols stay where they are.
- `insert_table` (`rows`: cell text row by row, every row the same
  length; optional `position` `before|after`, `header_row`,
  `widths_dxa`, `style` default `TableGrid`). Anchors on a body paragraph
  outside any table.
- `list` (`paragraphs`: a list of selectors, not `paragraph`;
  `kind_of_list` `bullet|decimal|lower_letter`, `level` 0-8, `restart`
  default true). Do not delete, format, or merge a listed paragraph in
  the same plan.
- `watermark` (`text`; optional `color`, `diagonal`, `font`; no
  paragraph). One per document; a second one is refused.
- `format_run` (`find` + `format`; `occurrence` picks among matches).
  Restyles existing text as a tracked formatting change.
- `insert_footnote` (`after` + the note's `text`; body paragraphs only;
  optional `occurrence`).
- `insert_image` (`image_base64` of PNG, JPEG, GIF, BMP, or TIFF;
  `position` `before|after`; optional `content_type`, `width_emu`
  with 914400 per inch, `alt`; body paragraphs only).
- `page_setup` (no `paragraph`; `section` `last|all`, `page`
  `letter|a4|{"width_dxa", "height_dxa"}`, `orientation`
  `portrait|landscape`, `margins_dxa` with top, right, bottom, left,
  header, footer at 1440 per inch).
- `redact` (`find`; optional `occurrence`). Replaces each character with
  one block `█` in both outputs, untracked. Fails closed with
  `REDACTION_LEAK` when the text still occurs anywhere in either output
  (a comment, header, or property included); redact every copy in the
  same plan.
- `settings` (any of `track_revisions`, `update_fields` as booleans and
  `protection` `{"edit": "readOnly|comments|trackedChanges|forms|none",
  "enforcement": true}`; no paragraph; one per plan). `false` removes
  `w:trackRevisions` or `w:updateFields`; `"edit": "none"` removes the
  restriction. No password (`password` is refused): Word's "enforce
  without password".
- `insert_toc` (`position` before|after, `levels` 1-9 default 3,
  optional `title`). Pair with top-level `"update_fields": true` so the
  clean copy's TOC is filled from the `Heading1..N` paragraphs before the
  redline is compared.
- `strike` / `restore` on another author's change (comment only, no text
  edit of your own): strike inserts your tracked deletion inside their
  insertion; restore re-inserts their deleted words beside their deletion.
- `resolve_revisions`: `{"accept": {"ids": [...]}, "reject":
  {"authors": [...]}}`. `{}` selects every change, an empty list none.
  Both sides of a move resolve together.

Existing revisions: when `summary.revisions > 0` the plan needs
`"existing_revisions"`: `"keep"` tracks your edits beside theirs (you
cannot edit inside their insertions or deletions; resolve those first
with `resolve_revisions` or `edit -p r12 --accept`), `"accept"` or
`"reject"` flattens first and reports `base_sha256`; the default refuses.
