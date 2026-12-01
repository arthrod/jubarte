// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// Code scanning #91: a preset name is escaped whole, backslash included.
import { test } from "node:test";
import assert from "node:assert/strict";
import { escapeRegExp } from "./page-geometry.mjs";

test("every regex special character is escaped", () => {
  const raw = "A4 (ISO) \\ x.y+z*?^$[]{}|";
  assert.ok(new RegExp(`^${escapeRegExp(raw)}$`).test(raw));
  assert.equal(escapeRegExp("Letter (US)"), "Letter \\(US\\)");
});
