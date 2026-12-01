// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// HTML comments in the engine's Markdown carry no text. One pass of a
// comment regex can leave a comment that the removal itself assembles
// ("<!<!-- x -->-- y -->"), and HTML also ends a comment with "--!>", so
// the removal repeats until nothing changes (code scanning #92-#95).
const COMMENT = /<!--[\s\S]*?--!?>/g;

/** `text` without any HTML comment. */
export function stripHtmlComments(text) {
  let previous;
  let current = text;
  do {
    previous = current;
    current = current.replace(COMMENT, "");
  } while (current !== previous);
  return current;
}

/** The inside of one `<!-- … -->` (or `--!>`) wrapper, trimmed (#87). */
export function unwrapHtmlComment(raw) {
  return raw
    .replace(/^\s*<!--/, "")
    .replace(/--!?>\s*$/, "")
    .trim();
}
