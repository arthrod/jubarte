// SPDX-FileCopyrightText: 2026 Sam Willis
//
// SPDX-License-Identifier: MIT

import { describe, it } from "node:test";
import assert from "node:assert/strict";
import "../../../../../test-support/environment";

import type { LayoutInput, MeasuredDocumentSnapshot, PremirrorOptions } from "@premirror/core";
import { createLayoutInputFromOptions, defaultPremirrorOptions } from "@premirror/core";

import { breakBlockIntoLineDrafts, composeLayout } from "./index";

function makeInput(overrides?: Partial<PremirrorOptions>): LayoutInput {
  return createLayoutInputFromOptions(defaultPremirrorOptions(overrides));
}

function makeSnapshot(text: string): MeasuredDocumentSnapshot {
  return {
    blocks: [
      {
        id: "b1",
        type: "paragraph",
        attrs: {},
        pmRange: { from: 1, to: text.length + 2 },
        runs: [
          {
            id: "r1",
            text,
            font: "normal 400 16px Inter",
            marks: {},
            pmRange: { from: 1, to: text.length + 1 },
          },
        ],
      },
    ],
    measuredRuns: {
      r1: {
        runId: "r1",
        prepared: {},
        widthPx: Math.max(20, text.length * 8),
        textLength: text.length,
      },
    },
  };
}

describe("@premirror/composer", () => {
  it("produces at least one page and frame", () => {
    const out = composeLayout(makeSnapshot("Hello Premirror"), null, makeInput());
    assert.ok(out.pages.length > 0);
    assert.equal(out.pages[0]?.frames.length, 1);
  });

  it("is deterministic for page+fragment structure", () => {
    const snapshot = makeSnapshot("Determinism test paragraph that wraps.");
    const input = makeInput();
    const a = composeLayout(snapshot, null, input);
    const b = composeLayout(snapshot, null, input);
    assert.equal(JSON.stringify(a.pages), JSON.stringify(b.pages));
  });

  it("applies manual page break before a block", () => {
    const snapshot: MeasuredDocumentSnapshot = {
      blocks: [
        {
          id: "b1",
          type: "paragraph",
          attrs: {},
          pmRange: { from: 1, to: 20 },
          runs: [
            {
              id: "r1",
              text: "First block.",
              font: "normal 400 16px Inter",
              marks: {},
              pmRange: { from: 1, to: 12 },
            },
          ],
        },
        {
          id: "b2",
          type: "paragraph",
          attrs: { manualPageBreakBefore: true },
          pmRange: { from: 21, to: 40 },
          runs: [
            {
              id: "r2",
              text: "Second block.",
              font: "normal 400 16px Inter",
              marks: {},
              pmRange: { from: 21, to: 33 },
            },
          ],
        },
      ],
      measuredRuns: {
        r1: { runId: "r1", prepared: {}, widthPx: 80, textLength: 12 },
        r2: { runId: "r2", prepared: {}, widthPx: 90, textLength: 13 },
      },
    };
    const out = composeLayout(snapshot, null, makeInput());
    assert.ok(out.pages.length >= 2);
  });

  it("round-trips mapping positions for a line", () => {
    const out = composeLayout(makeSnapshot("Mapping"), null, makeInput());
    const point = out.mapping.pmPosToLayout(2);
    assert.notEqual(point, null);
    if (!point) return;
    const back = out.mapping.layoutToPmPos(point);
    assert.equal(back, 2);
  });

  it("keeps every line of a word wider than the line non-empty", () => {
    // A word with no boundary is broken mid-word; the word-boundary fixer
    // must not move the whole previous line onto the next and leave it blank.
    const word = "x".repeat(50);
    const snapshot = makeSnapshot(word);
    const lines = breakBlockIntoLineDrafts(snapshot.blocks[0]!, snapshot, 100);
    assert.ok(lines.length > 1, "the word should need several lines");
    for (const line of lines) assert.ok(line.runs.length > 0, "no line may be left empty");
    assert.equal(lines.map((l) => l.runs.map((r) => r.text).join("")).join(""), word);
  });

  it("still moves a split word's start to the next line", () => {
    const snapshot = makeSnapshot("aa bbbbbbbbbbbb");
    const lines = breakBlockIntoLineDrafts(snapshot.blocks[0]!, snapshot, 70);
    const texts = lines.map((l) => l.runs.map((r) => r.text).join(""));
    assert.ok(texts.every((t) => t.length > 0), JSON.stringify(texts));
    assert.equal(texts.join(""), "aa bbbbbbbbbbbb");
  });

  /** A paragraph of `texts`, one run each, 8px a character. */
  function runsSnapshot(texts: string[]): MeasuredDocumentSnapshot {
    let from = 1;
    const runs = texts.map((text, i) => {
      const run = {
        id: `r${i}`,
        text,
        font: "normal 400 16px Inter",
        marks: {},
        pmRange: { from, to: from + text.length },
      };
      from += text.length;
      return run;
    });
    const measuredRuns = Object.fromEntries(
      runs.map((r) => [
        r.id,
        { runId: r.id, prepared: {}, widthPx: Math.max(20, r.text.length * 8), textLength: r.text.length },
      ]),
    );
    return {
      blocks: [{ id: "b1", type: "paragraph", attrs: {}, pmRange: { from: 1, to: from + 1 }, runs }],
      measuredRuns,
    } as MeasuredDocumentSnapshot;
  }
  const lineTexts = (snapshot: MeasuredDocumentSnapshot, width: number) =>
    breakBlockIntoLineDrafts(snapshot.blocks[0]!, snapshot, width).map((l) =>
      l.runs.map((r) => r.text).join(""),
    );

  it("moves the start of a word split across two runs to the next line", () => {
    // The word's start sits in the first run behind other text: the
    // boundary fixer must move it, not leave "bbb" at the line's end
    // (CodeRabbit on arthrod/jubarte#193).
    assert.deepEqual(lineTexts(runsSnapshot(["aa bbb", "bbbbbbbbb"]), 70), [
      "aa ",
      "bbbbbbbbbbbb",
    ]);
  });

  it("does not end a line on a one-letter piece of a hyphenated word", () => {
    // "x-" alone at a line's end is an orphan: the word moves whole
    // (gitar on arthrod/jubarte#140).
    const lines = lineTexts(runsSnapshot(["lorem ipsum ", "x-ray", " ", "z".repeat(30)]), 100);
    assert.equal(lines[0], "lorem ipsum ");
    assert.ok(lines[1]!.startsWith("x-ray"), JSON.stringify(lines));
  });
});
