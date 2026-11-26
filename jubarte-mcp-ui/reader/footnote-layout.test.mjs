// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

import { test } from "node:test";
import assert from "node:assert/strict";
import { createFootnoteAllocator } from "./footnote-layout.js";

// Deterministic measured lines: one character per line, with an explicit
// advance for the runless spacing blocks produced by pagination.
const composeLines = (blocks) => blocks.flatMap((block) => {
  if (block.attrs?.spacer) return [{
    blockId: block.id, pmRange: block.pmRange, runs: [], advance: 12,
  }];
  return block.runs.flatMap((run) => [...run.text].map((text, i) => ({
    blockId: block.id, advance: 10,
    pmRange: { from: run.pmRange.from + i, to: run.pmRange.from + i + 1 },
    runs: [{ ...run, text }],
  })));
});
const paragraph = (id, text, from) => ({
  id, type: "paragraph", attrs: { first: true },
  pmRange: { from, to: from + text.length + 2 },
  runs: [{ id: `${id}-run`, text, pmRange: { from: from + 1, to: from + 1 + text.length } }],
});
const spacer = (id, from) => ({
  id, type: "paragraph", attrs: { spacer: true }, runs: [], pmRange: { from, to: from },
});
const textOf = (page) => page.fragments.flatMap((f) => f.lines.flatMap((l) => l.runs.map((r) => r.text))).join("");

for (const geometry of [{ width: 180, height: 100 }, { width: 200, height: 100 }]) {
  test(`K138: a continued paragraph retains final spacing after refitting to ${geometry.width}x${geometry.height}`, () => {
    const a = createFootnoteAllocator({
      snapshot: { blocks: [], footnotes: [{ id: "1", blocks: [paragraph("p", "AB", 0), spacer("after", 3)] }] },
      composeLines, width: 200, height: 52, lineHeight: 10, warn: assert.fail,
    });
    a.beginPage();
    assert.equal(a.accept([{ runs: [{ footnoteId: "1" }] }], 10, 0), true);
    const first = a.finishPage(0);
    assert.equal(textOf(first), "A");
    assert.equal(a.hasPending, true);
    a.setGeometry(geometry);
    a.beginPage();
    a.fillRemainder();
    const last = a.finishPage(1);
    assert.equal(textOf(last), "B");
    assert.equal(last.fragments[0].height, 20 + 10 + 12, "final fragment includes its 12px space after");
    assert.deepEqual(last.fragments[0].lines.map((l) => l.blockId), ["p", "after"]);
    assert.equal(a.hasPending, false);
  });
}

test("K138: rewrapping preserves upcoming paragraph gaps without replaying consumed spacers", () => {
  const a = createFootnoteAllocator({
    snapshot: { blocks: [], footnotes: [{ id: "1", blocks: [
      paragraph("old", "A", 0), spacer("old-after", 2),
      paragraph("middle", "BC", 3), spacer("middle-after", 6),
      paragraph("last", "D", 7), spacer("last-after", 9),
    ] }] },
    composeLines, width: 200, height: 74, lineHeight: 10, warn: assert.fail,
  });
  a.beginPage();
  assert.equal(a.accept([{ runs: [{ footnoteId: "1" }] }], 10, 0), true);
  const first = a.finishPage(0);
  assert.equal(textOf(first), "AB");
  a.setGeometry({ width: 180, height: 120 });
  a.beginPage();
  a.fillRemainder();
  const last = a.finishPage(1);
  assert.equal(textOf(last), "CD");
  assert.deepEqual(last.fragments[0].lines.map((l) => l.blockId), ["middle", "middle-after", "last", "last-after"]);
  assert.equal(last.fragments[0].height, 20 + 10 + 12 + 10 + 12);
  assert.equal(a.hasPending, false);
});
