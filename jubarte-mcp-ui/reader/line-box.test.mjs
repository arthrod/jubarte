// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// A line's height as Word sets it (#100), checked against the pitch Word drew
// in jubarte-mcp-ui/word-metrics (README, "Line pitch"). Word's PDF sits on a
// 0.24pt grid, and multi-line pitches spread by up to 0.48pt.
import { test } from "node:test";
import assert from "node:assert/strict";
import { lineBox, measureFace } from "./line-box.mjs";

const RULES = {
  auto100: { line: 240, rule: "auto" },
  auto108: { line: 259, rule: "auto" },
  auto150: { line: 360, rule: "auto" },
  auto200: { line: 480, rule: "auto" },
  exact18: { line: 360, rule: "exact" },
  atleast20: { line: 400, rule: "atLeast" },
  atleast8: { line: 160, rule: "atLeast" },
};
const ORDER = Object.keys(RULES);
// Word's measured pitch, in points (word-metrics/README.md).
const WORD = {
  Calibri: {
    10: [12.24, 13.08, 18.36, 24.48, 18, 20.04, 12.24],
    11: [13.44, 14.4, 20.16, 26.88, 18, 19.92, 13.44],
    12: [14.64, 15.84, 22.08, 29.28, 18, 19.92, 14.64],
    14: [17.04, 18.48, 25.68, 34.08, 18, 19.92, 17.04],
  },
  Arial: {
    10: [11.52, 12.48, 17.28, 23.04, 18, 19.92, 11.52],
    11: [12.72, 13.68, 18.96, 25.2, 18, 19.92, 12.72],
    12: [13.68, 14.88, 20.64, 27.6, 18, 20.16, 13.92],
    14: [16.08, 17.28, 24.12, 32.16, 18, 19.92, 16.08],
  },
  "Times New Roman": {
    10: [11.52, 12.36, 17.28, 23.04, 18, 20.04, 11.52],
    11: [12.72, 13.68, 18.96, 25.2, 18, 19.92, 12.72],
    12: [13.92, 14.88, 20.64, 27.6, 18, 20.16, 13.92],
    14: [16.08, 17.28, 24.24, 32.16, 18, 19.92, 16.08],
  },
  "Courier New": {
    10: [11.28, 12.24, 17.04, 22.56, 18, 20.04, 11.28],
    11: [12.48, 13.44, 18.72, 24.96, 18, 20.04, 12.48],
    12: [13.68, 14.64, 20.4, 27.12, 18, 19.92, 13.68],
    14: [15.84, 17.04, 23.76, 31.68, 18, 20.04, 15.84],
  },
};

test("every line height Word drew is matched within its own grid (0.24pt) plus 0.25pt", () => {
  let worst = 0;
  for (const [family, sizes] of Object.entries(WORD))
    for (const [size, row] of Object.entries(sizes))
      row.forEach((want, i) => {
        const got = lineBox(family, Number(size), RULES[ORDER[i]]).height;
        worst = Math.max(worst, Math.abs(got - want));
        assert.ok(
          Math.abs(got - want) <= 0.49,
          `${family} ${size}pt ${ORDER[i]}: ${got.toFixed(2)} vs Word ${want}`,
        );
      });
  assert.ok(worst > 0, "the table was read");
});

test("the text sits inside the line: ascent and descent are the face's, at its size", () => {
  const box = lineBox("Calibri", 11);
  assert.ok(Math.abs(box.ascent - 0.75 * 11) < 1e-6);
  assert.ok(Math.abs(box.descent - 0.25 * 11) < 1e-6);
  assert.ok(box.height >= box.ascent + box.descent);
});

test("no rule means single spacing, and an exact line may be shorter than its text", () => {
  assert.equal(
    lineBox("Arial", 12).height,
    lineBox("Arial", 12, { line: 240, rule: "auto" }).height,
  );
  assert.equal(lineBox("Calibri", 40, { line: 200, rule: "exact" }).height, 10);
});

test("without layout, a family with no twin uses its class's fallback", () => {
  assert.equal(lineBox("Georgia", 11).height, lineBox("Times New Roman", 11).height);
  assert.equal(lineBox(undefined, 11).height, lineBox("Calibri", 11).height);
});

test("K108: the selected source face supplies baseline and auto/atLeast pitch", () => {
  // A source face whose normalized hhea metrics differ from the serif fallback.
  const source = { ascent: 1.1, descent: 0.3, lineGap: 0.2 };
  const measure = (stack) => {
    assert.equal(stack, '"Georgia", "Jubarte Page Serif", serif');
    return source;
  };
  const box = lineBox("Georgia", 10, { line: 360, rule: "auto" }, measure);
  assert.equal(box.ascent, 11);
  assert.equal(box.descent, 3);
  assert.equal(box.height, 24);
  assert.equal(lineBox("Georgia", 10, { line: 200, rule: "atLeast" }, measure).height, 16);
  assert.equal(lineBox("Georgia", 10, { line: 400, rule: "atLeast" }, measure).height, 20);
});

test("K109: exact zero is explicit spacing, not omitted spacing", () => {
  assert.equal(lineBox("Calibri", 11, { line: 0, rule: "exact" }).height, 0);
  assert.ok(lineBox("Calibri", 11).height > 0);
  assert.ok(lineBox("Calibri", 11, { rule: "exact" }).height > 0);
});

// A layout fake, since a DOM without a layout engine reports zero rectangles.
// Geometry comes from the selected fixture face, never the host's installed fonts.
function fontDocument(faces) {
  const elements = [];
  const mounted = new Set();
  const rect = (element) => {
    const [line, text, baseline] = elements.slice(-3);
    const stack = line.style.font.slice("1000px ".length);
    const name = stack.split(", ").find((name) => faces[name]);
    const { ascent, descent, lineGap } = faces[name] ?? Object.values(faces)[0];
    if (element === text)
      return {
        top: -ascent * 1000,
        bottom: descent * 1000,
        width: name ? 1000 : stack.endsWith("monospace") ? 1200 : 900,
      };
    if (element === baseline) return { top: 0 };
    return { height: (ascent + descent + lineGap) * 1000 };
  };
  return {
    mounted,
    body: { append: (element) => mounted.add(element) },
    createElement() {
      const element = {
        style: {},
        append(...children) {
          this.children = children;
        },
        getBoundingClientRect() {
          return rect(this);
        },
        remove() {
          mounted.delete(this);
        },
      };
      elements.push(element);
      return element;
    },
  };
}

test("K108: browser measurement follows source selection and later font loads", () => {
  const faces = {
    '"Jubarte Page Serif"': { ascent: 0.9, descent: 0.2, lineGap: 0.1 },
  };
  const doc = fontDocument(faces);
  const measure = (stack) => measureFace(stack, doc);
  assert.deepEqual(
    lineBox("Georgia", 10, {}, measure),
    lineBox("Georgia", 10, {}, () => undefined),
  );
  // The source face becomes available after an earlier fallback measurement.
  faces['"Georgia"'] = { ascent: 1.1, descent: 0.3, lineGap: 0.2 };
  const box = lineBox("Georgia", 10, {}, measure);
  assert.equal(box.ascent, 11);
  assert.equal(box.descent, 3);
  assert.equal(box.height, 16);
  assert.equal(doc.mounted.size, 0, "measurement nodes are removed");
});

test("unavailable browser layout retains bundled metrics", () => {
  assert.equal(measureFace("serif", {}), undefined);
  for (const fixture of [
    { ascent: 0, descent: 0, lineGap: 0 },
    { ascent: NaN, descent: 0, lineGap: 0 },
    { ascent: -1, descent: 2, lineGap: 0 },
    { ascent: 2, descent: -1, lineGap: 0 },
  ]) {
    const doc = fontDocument({ '"Georgia"': fixture });
    assert.equal(measureFace('"Georgia"', doc), undefined);
    assert.equal(doc.mounted.size, 0);
    assert.deepEqual(
      lineBox("Georgia", 11, {}, (stack) => measureFace(stack, doc)),
      lineBox("Georgia", 11, {}, () => undefined),
    );
  }
});

test("invalid spacing stays single spaced and zero is special only for exact", () => {
  for (const line of [NaN, Infinity, -20]) {
    assert.equal(
      lineBox("Calibri", 11, { line, rule: "exact" }).height,
      lineBox("Calibri", 11).height,
    );
  }
  for (const rule of ["auto", "atLeast"]) {
    assert.equal(lineBox("Calibri", 11, { line: 0, rule }).height, lineBox("Calibri", 11).height);
  }
});

// Literal review oracles, not expectations computed with the implementation.
// Inputs are the installed faces' measured em boxes from review/probe/out/oracle.log.
for (const [family, face, height, ascent] of [
  ["Helvetica", { ascent: 0.92, descent: 0.23, lineGap: 0 }, 14.4, 11.7],
  ["Songti SC", { ascent: 1.06, descent: 0.34, lineGap: 0 }, 21.84, 15.24],
  ["Heiti SC", { ascent: 0.86, descent: 0.14, lineGap: 0.03 }, 15.6, 12.12],
  ["STSong", { ascent: 0.86, descent: 0.14, lineGap: 0 }, 15.6, 12.12],
  ["Hiragino Sans", { ascent: 0.88, descent: 0.12, lineGap: 0.5 }, 15.6, 12.36],
  ["Georgia", { ascent: 0.917, descent: 0.219, lineGap: 0 }, 13.64, 11.0],
]) {
  test(`Word single line and baseline: ${family} 12pt`, () => {
    const box = lineBox(family, 12, {}, () => face);
    assert.ok(Math.abs(box.height - height) < 0.01, `${family}: height ${box.height} vs ${height}`);
    assert.ok(
      Math.abs(box.ascent - ascent) < 0.01,
      `${family}: baseline ${box.ascent} vs ${ascent}`,
    );
    assert.ok(
      Math.abs(lineBox(family, 12, { line: 360 }, () => face).height - height * 1.5) < 0.02,
    );
    assert.ok(
      Math.abs(lineBox(family, 12, { line: 100, rule: "atLeast" }, () => face).height - height) <
        0.01,
    );
    assert.equal(lineBox(family, 12, { line: 360, rule: "exact" }, () => face).height, 18);
  });
}

test("Word family rules do not alter unavailable-face fallbacks or Helvetica Neue", () => {
  const missing = () => undefined;
  assert.deepEqual(lineBox("Helvetica", 12, {}, missing), lineBox("Arial", 12, {}, missing));
  assert.deepEqual(
    lineBox("Songti SC", 12, {}, missing),
    lineBox("Times New Roman", 12, {}, missing),
  );
  const face = () => ({ ascent: 0.9, descent: 0.2, lineGap: 0.1 });
  assert.equal(lineBox("Helvetica Neue", 10, {}, face).ascent, 9);
});

test("Word classification normalizes quoted, localized and full-width family names", () => {
  const face = () => ({ ascent: 0.86, descent: 0.14, lineGap: 0.5 });
  for (const family of ['"Songti SC", serif', "ＭＳ ゴシック", "宋体", "HG創英角ｺﾞｼｯｸUB"]) {
    assert.ok(Math.abs(lineBox(family, 12, {}, face).height - 15.6) < 1e-9, family);
  }
  assert.equal(lineBox(undefined, 10, {}, face).height, 15);
  const doc = fontDocument({ serif: { ascent: 0.9, descent: 0.2, lineGap: 0.1 } });
  assert.ok(measureFace("serif", doc));
});

// Where Word puts the text inside the line (#102, 4c). word-metrics' `lines-*` fixtures give
// each rule's text shift against the auto spacing before it (summary.txt gaps less the pitch
// and the 12pt spacing): an auto multiple puts its extra below the text, at least puts it above,
// and exact sits the baseline at 0.8 of the line. The shifts carry two lines' 0.24pt rounding.
const SHIFT = {
  Calibri: { exact18: 4.56, atleast20: 7.44, atleast8: -0.36 },
  Arial: { exact18: 4.32, atleast20: 7.68, atleast8: -0.48 },
  "Times New Roman": { exact18: 4.92, atleast20: 8.28, atleast8: -0.24 },
  "Courier New": { exact18: 6.48, atleast20: 8.88, atleast8: 0.12 },
};

test("the baseline moves with the line rule as Word moves it, within 1pt", () => {
  for (const [family, shifts] of Object.entries(SHIFT)) {
    const auto = lineBox(family, 10, RULES.auto108).baseline;
    assert.ok(
      Math.abs(lineBox(family, 10, RULES.auto200).baseline - auto) < 0.01,
      `${family} auto200`,
    );
    for (const [rule, want] of Object.entries(shifts)) {
      const got = lineBox(family, 10, RULES[rule]).baseline - auto;
      assert.ok(Math.abs(got - want) <= 1, `${family} ${rule}: ${got.toFixed(2)} vs Word ${want}`);
    }
  }
});

test("a single Calibri 11pt line's baseline is where Word's table fixture draws it", () => {
  // `table`: T00's glyph box starts 0.05pt under the margin; Calibri's box top is 0.952em above
  // the baseline in Word's PDF, so the baseline is 10.52pt down.
  assert.ok(Math.abs(lineBox("Calibri", 11).baseline - 10.52) <= 0.25);
});

test("a run's glyph box comes from its CSS font", async () => {
  const { fontBox } = await import("./line-box.mjs");
  const box = fontBox('italic 700 16px "Times New Roman", "Jubarte Page Serif", serif');
  assert.ok(Math.abs(box.ascent - 0.891113 * 16) < 1e-6);
  assert.ok(Math.abs(box.descent - 0.216309 * 16) < 1e-6);
  assert.equal(fontBox("bad"), null);
});

// Aptos has no twin, but its lines are as tall as Word sets them (#123): its hhea, read from the
// subset Word embeds in its PDFs (074_docx_lots_of_comments_byword.pdf), is 1923 + 577 + 0 of
// 2048 units, the same height as Calibri's, not the Sans class face's 1.1499 em. Word's page 3
// of that document pitches its 10.5pt body at 20.0px (line 1.15) and its table cells at 17.3px.
test("Aptos takes its own line height, whatever face draws its letters (#123)", () => {
  const em = (1923 + 577) / 2048;
  assert.ok(Math.abs(lineBox("Aptos", 10.5).height - 10.5 * em) < 1e-6);
  assert.ok(Math.abs(lineBox("Aptos", 10.5, { line: 276 }).height - 10.5 * em * 1.15) < 1e-6);
  assert.ok(Math.abs(lineBox("Aptos", 10.5, { line: 276 }).height * 4 / 3 - 20.0) < 0.5);
  assert.ok(Math.abs(lineBox("Aptos", 10.5).baseline - 10.5 * 1923 / 2048) < 1e-6);
  // The class face still measures the families it stands for.
  assert.equal(lineBox("Verdana", 11).height, lineBox("Arial", 11).height);
});

test("a family named after an Object property still measures (gitar on arthrod/jubarte#121)", () => {
  for (const family of ["Constructor", "toString", "__proto__", "hasOwnProperty"]) {
    const box = lineBox(family, 11);
    assert.ok(Number.isFinite(box.ascent) && box.ascent > 0, `${family}: ${JSON.stringify(box)}`);
    assert.ok(Number.isFinite(box.height) && box.height > 0, `${family}: ${JSON.stringify(box)}`);
  }
});
