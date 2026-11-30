<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Markdown dialect and the agent view

`read` prints a YAML header (revision and comment counts, authors with
their handles, page setup, styles, headers and footers), then every
paragraph under an id line such as `<!-- p12 num "(a)" -->`. `**bold**`,
`*italic*`, and `<u>underline</u>` are the document's direct run
formatting, so you can see where a bold heading run ends. Text is exact:
tabs stay `\t`, smart quotes stay `“ ”`, a Symbol-font bullet is U+FFFC.
Copy anchors from the output; do not retype them.

## Tags

Attribution follows the closer in braces. Distinct ids stay separate:
`{++a++}{r1 @AC}{++b++}{r2 @AC}`. A same-author deletion-then-insertion
pairs as `{~~old~>new~~}{r3+4 @AC re r1 @JD}`: `r3+4` is two Word marks of
one change, and `re` binds the old side only. A tracked change carries its
id: `{++…++}{r12 @AC}` is `r12` for `accept --id`, `reject --id`, and
`edit -p r12 --accept`, and `r3+4` is two Word marks of one change. A
header's change reads `header1.r1`, a footnote's `footnotes.r3`, a
comment-body revision `comments.r9` (the id `changes` lists).

- `{++inserted++}{r12 @AC}`: tracked insertion `r12` by author `AC`.
  Two marks of one change join: `{++a++}{r1 @AC}{++b++}{r2 @AC}` stay
  separate; `r3+4` is two Word marks of one change.
- `{--deleted--}{r12 @AC}`: tracked deletion. A same-author
  deletion-then-insertion pairs as `{~~old~>new~~}{r3+4 @AC}`; `re` binds
  the old side only.
- An inserted paragraph mark ends the text as `¶{r5 @AC}`. A literal
  tag-like brace after a closer or pilcrow escapes: `\{r3 @C}`.
- `{==anchor==}{>>c5 @AC: text<<}`: comment `c5`; `-p c5` on the command
  line, `comment_id: 5` in a plan; a reply names its root (`re c5`).
  `-p c5.text` names the text `c5` covers: an edit there replaces or
  rewrites exactly that range.
- Footnote and endnote definitions carry their paragraph ids
  (`<!-- footnotes.p0 -->`).

## Stories, tables, controls, JSON

Headers, footers, footnotes, and endnotes are editable stories (the kinds
`capabilities --json` lists under `limits.stories`); text boxes are not
stories: their text is omitted and not editable, and the owner paragraph
carries `text_box_omitted`. Comments can only be anchored in the body
(Word cannot anchor one in a header). `limitations` on a paragraph
(`field`, `hyperlink`, `content_control`, `sym`, `drawing`, `revision`)
tell you which ranges an edit will refuse.

`read --json` gives the same document as data: the paragraphs (`text`,
`style`, `numbered`, `in_table`, `runs` with char offsets, `limitations`)
plus `summary`, `stories`, `tables`, `controls`, `changes`, `comments`
(each with its short `ref`, such as `r12` or `c5`), and `source_sha256`.
`-p` and the other selection flags narrow it: body-paragraph selections
keep the selected paragraphs plus every change and comment starting in
one of them, whoever made it; the rest of the snapshot stays whole.
`--track-changes accept` or `reject` settles the text with the change
named in `track_changes`.

Tables: the schema-2 snapshot's `summary.tables` and `tables[]` count
top-level body tables only, with `index` matching the view's `tN`. Fields
split by level: each cell carries its `paragraph_ids` and `text`; each
table carries `header_rows` and `widths_dxa`. Every grid has a recursive
`nested` array; nested entries carry a `parent` cell path
(`t0.row2.cell2`, then `t0.row2.cell0.t0.row0.cell1`) and no `index`.
`read --tables` prints the same grids as text, one line per row of
tab-separated `ids=text` cells. Top-level labels are `table N`; nested
grids follow their cell row, indented two spaces per nesting level and
labelled `nested in CELL_PATH`. Edit a cell through its paragraph id, or
as `t0.row1.cell2`.

The body's content controls appear under `controls`: `id` (`cc0` for a
block control, `p3.cc0` for one inside paragraph `p3`), `tag`, `alias`,
`kind` (`text`, `rich_text`, `drop_down`, `combo_box`, `date`, `checkbox`,
`picture`, ...), `text`, `paragraph_ids`, `locked`, `choices` (list
values), `checked`, and `placeholder`.

## Markdown round-trip

`jubarte convert FILE.docx -t md` prints the agent view; it comes back
whole through `jubarte convert FILE.md`. `--track-changes accept|reject`
resolves it; `--commonmark` writes plain CommonMark with CriticMarkup for
outside readers (fields print as text; underline, highlight, and strike
are left out). `--no-page-markers` leaves out the page lines and the
layout pass that places them.

Markdown to Word is CommonMark with GitHub tables, strikethrough, task
lists, and footnotes. A YAML front matter's `title:` and `author:` become
the document properties; `track_changes: on|off` sets Word's Track Changes
switch (`--tracking on|off` overrides it). CriticMarkup in the Markdown
(`{++added++}`, `{--removed--}`, `{==text==}{>>comment<<}`) becomes
tracked changes and comments.

A change or comment that names no author or date takes them from, in
order: `-a`/`-d`, the front matter's `author:` and
`last_modified:`/`modified:`/`date:`/`created:`, the reference doc's
creator and creation time, else `Jubarte` and now. Pass
`-d 1970-01-01T00:00:00Z` for byte-identical output.

`compare` reads Markdown on either side; `compare contract.docx edited.md
-o redline.docx` applies the Markdown's edits to the Word document and
redlines only those, keeping empty paragraphs, fields, and formatting.
`diff old.md new.md --format critic` prints two Markdown documents as
CriticMarkup; `compare old.md new.md -o changes.docx` writes the changes
as tracked changes. `edit --out-dir` writes the edit's patch as
`patch.diff`. A same-author deletion-then-insertion in Markdown pairs the
same way as in the view.

## New documents

Write prose in Markdown, then convert it. House styles, numbering, page
setup, headers, and footers come from a reference document. This skill has
no other creation dependency: no Python, npm, docx-js, pandoc,
LibreOffice, or Poppler is required.

```bash
jubarte convert draft.md --reference-doc house.docx -o draft.docx
jubarte convert draft.md -o draft.pdf
jubarte convert draft.md -t md --track-changes accept
```

`--resource-path DIR` bounds image reads (default: the Markdown file's
directory); a URL or an out-of-tree path becomes its alt text with a
warning. `--page letter|a4` sets the page size without a reference doc
(one-inch margins either way). `--scholar` sets a manuscript as LaTeX's
article class does. Then verify as usual:
`jubarte convert draft.docx -o pages.png --dpi 100` and read the pages.

What plain-Markdown conversion does not expose (use a reference document
or edit the produced DOCX with a plan instead): landscape or custom page
geometry beyond `--page letter|a4` (use `--reference-doc`, or the
`page_setup` operation afterwards); explicit per-column DXA widths and
cell shading on creation (tables take `TableGrid` with the text width
split evenly; style, borders, and shading come from the reference doc or
later edits); image sizing beyond text width (pictures land at most the
text width); positional-tab dot leaders and paragraph bottom-border rules
beyond `---` (a paragraph with a bottom border); heading-based TOC
filling without `--update-fields` (an `insert_toc` field without top-level
`"update_fields": true` stays empty until Word updates its fields; pair
them as [edit plans](edit-plans.md#operation-kinds) describes).
