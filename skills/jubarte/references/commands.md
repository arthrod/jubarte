# Command flags (jubarte 0.20.0)

Verified against `jubarte <command> --help`. Global: `-q/--quiet`
silences `wrote` lines, the SUCCESS block, and the edit summary; warnings
and errors still print. `-o/--output` names the output; `--force`
overwrites an existing one (`OUTPUT_EXISTS` otherwise).

## read `<FILE>`

View: YAML header, then Markdown with an `<!-- pN -->` id line before
every paragraph; changes as CriticMarkup with ids (`{++text++}{r12 @AC}`),
comments with ids (`{==anchor==}{>>c5 @AC: text<<}`).
`-p/--paragraphs SPEC` (`p5`, `p4-p7`, `t0`; repeatable),
`--head N`, `--tail N`, `--track-changes all|accept|reject`,
`--comments inline|none`, `--dates`, `--no-page-markers`,
`-o FILE` (`.md` view, `.json` snapshot), `--json`, `--tables`
(`-o tables.md`), `--for-edit` (bounded working view with `--find`,
`--regex`, `--ignore-case`, `--context`, `--limit`, `--max-chars`,
`--cursor`, `--all`, `--track on|off`, `--track-changes`,
`--existing-revisions auto|keep|accept|reject|refuse`,
`--accept-change ID`, `--reject-change ID`).

## edit `<FILE>` (plan or `-p` flags)

Writes `FILE_modified.docx` by default; `-o FILE.docx`, `--in-place`, or
`--out-dir [DIR]` (bundle: `clean.docx`, `redline.docx`, `patch.diff`,
`report.jsonl`). `--plan [PLAN.json]` applies a plan, or records
operation flags into it when combined with `-p`; without a value it is
`FILE_plan.json`. `--consume` deletes the plan after applying it.
`-p/--location WHERE`: `p12`, `header1`, `footer2.p1`, `t0.row1.cell2`,
`c5` / `c5.text`, `r12` / `r1+2`. Per-`-p` flags: `--anchor TEXT`,
`--occurrence N`, `--content TEXT`, `--delete`, `--resolve` (with `-p c5`),
`--reply TEXT`, `--keep-others`, `--accept` / `--reject` (with `-p r12`),
`--strike` / `--restore` (another author's change, `--content` is a
comment on it), `--visible` (with `--reject`), `--style SPEC`
(`bold`, `italic`, `underline`, `strike`, `caps`, `highlight=yellow`,
`font=`, `size=`, `color=`, or a paragraph style name).
`-a/--author NAME` (`JUBARTE_AUTHOR` also works), `-d/--datetime ISO8601`.
`--existing-revisions auto|keep|accept|reject|refuse` (default `auto`).
`--dry-run` (report only), `--skip-failed` (writes `PLAN.failed.json`),
`--require-change`, `--pdf`, `--png`, `--dpi N` (1-1200, default 96),
`--revisions conventional|word|custom` (+ `--revision-palette`).
Typed actions: `edit replace|rewrite|insert|delete` with
`--save-plan FILE`; `edit template` / `edit apply` is the desired-text
PlanV2 workflow. Exit 3 when the plan is refused; reports name the
operation or are plan-level.

## add `<FILE>` (paragraph, comment, reply)

Same outputs as `edit`. `-p WHERE` (`p12`, `t0.row1.cell2`; `c5` for a
reply), `--anchor TEXT`, `--occurrence N`, `--content TEXT`,
`--reply TEXT`, `--before` (new paragraph before WHERE), `--comment`
(comment on the paragraph), `--style SPEC`, `-a/--author`,
`-d/--datetime`, `--keep-others`, `--plan`, `--consume`,
`--suggesting-mode` (default: tracked redline) / `--editing-mode`
(direct), `--existing-revisions auto|keep`.

## compare `[ORIGINAL] [MODIFIED]` (alias `redline`)

Prints the redline as the agent view, or `-o FILE` (`.docx`, `.md`,
`.pdf`, `.png`, `.json`). Also `-b/--original`, `-m/--modified`.
`-a/--author` (default `Jubarte`), `-d/--datetime`,
`--detail-threshold RATIO`, `--mode word|word-windows|powertools`
(default `word`). Markdown inputs: `--reference-doc FILE`, `--critic`,
`--resource-path DIR`. Rendering to PDF/PNG takes the same
`--revisions`, `--revision-palette`, `--dpi`, `--move-comments`,
`--changed-pages`, `--pages SPEC`, `--fail-on-substitution`,
`--update-fields`, `--timeout SECONDS` as `convert`.

## accept / reject `<FILE>`

`--in-place` or `-o FILE` (`.docx`, `.md`, `.pdf`, `.png`, `.json`).
`--id ID` (repeatable: `r12`, `r1+2`, `header1.r1`, `comments.r9`),
`--author NAME` and `--kind insertion|deletion|move|formatting`
(repeatable; selections intersect). `--keep-nested-comment` keeps threads
whose anchor is wholly removed on an empty anchor. Rendering flags as
`convert`.

## changes / comments `<FILE>`

One line per change (`r12`, kind, target, author, paragraph, text; `r3+4`
is one change of two marks). `--json` (one record per line),
`--author NAME` (repeatable for `changes`, single for `comments`);
`comments` adds `--latest` (newest per thread).

## validate `<FILE>`

Word validity (`word`, the default), tracked edits (`edits`, with
`--author` and `--original`/`--baseline`), audits (`a11y`, `style`,
`structure`). `--original FILE` + `--author NAME` checks every text change
is a revision by that author; `--baseline FILE` fails only on new
findings. `--repair FILE` writes the structural repair (`--force` to
overwrite). `--json`, `--strict` (warnings fail too).
Exit 2 on any error or any `word`/`edits` finding. Audit codes:
`HEADING_SKIP`, `IMAGE_NO_DESCR`, `TABLE_NO_HEADER_ROW`, `MISSING_LANG`,
`LITERAL_BULLET`, `EMPTY_SPACER_PARAGRAPH`,
`DIRECT_FORMATTING_OVERRIDES_STYLE`, `STALE_FIELD_CACHE`,
`FONT_SUBSTITUTED`. Each finding's `location` is the paragraph id to edit.

## convert `<FILE>`

`-o FILE` (extension picks `.docx`/`.md`/`.pdf`/`.png`/`.json`; Markdown
input defaults to `.docx` next to the source), `-t/--to
docx|md|pdf|png|json`, `-f/--from docx|md|markdown`.
`--track-changes all|accept|reject` (default `all`),
`--keep-nested-comment` (needs accept/reject), `--no-critic`,
`--reference-doc FILE` (Markdown to Word: styles, numbering, page setup,
headers, footers), `--resource-path DIR`,
`-a/--author`, `-d/--datetime`, `--page letter|a4`, `--tracking on|off`,
`--scholar`, `--no-page-markers`, `--commonmark`,
`--report FILE` (`{page_count, pages:[{index,text}], fonts}`),
`--font-report FILE`, `--compress`, `--fail-on-substitution` (exit 4),
`--update-fields`, `--timeout SECONDS`. Rendering: `--revisions`,
`--revision-palette`, `--dpi`, `--move-comments`, `--changed-pages`,
`--pages SPEC` (`3`, `1-3,7`; PNGs keep document page numbers).
Legacy `.doc`: `convert old.doc -o old.docx` reads text, headings, lists,
and tables (save in Word for full fidelity). Encrypted files are refused
with `LEGACY_DOC`; RTF with `UNSUPPORTED_PACKAGE`.

## diff `<OLD> <NEW>`

Changed paragraphs as a patch. `--format
patch|critic|github|word|normal|context|side-by-side` (default `patch`),
`-U/--context LINES` (default 3), `--accept-changes`,
`--full-lines`, `--columns N` (default 72; 0 unwraps),
`-a/--author`, `-d/--datetime`, `-o FILE` (`.md`/`.txt`/`.patch`/`.diff`),
`-t/--to md`, `-f/--from`.

## append `<FILE>...`

Joins in order; `-o FILE` required. `--section-break
next-page|continuous|none` (default `next-page`), `--keep-sections`
(keep each file's page setup, headers, footers),
`--carry-comments` (keep body-anchored threads; headers, footers, and
notes are still dropped). Rendering flags as `convert`.

## scrub `<FILE>`

`-o FILE` required. Renames every author to `Author`;
`--author-alias NAME`, `--rsids`, `--docprops` (creator, last editor,
revision number, dates, manager, company, custom properties),
`--comments`. Text and tracked changes stay.

## capabilities

`--json` (manifest: operations, edit plan versions, edit operations,
stories, limits, audit and validate rules, formats, id spellings),
`--operation OP`, `--field F`, `--matrix` (operation x target x policy).

## visual-diff `<A> <B>`

Changed pages only: `--out-dir DIR` (changed PNGs + `diff.json`),
`--json`, `--no-overlay`, `--dpi N` (default 100). Exit 5 when any page
differs, 0 when none does.

## check `<FILE>`

Source-bound expectation contract (only profile in this build):
`--expect FILE`, `--json`.
