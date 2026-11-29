# Markdown dialect and the agent view

`read` prints a YAML header (revision and comment counts, authors with
handles, page setup, styles, headers and footers), then every paragraph
under an id line such as `<!-- p12 num "(a)" -->`. `**bold**`,
`*italic*`, and `<u>underline</u>` are the document's direct run
formatting. Text is exact: tabs stay `\t`, smart quotes stay `“ ”`, a
Symbol-font bullet is U+FFFC. Copy anchors from the output; do not
retype them.

## Tags

- `{++inserted++}{r12 @AC}`: tracked insertion `r12` by author `AC`.
  Two marks of one change join: `{++a++}{r1 @AC}{++b++}{r2 @AC}` stay
  separate; `r3+4` is two Word marks of one change. A header's change is
  `header1.r1`, a footnote's `footnotes.r3`.
- `{--deleted--}{r12 @AC}`: tracked deletion. A same-author
  deletion-then-insertion pairs as `{~~old~>new~~}{r3+4 @AC}`; `re` binds
  the old side only.
- An inserted paragraph mark ends the text as `¶{r5 @AC}`. A literal
  tag-like brace after a closer or pilcrow escapes: `\{r3 @C}`.
- `{==anchor==}{>>c5 @AC: text<<}`: comment `c5`; `-p c5` on the command
  line, `comment_id: 5` in a plan; a reply names its root (`re c5`).
  `-p c5.text` names the text `c5` covers.
- Footnote and endnote definitions carry their paragraph ids
  (`<!-- footnotes.p0 -->`).

## Stories, tables, controls, JSON

Headers, footers, footnotes, and endnotes are editable stories (the kinds
`capabilities --json` lists under `limits.stories`); text boxes are not:
their text is omitted and the owner paragraph carries
`text_box_omitted`. Comments anchor in the body only. `limitations` on a
paragraph (`field`, `hyperlink`, `content_control`, `sym`, `drawing`,
`revision`) names ranges an edit will refuse.

`read --json` gives the same document as data: paragraphs (`text`,
`style`, `numbered`, `in_table`, `runs` with char offsets, `limitations`)
plus `summary`, `stories`, `tables`, `controls`, `changes`, `comments`
(each with short `ref` such as `r12` or `c5`), and `source_sha256`.
`summary.tables` and `tables[]` count top-level body tables only, with
`index` matching the view's `tN`; every grid has a recursive `nested`
array whose entries carry a `parent` cell path
(`t0.row2.cell0`, then `t0.row2.cell0.t0.row0.cell1`) and no `index`.
`read --tables` prints the same grids (`rows` of cells, each with
`paragraph_ids`, `text`, `header_rows`, `widths_dxa`); nested grids follow
their cell row, indented two spaces and labelled `nested in CELL_PATH`.
Edit a cell through its paragraph id, or as `t0.row1.cell2`. The body's
content controls appear under `controls`: `id` (`cc0`, `p3.cc0`),
`tag`, `alias`, `kind` (`text`, `rich_text`, `drop_down`, `combo_box`,
`date`, `checkbox`, `picture`, ...), `text`, `paragraph_ids`, `locked`,
`choices`, `checked`, `placeholder`.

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

## New documents

Write prose in Markdown, then convert it. House styles, numbering, page
setup, headers, and footers come from a reference document:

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

`compare` reads Markdown on either side; `compare contract.docx edited.md
-o redline.docx` applies the Markdown's edits to the Word document and
redlines only those. `diff old.md new.md --format critic` writes two
Markdown documents as CriticMarkup; `compare old.md new.md -o
changes.docx` writes them as tracked changes.
