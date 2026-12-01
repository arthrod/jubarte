// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// Code scanning on jandira-tech/jubarte (#87, #92-#95): one pass of a
// comment regex can leave a comment the removal itself assembles, and HTML
// also ends a comment with "--!>".
import { test } from "node:test";
import assert from "node:assert/strict";
import { stripHtmlComments, unwrapHtmlComment } from "./html-comments.mjs";

test("every comment goes, nested pieces included", () => {
  assert.equal(stripHtmlComments("a<!-- x -->b"), "ab");
  assert.equal(stripHtmlComments("<!<!-- x -->-- y -->z"), "z");
  assert.equal(stripHtmlComments("a<!-- x --!>b"), "ab");
  assert.equal(stripHtmlComments("no comment"), "no comment");
});

test("a comment wrapper is unwrapped whichever end it uses", () => {
  assert.equal(unwrapHtmlComment("  <!-- key: v -->  "), "key: v");
  assert.equal(unwrapHtmlComment("<!-- key: v --!>"), "key: v");
});
