<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Screen recording script

Status: draft only. Do not publish a recording. Resolve every `[DECIDE]` first.

Length: 90 seconds. Use only the jubarte side of `examples/adoption/08-accept-reject`; do not record the LibreOffice comparison path. The fixture is a consulting letter with two versions whose compare records 9 revisions. [S13]

## Setup

1. Copy `examples/adoption/08-accept-reject/original.md` and `revised.md` into a fresh demo folder following the repository scratch-work policy so the recording does not touch the example folder. Follow the scratch-work section of `AGENTS.md`. [S13]
2. Build the binary from this checkout (`cargo build --release --bin jubarte`) and copy `target/release/jubarte` into the demo folder; the first shot shows it there. Do not patch a copied binary or use an older release artifact.
3. Use a terminal with a readable prompt and no personal information in the window title.
4. `[DECIDE: recording tool, voiceover owner, and final output path.]`

## Timeline

### 0–8 seconds: the claim on screen

**Screen:** folder view with `original.md`, `revised.md`, and the built `jubarte` binary.

**Voiceover:** “Two versions of one document. One binary. No office automation stack.”

**Caption:** `jubarte: tracked-change DOCX work from one executable` [S1] [S2]

### 8–20 seconds: build the two inputs

**Screen:** run the first two commands from the example. [S13]

```sh
./jubarte convert original.md -o original.docx --force
./jubarte convert revised.md -o revised.docx --force
```

**Voiceover:** “The example starts with two Markdown versions of a consulting letter. jubarte writes both DOCX files.”

### 20–34 seconds: compare into tracked changes

**Screen:** run compare. Keep `--author "Reviewer"`; do not use a person’s name.

```sh
./jubarte original.docx revised.docx \
  -d 1970-01-01T00:00:00Z \
  -o redline.docx --author "Reviewer" --force
```

**Voiceover:** “Compare writes native Word tracked changes into a DOCX, not a text patch.” [S1] [S13]

### 34–47 seconds: list the changes

**Screen:** run the change list and show the first few lines.

```sh
./jubarte changes redline.docx --json
```

**Voiceover:** “Each change has an ID, kind, author, and paragraph, so the agent can name exactly what it accepts or rejects.” [S4] [S14]

**Caption:** `The fixture records 9 revisions.` [S13]

### 47–62 seconds: accept and reject

**Screen:** run both resolution commands.

```sh
./jubarte accept redline.docx -o accepted.docx --force
./jubarte reject redline.docx -o rejected.docx --force
```

**Voiceover:** “Accept produces the clean revised text. Reject returns the original text. The example checks both with a text diff.” [S2] [S13]

### 62–74 seconds: validate and diff

**Screen:** show validation and the empty diff for reject against original.

```sh
./jubarte validate accepted.docx
./jubarte diff original.docx rejected.docx
```

**Voiceover:** “Validate checks the delivered file. The diff is empty because reject restores the original text.” [S2] [S13]

### 74–84 seconds: render

**Screen:** render the redline with the Word revision style.

```sh
./jubarte convert redline.docx \
  -o redline.pdf --revisions word --compress
```

**Voiceover:** “Pages come from jubarte’s own renderer. `--revisions word` is the style to use when comparing against a Word PDF.” [S1]

### 84–90 seconds: close

**Screen:** folder view showing `redline.docx`, `accepted.docx`, `rejected.docx`, and `redline.pdf`.

**Voiceover:** “Compare, resolve, validate, render. `[DECIDE: link]`”

## Voiceover constraints

- No customer names, quotes, or user counts.
- Do not say the output is byte-identical to Word. Word-faithful is a target, not identity. [S1]
- Do not call the 9-revision fixture a benchmark. It is one checked example. [S13]
- Do not show or mention Python, Node, LibreOffice, pandoc, or a Word process in the launch recording.

## Post-production checks

- `[DECIDE]` Confirm every command exits with the expected status before recording the final take.
- `[DECIDE]` Confirm the diff shown at 62–74 seconds is empty in the final folder.
- `[DECIDE]` Add captions and alt text.
- `[DECIDE]` Review the final cut against the repository’s Word-difference notes if any page is compared with a Word PDF. [S11]
