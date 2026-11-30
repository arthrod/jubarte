<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Command flags (jubarte 0.20.0)

Verified against `jubarte <command> --help` on 0.20.0. Global: `-q/--quiet`
silences `wrote` lines, the SUCCESS block, and the edit summary; warnings
and errors still print. `read`, `changes`, `comments`, `compare` without
`-o`, `diff`, and `capabilities` print what they read. `-q` drops the
stderr validity status of `read`, `changes`, and `comments` (and their
JSON under `--json`); `read --json` and `read --for-edit` keep validity
counts in their output, with or without `-q`. Output-writing commands
expose their own `-o/--output` and `--force` options; consult the
command-specific sections below. `capabilities` takes neither.

## MCP tool catalog

The server registers these document tools and app helpers. Paths are relative to its
configured root; outputs must be new paths. Document-operation results carry `ok`, `code`,
`message`, `data`, `outputs`, `warnings`, and `durability_uncertain`.
Use the live `tools/list` schemas for the full parameter definitions.

| Tool | Inputs and behavior |
|---|---|
| `docx_view` | Optional `path` or `paths` (1–3, mutually exclusive); no path lists DOCX files. Text content carries each document's `docx_read` markup. Optional `pages` (1–5 positive, 1-based page numbers; at most 5 rendered pages total across all documents) and `dpi` (1–150, default 96, requires `pages`) return PNG blocks using Word revisions |
| `docx_preview` | App-only `path`, `view` (`tracked`, `accepted`, `original`); returns Markdown, counts, warnings and source hash for a column |
| `docx_image` | App-only `path`, image `id`, optional `view`, `sha256`; loads a picture from the matching preview |
| `docx_read` | `file`; optional `view` (`tracked`, `clean`, `original`) and `range`; returns Markdown and source hash |
| `docx_edit_plan` | `file`, inline `plan`; `out` required unless `dry_run: true`; validates the source hash and publishes the redline |
| `docx_compare` | `original`, `revised`, new `out`; optional `author`, `datetime`, `mode` (`word`, `word-windows`) |
| `docx_accept` | `file`, new `out`; select change `ids` or `all: true` (omitting both also selects all) |
| `docx_reject` | `file`, new `out`; select change `ids` or `all: true` (omitting both also selects all) |
| `docx_changes` | `file`; optional `author` array; lists tracked changes |
| `docx_comments_list` | `file`; optional `author` string and `latest`; lists comment records |
| `docx_comments` | `file`, `action`, new `out`, `author`; add, reply, or resolve as described below |
| `docx_validate` | `file`; returns Ring-1 validity findings |
| `docx_convert` | `file`, new `out`, `to` (`pdf`, `png`, `md`, `docx`); PNG uses `out` as a page-name stem |
| `docx_diff` | `old`, `new`; optional `author`, `datetime`, `columns`; returns a paragraph patch |
| `docx_scrub` | `file`, new `out`; optional `author_alias`, `rsids`, `docprops`, `comments`; no selectors scrubs all metadata |
| `docx_capabilities` | No arguments; returns the engine capability manifest |
| `docx_doctor` | No arguments; reports embedded and host fonts and missing families/styles |

`docx_view` returns `{path,counts,warnings}` for a single path or
`{paths,documents}` for multiple paths. Its markup budget is 2 MiB across all
shown documents; the whole serialized result is capped at 8 MiB. A limit
refusal is `TOO_LARGE`; use `docx_read` with a range, fewer pages or lower DPI.
Requested pages apply to every path. The page count times the document count
must be at most five; larger requests return `INVALID_ARGUMENT` before reading
any document. Missing pages and invalid options are
`INVALID_ARGUMENT`. If PNG rendering needs unavailable fonts, markup remains
available and that document reports `render_error.code: FONT_UNAVAILABLE`
and no images. Rendering publishes no files. Without `pages`, no rendering runs.

The card requests fullscreen when showing multiple columns; a narrow host
stacks them vertically. Single keeps the last path; two columns show one
companion plus the last path, and Swap chooses/reorders the companions.
Each column has independent Tracked/Original/Accepted views and image loading.

## Outputs, exit codes, receipts

A chain passes files by path, not through stdout. Each command writes what
`-o` or `--out-dir` names; without them, legacy `edit FILE` and `add FILE`
write `FILE_modified.docx`. Typed edit actions (`edit
replace|rewrite|insert|delete`, `edit template`/`edit apply`) never fall
back to `FILE_modified.docx`: the typed `replace|rewrite|insert|delete`
actions require `-o`/`--out-dir` to write (or `--save-plan FILE` to save
without applying), and `edit template` (plan generation) requires
`-o PLAN.json` or `--dry-run` — it supports neither `--out-dir` nor
`--save-plan` (both exit 2). `--dry-run` previews without applying.
`edit` and `add` refuse an output that names their
input; use `--in-place` to replace `FILE` through the same atomic write
(a refused edit leaves `FILE` unchanged, and `--in-place` cannot combine
with `-o` or `--out-dir`).

An existing output is refused (`OUTPUT_EXISTS`) unless you pass `--force`.
`accept`, `reject`, `convert`, and `compare` can destroy the input when it
also names the output under `--force`, so keep the received original first
(`cp contract.docx contract.orig.docx`); validate the delivered file
against that preserved original, not an intermediate.

Exit statuses: 0 done, 1 error (an unreadable input, a failed write),
2 usage (a flag or combination refused before any work, an existing
output), 3 an edit plan refused (nothing written; see stderr and the
report), 4 a substituted font under `--fail-on-substitution`.
`visual-diff` exits 5 when pages differ, 0 when none does. `validate`
exits 2 on any error, on any `word` or `edits` finding, and with
`--strict` on any warning. Parse/schema refusals may leave stdout empty;
read stderr for the reason. Execution refusals report on stdout;
plan-level refusals may have no operation.

With human-readable CLI output, every command that writes a DOCX from a
document prints a confirmation after publication (unless `-q`):

```text
SUCCESS:
~~~~diff
--- before in.docx
+++ after out.docx
@@ -1,3 +1,3 @@
 ---
-source: in.docx
+source: out.docx
 sha256: …
~~~~
```

The diff compares the full input and output agent views, including
`source:` and `sha256:`. It uses three context lines; the output view comes
from the published bytes. Markdown conversion uses the original Markdown
text as its before-view; comparison uses its first input. Identical views
print `no differences` inside the fence. The fence grows past any leading
tilde run in the diff. An existing bundle summary stays before the block,
with one block per DOCX. The `wrote …` lines and notes remain on stderr.
`-q` silences the block, summary, and status; warnings and errors still
print. Dry runs, saved plans, and non-DOCX outputs retain their existing
output. Template generation writes a JSON plan; applying it writes the
DOCX. Typed `--json`/`--jsonl` delivery retains its machine-readable
receipt. `edit --out-dir` writes the edit's patch as `patch.diff`.

The render report line in `report.jsonl` already lists page counts and
page starts for both outputs when `--pdf` or `--png` was passed.

## read `<FILE>`

View: YAML header, then Markdown with an `<!-- pN -->` id line before
every paragraph; changes as CriticMarkup with ids (`{++text++}{r12 @AC}`),
comments with ids (`{==anchor==}{>>c5 @AC: text<<}`).
`-p/--paragraphs SPEC` (`p5`, `p4-p7`, `t0`; repeatable),
`--head N`, `--tail N`, `--changed` (only blocks with a change or
comment), `--by AUTHOR` (with `--changed`), `--track-changes
all|accept|reject`, `--comments inline|none`, `--dates`,
`--no-page-markers`, `-o FILE` (`.md` view, `.json` snapshot), `--json`,
`--tables` (`-o tables.md`), `--for-edit` (bounded working view with
`--find`, `--regex`, `--ignore-case`, `--context`, `--limit`,
`--max-chars`, `--cursor`, `--all`, `--track on|off`,
`--existing-revisions auto|keep|accept|reject|refuse`, `--accept-change`
`ID`, `--reject-change ID`).

## edit `<FILE>` (plan or `-p` flags)

Writes `FILE_modified.docx` by default; `-o FILE.docx`, `--in-place`, or
`--out-dir [DIR]` (bundle: `clean.docx`, `redline.docx`, `patch.diff`,
`report.jsonl`; `clean.docx` and `report.jsonl` in editing mode).
`--plan [PLAN.json]` applies a plan, or records operation flags into it
when combined with `-p`; without a value it is `FILE_plan.json`.
`--consume` deletes the plan after applying it (kept when `--skip-failed`
left operations out). `-p/--location WHERE`: `p12`, `header1`,
`footer2.p1`, `t0.row1.cell2`, `c5` / `c5.text`, `r12` / `r1+2`. Per-`-p`
flags: `--anchor TEXT`, `--occurrence N`, `--content TEXT`, `--delete`,
`--resolve` (with `-p c5`), `--reply TEXT`, `--keep-others`, `--accept` /
`--reject` (with `-p r12`; prints the resolved change), `--strike` /
`--restore` (another author's change; `--content` is a comment on it),
`--visible` (with `--reject`: strike insertions and restore deletions
instead of removing the change without a trace), `--style SPEC` (`bold`,
`italic`, `underline`, `strike`, `caps`, `highlight=yellow`, `font=`,
`size=`, `color=`, or a paragraph style name). `-a/--author NAME`
(`JUBARTE_AUTHOR` also works), `-d/--datetime ISO8601`.
`--existing-revisions auto|keep|accept|reject|refuse` (default `auto`).
`--dry-run` (report only; when every operation passes, stderr ends with
the command that applies it as `next:`), `--skip-failed` (writes
`PLAN.failed.json`), `--require-change` (refuses with
`NO_CHANGES_REQUESTED` when the edit would change nothing), `--pdf`
(beside the document, e.g. `b.pdf`; the bundle holds `redline.pdf` and
`clean.pdf`), `--png` (PNG pages `STEM-page-NN.png` by document page
number; the bundle holds `redline-page-NN.png` and `clean-page-NN.png`),
`--dpi N` (1-1200, default 96), `--revisions
conventional|word|custom` (+ `--revision-palette`). Exit 3 when the plan
is refused; reports name the operation or are plan-level. The available
`kind` values, selectors, and every refusal code: [edit
plans](edit-plans.md). Small fixes can use `-p WHERE` flags instead of a
plan file (`-p p12 --anchor … --content …`, several `-p` per command).

Typed actions: `edit replace|rewrite|insert|delete` with `--save-plan
FILE`; `edit template` / `edit apply` is the desired-text PlanV2 workflow
(`template` generates the plan, `apply` writes the document). Publication
exception: typed actions and template generation never fall back to
`FILE_modified.docx`. The typed `replace|rewrite|insert|delete` actions
require explicit `-o`/`--out-dir` (or `--save-plan`); `edit template`
requires `-o PLAN.json` or `--dry-run` and takes neither `--out-dir` nor
`--save-plan`; `edit apply` takes `--plan` plus `-o`/`--out-dir`, or
`--dry-run` to prepare and validate the candidate without writing it.

## add `<FILE>` (paragraph, comment, reply)

Same outputs as `edit`. `-p WHERE` (`p12`, `t0.row1.cell2`; `c5` for a
reply), `--anchor TEXT`, `--occurrence N`, `--content TEXT`, `--reply
TEXT`, `--before` (new paragraph before WHERE), `--comment` (comment on
the paragraph; with `--anchor` the comment sits on the anchor and the flag
is implied), `--style SPEC`, `-a/--author`, `-d/--datetime`,
`--keep-others`, `--plan`, `--consume`, `--suggesting-mode` (default:
tracked redline) / `--editing-mode` (direct), `--existing-revisions
auto|keep`.

## compare `[ORIGINAL] [MODIFIED]` (alias `redline`)

Prints the redline as the agent view, or `-o FILE` (`.docx`, `.md`,
`.pdf`, `.png`, `.json`). Also `-b/--original`, `-m/--modified`.
`-a/--author` (default `Jubarte`), `-d/--datetime`,
`--detail-threshold RATIO`, `--mode word|word-windows|powertools`
(default `word`). Markdown inputs: `--reference-doc FILE`, `--critic`,
`--resource-path DIR`. `compare` takes no `--fail-on-substitution`,
`--update-fields`, or `--timeout`: those are `convert` flags. To refresh
fields on a redline, compare into DOCX, then run `convert` with
`--update-fields`. Rendering to PDF/PNG takes the shared rendering flags
(`--revisions`, `--revision-palette`, `--dpi`, `--move-comments`,
`--changed-pages`, `--pages SPEC`).

## accept / reject `<FILE>`

`--in-place` or `-o FILE` (`.docx`, `.md`, `.pdf`, `.png`, `.json`).
`--id ID` (repeatable: `r12`, `r1+2`, `header1.r1`, `comments.r9`),
`--author NAME` and `--kind insertion|deletion|move|formatting`
(repeatable; selections intersect). `--keep-nested-comment` keeps threads
whose anchor is wholly removed on an empty untracked anchor. Rendering
flags are the shared `convert` set (`--revisions`, `--revision-palette`,
`--dpi`, `--move-comments`, `--changed-pages`, `--pages`), not the
field-update or timeout flags. Accepting a deleted paragraph mark joins
that paragraph to the next one, as Word does; a paragraph whose runs are
all deleted disappears.

## changes / comments `<FILE>`

One line per change (`r12`, kind, target, author, paragraph, text; `r3+4`
is one change of two marks). `--json` prints one record per line (records
only; the validity status is one JSON line on stderr, silenced by `-q`).
`changes --author NAME` repeats for several; `comments` takes a single
`--author` and `--latest` (newest per thread). `comments --json` lists
every comment with its thread (`parent`, `done`) and the anchored text
with its surroundings (`anchor_text`, `before`, `after`, `paragraph`).
`changes` narrows by repeatable `--author`; `comments` by a single
`--author` and `--latest`. Neither takes `-p` (`changes -p` and
`comments -p` exit 2); to narrow by paragraph, use `read --json -p`.

### MCP changes and comments

Use `docx_changes` with `file` and an optional `author` array of exact names,
matching repeatable CLI `--author`. Omitted or empty selects all authors.
Use `docx_comments_list` with `file`, optional `author` (one exact name), and
`latest: true` for the last matching comment per thread. It is read-only and
idempotent; it returns the CLI JSON records in an array, including numeric
`id` and required `ref` (`cN`).

`docx_comments` only mutates: choose `action: "add"`, `"reply"`, or `"resolve"`,
provide `file`, a new `out`, and `author`. Add uses `paragraph`, optional `find`,
and `text`; reply uses `comment_id` and `text`; resolve uses `comment_id` and
optional `done` (default true). `comment_id` accepts the listing's `ref`
(`"c0"`), numeric `id` (`0`), or its string (`"0"`); all normalize to `cN`.
Use an explicit `datetime` for reproducible attribution. Listing and its
`latest` filter belong to `docx_comments_list`, not this mutation tool.

## validate `<FILE>`

Word validity (`word`, the default), tracked edits (`edits`, with
`--author` and `--original`/`--baseline`), audits (`a11y`, `style`,
`structure`). `--original FILE` + `--author NAME` checks every text change
is a revision by that author; `--baseline FILE` fails only on new
findings. `--repair FILE` writes the structural repair (`--force` to
overwrite); remaining findings still fail. `--json` prints one finding per
line (JSONL), and nothing on success. `--strict` (warnings fail too).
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
`--pages SPEC` (`3`, `1-3,7`; PNGs keep document page numbers). `convert
FILE --track-changes accept|reject` offers `--keep-nested-comment`; without
one of those two choices it exits 2. Legacy `.doc`: `convert old.doc -o
old.docx` reads text, headings, lists, and tables into a `.docx` (for full
fidelity, save it as `.docx` in Word first). Converting is required before
any other task reads a `.doc`: every task but `convert` refuses it with
`LEGACY_DOC`. An encrypted document (the same OLE container) is refused
with `LEGACY_DOC`; ask for a `.docx` without a password. RTF is refused
with `UNSUPPORTED_PACKAGE`.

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
`--carry-comments` (carry the comments each document's body and notes
anchor, with their threads and resolution; header and footer comments are
still dropped). Without it, comments are dropped and warned
(`COMMENTS_DROPPED`). Images, links, styles, lists, and notes come along;
more files fold left; a style the first document already has (same type and
name) keeps the first document's look. Rendering to PDF/PNG takes the
shared `convert` rendering flags only (`--revisions`,
`--revision-palette`, `--dpi`, `--move-comments`, `--changed-pages`,
`--pages SPEC`): `--fail-on-substitution`, `--update-fields`, and
`--timeout` are `convert` flags and exit 2 on `append`.

## scrub `<FILE>`

`-o FILE` required. With no selectors, scrub does everything: every author
(tracked changes, comments, `people.xml`) becomes `Author`, rsids go, the
document properties lose creator, last editor, revision number, dates,
manager, company, and custom properties, and every comment goes. The flags
select only those: `--author-alias NAME`, `--rsids`, `--docprops`,
`--comments` (comments only). Text and tracked changes stay. Scrub refuses
to write a package with a validity finding the input did not have. To hide
text inside the document instead, use a plan's `redact` ([edit
plans](edit-plans.md)).

## Fields and tables of contents

The plan's top-level `"update_fields": true` writes Jubarte's results now
(the clean copy's TOC filled from the `Heading1`..`HeadingN` paragraphs;
every `PAGEREF`, `REF`, `NUMPAGES`, and `SEQ` result written before the
redline is compared; the report lists them under `fields`), while
`settings.update_fields` asks Word to recompute fields on open. On a
document you are not editing, `jubarte convert in.docx -o out.docx
--update-fields` does the same. Page numbers are Jubarte's layout, which
matches Word on most documents but is not Word. Field codes stay, so
Word's Update Field still works.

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
