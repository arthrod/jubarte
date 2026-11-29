<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Jubarte: Word document tools

This extension runs the bundled native `jubarte mcp` server. Paths are
relative to the workspace root. Every output needs a new path: the server
never overwrites an existing file.

Read `skills/jubarte/SKILL.md` and its references before editing. Use
`docx_read` to obtain paragraph IDs and the source SHA-256, then
`docx_edit_plan` with that hash and an explicit output path. Use `docx_compare`
to compare two versions, `docx_changes` to inspect changes, and `docx_accept`
or `docx_reject` to resolve them. `docx_validate` checks the package;
`docx_view` with `path` and `pages` (for example `[1]`) returns rendered
page PNGs; `docx_preview` and `docx_image` serve the document card.

The slim variant uses host fonts. Check `docx_doctor` before rendering;
reading, editing, comparing and validating do not require fonts.
