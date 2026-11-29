// @vitest-environment jsdom
// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// How read_view's tables, endnotes and sections reach the pages (#45, #46,
// #47). The bodies follow read_view's own output for codex's documents.
import { beforeAll, describe, expect, it } from "vitest";
import { act } from "react";
import { parseJubarte } from "../reader/jubarte.mjs";

let mountPagination, buildSnapshot, applyListGeometry;
beforeAll(async () => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  HTMLCanvasElement.prototype.getContext = () => null;
  ({ mountPagination, buildSnapshot, applyListGeometry } = await import("../reader/pagination.js"));
});

const compose = (markdown, options) => {
  const container = document.createElement("div");
  document.body.append(container);
  const view = mountPagination(container, parseJubarte(markdown), options);
  const out = { composed: view.composed, text: container.textContent, container };
  return { ...out, done: () => (view.destroy(), container.remove()) };
};
const header = (extra = "") => `---\nview: tracked\npage: Letter portrait\n${extra}---\n\n`;
const count = (text, word) => text.split(word).length - 1;
const rows = (n) => Array.from({ length: n }, (_, i) => `|RECORD_${String(i).padStart(3, "0")}|`);

describe("a table repeats its first row only when Word does (#45)", () => {
  it("an engine table without header row repeats draws its first row once", () => {
    const [first, ...rest] = rows(65);
    const { text, composed, done } = compose(
      `${header()}<!-- t0 65x1, cells p0-p64 by row, widths 3.472in, width auto -->\n${first}\n|-|\n${rest.join("\n")}\n`,
    );
    expect(composed.layout.pages.length).toBeGreaterThan(1);
    expect(count(text, "RECORD_000")).toBe(1);
    done();
  });
  it("an engine table with header row repeats repeats it", () => {
    const [first, ...rest] = rows(65);
    const { text, composed, done } = compose(
      `${header()}<!-- t0 65x1, cells p0-p64 by row, widths 3.472in, width auto, header row repeats -->\n${first}\n|-|\n${rest.join("\n")}\n`,
    );
    expect(count(text, "RECORD_000")).toBe(composed.layout.pages.length);
    done();
  });
  it("a hand-written table repeats, as markdown_to_docx writes w:tblHeader", () => {
    const [first, ...rest] = rows(65);
    const { text, composed, done } = compose(`${first}\n|-|\n${rest.join("\n")}\n`);
    expect(count(text, "RECORD_000")).toBe(composed.layout.pages.length);
    done();
  });
});

describe("endnotes follow the body (#46)", () => {
  const after = Array.from(
    { length: 60 },
    (_, i) => `<!-- p${i + 1} -->\nAFTER_${String(i).padStart(2, "0")}`,
  );
  const body = (notes) =>
    `${header()}<!-- p0 -->\nBODY[^1] FOOT[^2]\n\n${after.join("\n\n")}\n\n${notes}\n`;
  it("an endnote is drawn after the last paragraph, not at the foot of its page", () => {
    const { composed, text, container, done } = compose(
      body(
        "<!-- endnotes.p0 Normal -->\n[^1]: ENDNOTE_NINE\n<!-- footnotes.p0 Normal -->\n[^2]: FOOTNOTE_TEN",
      ),
    );
    expect(composed.footnoteFragments.map((f) => String(f.footnoteId))).toEqual(["2"]);
    expect(text.indexOf("ENDNOTE_NINE")).toBeGreaterThan(text.indexOf("AFTER_59"));
    expect(text.indexOf("FOOTNOTE_TEN")).toBeLessThan(text.indexOf("AFTER_59"));
    // Its reference still reaches it, and it leads back.
    const link = container.querySelector('a[href="#paged-fn-1"]');
    expect(link).toBeTruthy();
    const target = container.querySelector("#paged-fn-1");
    expect(target).toBeTruthy();
    expect(container.querySelector(".paged-endnote-separator")).toBeTruthy();
    const last = composed.layout.pages.length - 1;
    const endBlock = composed.snapshot.blocks.find((b) =>
      b.runs?.some((r) => r.text.includes("ENDNOTE_NINE")),
    );
    const onPage = composed.layout.pages.findIndex((p) =>
      p.frames[0].fragments.some((f) => f.blockId === endBlock.id),
    );
    expect(onPage).toBe(last);
    done();
  });
});

describe("sections keep their own pages (#47)", () => {
  const sections = (entry) =>
    `${header(`sections:\n  2: {p2-p2${entry}}\n`)}<!-- p0 -->\nPORTRAIT\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nLANDSCAPE\n`;
  it("a next-page section starts a page of its own size", () => {
    const { composed, done } = compose(sections(", page: Letter landscape"));
    const pages = composed.layout.pages;
    expect(pages.length).toBe(2);
    expect([pages[0].spec.widthPx, pages[0].spec.heightPx]).toEqual([816, 1056]);
    expect([pages[1].spec.widthPx, pages[1].spec.heightPx]).toEqual([1056, 816]);
    expect(pages[1].frames[0].bounds.width).toBe(1056 - 192);
    expect(composed.warnings.join(" ")).not.toMatch(/section/i);
    done();
  });
  it("a section of the same page still starts a new one (Word's nextPage)", () => {
    const { composed, done } = compose(sections(""));
    expect(composed.layout.pages.length).toBe(2);
    done();
  });
  it("a continuous section of the same page flows on", () => {
    const { composed, done } = compose(sections(", page: Letter portrait, starts continuous"));
    expect(composed.layout.pages.length).toBe(1);
    expect(composed.warnings.join(" ")).not.toMatch(/starts/i);
    done();
  });
  it("reads the engine's unquoted setup and returns to the first page after it (the corpus's shape)", () => {
    const { composed, container, done } = compose(
      `${header("sections:\n  2: {p2-p2, page: Letter landscape, margins top 0.65in, right 0.5in, bottom 0.65in, left 0.5in, header/footer 0.5in}\n  3: {p3-p3}\n")}` +
        "<!-- p0 -->\nPORTRAIT\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nLANDSCAPE\n\n<!-- p3 -->\nBACK\n",
    );
    const pages = composed.layout.pages;
    expect(pages.map((p) => [p.spec.widthPx, p.spec.heightPx])).toEqual([
      [816, 1056],
      [1056, 816],
      [816, 1056],
    ]);
    const bounds = pages[1].frames[0].bounds;
    expect([bounds.x, bounds.y, bounds.width]).toEqual([48, expect.closeTo(62.4, 5), 960]);
    expect(composed.warnings.join(" ")).not.toMatch(/Unsupported page setting/);
    const labels = [...container.querySelectorAll(".paged-page-label span:first-child")].map(
      (e) => e.textContent,
    );
    expect(labels).toEqual(["Letter portrait", "Letter landscape", "Letter portrait"]);
    done();
  });
  it("an odd-page section after page 1 leaves page 2 blank", () => {
    const { composed, done } = compose(sections(", page: Letter portrait, starts oddPage"));
    expect(composed.layout.pages.length).toBe(3);
    expect(
      composed.layout.pages[1].frames[0].fragments.filter((f) =>
        f.lines?.some((l) => l.runs.length),
      ).length,
    ).toBe(0);
    done();
  });
});

describe("an empty paragraph whose mark alone is tracked (#133)", () => {
  // b102: `<!-- p1 center, size 14pt -->\n¶{r3 @M}` is an empty paragraph with an inserted mark;
  // Word, showing markup, draws its line, as for any empty paragraph.
  const top = (composed, text) => {
    for (const page of composed.layout.pages)
      for (const f of page.frames[0].fragments)
        for (const l of f.lines || []) if (l.runs?.some((r) => r.text === text)) return l.y;
    return null;
  };
  const doc = (p1) => `${header()}<!-- p0 -->\nFIRST\n\n${p1}\n\n<!-- p2 -->\nSECOND\n`;
  it("takes the room of an empty paragraph, not none", () => {
    const tracked = compose(doc("<!-- p1 center, size 14pt -->\n¶{r3 @A}"));
    const plain = compose(doc("<!-- p1 empty, center, size 14pt -->"));
    const none = compose(doc("").replace("\n\n\n\n", "\n\n"));
    const gap = (c) => top(c.composed, "SECOND") - top(c.composed, "FIRST");
    expect(gap(plain)).toBeGreaterThan(gap(none) + 10);
    expect(gap(tracked)).toBeCloseTo(gap(plain), 3);
    for (const c of [tracked, plain, none]) c.done();
  });
});

describe("an empty paragraph's page break (#48)", () => {
  it("K156: a mark-only paragraph causes one page transition and keeps its empty line", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 -->\nBEFORE\n\n<!-- p1 page-break -->\n¶{r3 @A}\n\n<!-- p2 -->\nAFTER\n`,
    );
    try {
      expect(composed.layout.pages.length).toBe(2);
      const blocks = composed.snapshot.blocks.filter((b) => !b.attrs.spacer);
      expect(blocks.map((b) => b.attrs.sourceData.agentId)).toEqual(["p0", "p1", "p2"]);
      expect(blocks.filter((b) => b.attrs.manualPageBreakBefore)).toHaveLength(1);
      const fragments = composed.layout.pages[1].frames.flatMap((f) => f.fragments);
      const empty = fragments.find((f) => f.blockId === blocks[1].id);
      const after = fragments.find((f) => f.blockId === blocks[2].id);
      expect(empty.lines.length).toBeGreaterThan(0);
      expect(after.lines[0].y).toBeGreaterThan(empty.lines[0].y);
    } finally {
      done();
    }
  });

  it("K156: an empty id line causes one page transition and keeps its empty line", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 -->\nBEFORE\n\n<!-- p1 empty, page-break -->\n\n<!-- p2 -->\nAFTER\n`,
    );
    try {
      expect(composed.layout.pages.length).toBe(2);
      const blocks = composed.snapshot.blocks.filter((b) => !b.attrs.spacer);
      expect(blocks.map((b) => b.attrs.sourceData.agentId)).toEqual(["p0", "p1", "p2"]);
      expect(
        blocks.filter((b) => b.attrs.manualPageBreakBefore).map((b) => b.attrs.sourceData.agentId),
      ).toEqual(["p1"]);
      const fragments = composed.layout.pages[1].frames.flatMap((f) => f.fragments);
      const empty = fragments.find((f) => f.blockId === blocks[1].id);
      const after = fragments.find((f) => f.blockId === blocks[2].id);
      expect(empty.lines.length).toBeGreaterThan(0);
      expect(after.lines[0].y).toBeGreaterThan(empty.lines[0].y);
    } finally {
      done();
    }
  });

  it("starts the next paragraph on a new page, as in b107", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 -->\nheader-no-rels\n\n<!-- p1 page-break -->\n\n<!-- p2 -->\nSecond page\n`,
    );
    const pages = composed.layout.pages;
    expect(pages.length).toBe(2);
    const second = composed.snapshot.blocks.find((b) =>
      b.runs?.some((r) => r.text.includes("Second page")),
    );
    expect(pages[1].frames[0].fragments.some((f) => f.blockId === second.id)).toBe(true);
    done();
  });
  // Word, showing markup, breaks at a page break inserted or deleted with tracking (b077: 3 pages).
  for (const kind of ["page-break-del", "page-break-ins"])
    it(`a tracked ${kind} still breaks the page in the tracked view (#131)`, () => {
      const { composed, container, done } = compose(
        `${header()}<!-- p0 -->\nFIRST\n\n<!-- p1 ${kind} r1 @A -->\n\n<!-- p2 -->\nSECOND\n`,
      );
      expect(composed.layout.pages.length).toBe(2);
      const second = composed.snapshot.blocks.find((b) =>
        b.runs?.some((r) => r.text.includes("SECOND")),
      );
      expect(
        composed.layout.pages[1].frames[0].fragments.some((f) => f.blockId === second.id),
      ).toBe(true);
      expect(container.querySelector(".paged-page-break-change")?.textContent).toBe(
        `Page break ${kind.endsWith("ins") ? "inserted" : "deleted"} · r1 @A`,
      );
      done();
    });

  for (const [change, mode, pages] of [
    ["ins", "tracked", 2],
    ["del", "tracked", 2],
    ["ins", "accepted", 2],
    ["del", "accepted", 1],
    ["ins", "original", 1],
    ["del", "original", 2],
  ]) {
    for (const shape of ["own", "carried", "empty"]) {
      it(`${shape} page-break-${change} has ${pages} pages in ${mode} (#134 K143)`, () => {
        const directive = `<!-- p1 page-break-${change} r1 @A${shape === "empty" ? ", empty" : ""} -->`;
        const source = `${header()}<!-- p0 -->\nFIRST\n\n${directive}\n\n${shape === "own" ? "" : "<!-- p2 -->\n"}SECOND\n`;
        const { composed, container, done } = compose(source, { mode });
        try {
          expect(composed.layout.pages.length).toBe(pages);
          expect(container.textContent).toContain("SECOND");
          expect(container.querySelectorAll(".paged-page-break-change").length).toBe(
            mode === "tracked" ? 1 : 0,
          );
        } finally {
          done();
        }
      });
    }
  }

  // The break-only paragraph p1 carries its break onto p2; when the view hides
  // p2, the break still survives and lands on the next visible paragraph.
  for (const [change, inner, mode] of [
    ["ins", "{--GONE--}", "accepted"],
    ["del", "{++NEW++}", "original"],
  ])
    it(`a page-break-${change} carried onto a paragraph ${mode} hides still breaks the page (CodeRabbit on #134)`, () => {
      const { composed, container, done } = compose(
        `${header()}<!-- p0 -->\nFIRST\n\n<!-- p1 page-break-${change} r1 @A -->\n\n<!-- p2 -->\n${inner}\n\n<!-- p3 -->\nLAST\n`,
        { mode },
      );
      try {
        expect(composed.layout.pages.length).toBe(2);
        expect(container.textContent).toContain("LAST");
      } finally {
        done();
      }
    });

  it("retains the full page-break attribution when the label is truncated (#134 K141)", () => {
    const tags = Array.from({ length: 20 }, (_, i) => `r${i + 1} @LongAuthorName`).join("; ");
    const { container, done } = compose(
      `${header()}FIRST\n\n<!-- p1 page-break-ins ${tags} -->\nSECOND\n`,
    );
    try {
      const label = container.querySelector(".paged-page-break-change");
      expect(label.textContent).toBe(`Page break inserted · ${tags}`);
      expect(label.title).toBe(label.textContent);
    } finally {
      done();
    }
  });
});

describe("sections and their notes (#49)", () => {
  it("a footnote on a portrait page after a landscape section wraps to that page", () => {
    const note = "word ".repeat(100).trim();
    const { composed, done } = compose(
      "---\nview: tracked\npage: Letter landscape, margins 1in, header/footer 0.5in\nsections:\n  2: {p2-p2, page: Letter portrait, margins 1in, header/footer 0.5in}\n---\n\n" +
        `<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nSECOND[^1]\n\n<!-- footnotes.p0 Normal -->\n[^1]: ${note}\n`,
    );
    const fragments = composed.footnoteFragments;
    expect(fragments.length).toBeGreaterThan(0);
    for (const fragment of fragments) {
      const page = composed.layout.pages[fragment.pageIndex];
      const content = page.spec.widthPx - page.margins.leftPx - page.margins.rightPx;
      const right = Math.max(
        ...fragment.lines.flatMap((l) => l.runs.map((r) => r.x + (r.width ?? 0))),
      );
      expect(right).toBeLessThanOrEqual(content + 1);
    }
    done();
  });
  it("an empty section keeps its own blank page and the next section its setup", () => {
    const { composed, done } = compose(
      `${header("sections:\n  2: {p2-p2, page: Letter landscape, margins 1in, header/footer 0.5in}\n  3: {p3-p3, page: A4 portrait, margins 1in, header/footer 0.5in}\n")}` +
        "<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\n\n<!-- p2 section-break -->\n\n<!-- p3 -->\nTHIRD\n",
    );
    const pages = composed.layout.pages;
    expect(pages.map((p) => Math.round(p.spec.widthPx))).toEqual([816, 1056, 794]);
    expect(composed.warnings.join(" ")).not.toMatch(/does not show/);
    done();
  });
});

const bodyRuns = (composed, pageIndex) =>
  composed.layout.pages[pageIndex].frames[0].fragments.flatMap((f) =>
    (f.lines || []).flatMap((l) => l.runs.filter((r) => r.text?.trim())),
  );
const contentWidth = (page) => page.spec.widthPx - page.margins.leftPx - page.margins.rightPx;

describe("continued notes, continuous margins and alignment (#50)", () => {
  it("a note continued across a width change draws each word once", () => {
    const words = Array.from({ length: 1800 }, (_, i) => `N${String(i).padStart(4, "0")}`);
    const { composed, done } = compose(
      "---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p2-p2, page: Letter landscape, margins 1in, header/footer 0.5in}\n---\n\n" +
        `<!-- p0 -->\nFIRST[^1]\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nSECOND\n\n<!-- footnotes.p0 Normal -->\n[^1]: ${words.join(" ")}\n`,
    );
    const drawn = composed.footnoteFragments
      .flatMap((f) => f.lines.flatMap((l) => l.runs.map((r) => r.text)))
      .join("")
      .split(/\s+/)
      .filter(Boolean);
    expect(drawn.length).toBe(1800);
    expect(new Set(drawn).size).toBe(1800);
    done();
  });
  it("a continuous section's left and right margins apply at the break", () => {
    const words = Array.from({ length: 1200 }, (_, i) => `P${String(i).padStart(4, "0")}`).join(
      " ",
    );
    const { composed, done } = compose(
      "---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p2-p2, page: Letter portrait, margins top 1in, right 2in, bottom 1in, left 2in, header/footer 0.5in, starts continuous}\n---\n\n" +
        `<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\n${words}\n`,
    );
    const first = composed.layout.pages[0];
    // On page 1 the section's text column starts 96px further right and is 432px wide.
    const runs = bodyRuns(composed, 0).filter((r) => r.text.startsWith("P"));
    expect(runs.length).toBeGreaterThan(0);
    expect(Math.min(...runs.map((r) => r.x))).toBeGreaterThanOrEqual(96 - 0.5);
    expect(Math.max(...runs.map((r) => r.x + r.width))).toBeLessThanOrEqual(96 + 432 + 8);
    for (const [i, page] of composed.layout.pages.entries()) {
      const right = Math.max(...bodyRuns(composed, i).map((r) => r.x + r.width));
      expect(right, `page ${i + 1}`).toBeLessThanOrEqual(contentWidth(i ? page : first) + 8);
    }
    done();
  });
  it("right and centre alignment place the line against the edge or the middle", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 right -->\nRIGHTWORD\n\n<!-- p1 center -->\nCENTREWORD\n\n<!-- p2 -->\nLEFTWORD\n`,
    );
    const width = contentWidth(composed.layout.pages[0]);
    const run = (word) => bodyRuns(composed, 0).find((r) => r.text.includes(word));
    const right = run("RIGHTWORD"),
      centre = run("CENTREWORD"),
      left = run("LEFTWORD");
    expect(right.x + right.width).toBeCloseTo(width, 0);
    expect(centre.x + centre.width / 2).toBeCloseTo(width / 2, 0);
    expect(left.x).toBe(0);
    done();
  });
});

describe("list numbers in continuous sections and right-to-left lines (#51)", () => {
  it("a list number moves with its text to a continuous section's margin", () => {
    const { container, done } = compose(
      "---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p2-p3, page: Letter portrait, margins top 1in, right 2in, bottom 1in, left 2in, header/footer 0.5in, starts continuous}\n---\n\n" +
        '<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\nBREAK\n\n<!-- p2 ListParagraph num "1." -->\n1. SECOND\n\n<!-- p3 ListParagraph num "2." -->\n2. THIRD\n',
    );
    const markers = [...container.querySelectorAll(".paged-marker")];
    expect(markers.length).toBe(2);
    for (const marker of markers) {
      const block = marker.parentElement;
      const word = [...block.querySelectorAll(".premirror-run")].find((r) =>
        /SECOND|THIRD/.test(r.textContent),
      );
      const markerRight = parseFloat(marker.style.left) + parseFloat(marker.style.width);
      expect(markerRight).toBeLessThanOrEqual(parseFloat(word.style.left) + 0.5);
      expect(markerRight).toBeGreaterThan(96);
    }
    done();
  });
  it("a right-to-left line runs its words from the right, across formatting", () => {
    const { composed, container, done } = compose(
      `${header()}<!-- p0 right -->\nمرحبا **بكم** اليوم\n`,
    );
    // Each span reads right to left too, so a run's trailing space falls between the words.
    const spans = [...container.querySelectorAll(".premirror-run")].filter((r) =>
      r.textContent.trim(),
    );
    expect(spans.length).toBe(3);
    for (const span of spans) expect(span.getAttribute("dir")).toBe("rtl");
    const runs = bodyRuns(composed, 0);
    const at = (word) => runs.find((r) => r.text.includes(word));
    const first = at("مرحبا"),
      second = at("بكم"),
      third = at("اليوم");
    expect(first.x).toBeGreaterThan(second.x);
    expect(second.x).toBeGreaterThan(third.x);
    const width = contentWidth(composed.layout.pages[0]);
    expect(first.x + first.width).toBeGreaterThan(width - 12);
    done();
  });
});

describe("mixed directions keep each phrase's order across formatting (#53)", () => {
  const order = (composed, words) => {
    const runs = bodyRuns(composed, 0);
    return words.map((w) => runs.find((r) => r.text.includes(w)).x);
  };
  it("an English phrase inside a right-to-left line reads left to right", () => {
    const { composed, container, done } = compose(
      `${header()}<!-- p0 right -->\nمرحبا **hello** world\n`,
    );
    const [arabic, hello, world] = order(composed, ["مرحبا", "hello", "world"]);
    expect(hello).toBeLessThan(world);
    expect(arabic).toBeGreaterThan(world);
    const dirs = [...container.querySelectorAll(".premirror-run")].map((s) => [
      s.textContent.trim(),
      s.getAttribute("dir"),
    ]);
    expect(dirs).toContainEqual(["مرحبا", "rtl"]);
    expect(dirs).toContainEqual(["hello", "ltr"]);
    done();
  });
  it("an Arabic phrase inside an English line reads right to left", () => {
    const { composed, done } = compose(`${header()}<!-- p0 -->\nSay **مرحبا** بكم now\n`);
    const [say, first, second, now] = order(composed, ["Say", "مرحبا", "بكم", "now"]);
    expect(say).toBeLessThan(second);
    expect(second).toBeLessThan(first);
    expect(first).toBeLessThan(now);
    done();
  });
});

describe("numbers keep their order inside right-to-left text (#55)", () => {
  it("a number split by formatting reads left to right", () => {
    const { composed, done } = compose(`${header()}<!-- p0 -->\nשלום **12**_34_ עולם\n`);
    const runs = bodyRuns(composed, 0);
    const at = (w) => runs.find((r) => r.text.includes(w)).x;
    expect(at("12")).toBeLessThan(at("34"));
    expect(at("34")).toBeLessThan(at("שלום"));
    expect(at("עולם")).toBeLessThan(at("12"));
    done();
  });
  it("a number after English in a right-to-left line stays with it", () => {
    const { composed, done } = compose(`${header()}<!-- p0 -->\nשלום **Room** 12 עולם\n`);
    const runs = bodyRuns(composed, 0);
    const at = (w) => runs.find((r) => r.text.includes(w)).x;
    expect(at("Room")).toBeLessThan(at("12"));
    done();
  });
});

describe("separators and signs belong to their number in right-to-left text (#56)", () => {
  const visual = (composed, chars) =>
    bodyRuns(composed, 0)
      .filter((r) => [...chars].some((c) => r.text.includes(c)))
      .sort((a, b) => a.x - b.x)
      .map((r) => r.text.trim())
      .join("");
  it("a formatted decimal point or thousands comma keeps the number whole", () => {
    for (const [source, number] of [
      ["12<b>.</b>34", "12.34"],
      ["12<b>,</b>345", "12,345"],
      ["<b>$</b>12", "$12"],
      ["12<b>%</b>", "12%"],
      ["12%", "12%"],
      ["$12", "$12"],
      ["12.5", "12.5"],
      ["<b>12</b>% ", "12%"],
      [" $<b>12</b>", "$12"],
      ["<b>12</b>.5", "12.5"],
    ]) {
      const { composed, done } = compose(`${header()}<!-- p0 -->\nשלום ${source} סוף\n`);
      expect(visual(composed, "0123456789.,$%"), source).toBe(number);
      done();
    }
  });
});

describe("links are one control, never swallowed by a comment (#57)", () => {
  const focusable = (container) =>
    [...container.querySelectorAll("a")].filter(
      (a) => a.tabIndex >= 0 && a.getAttribute("aria-hidden") !== "true",
    );
  it("Enter and a click on a commented link reach the link, not the discussion", () => {
    const opened = [];
    const { container, done } = compose(
      `${header()}<!-- p0 -->\nBefore {==[link](https://example.com)==}{>>c0 @A: comment<<} after\n`,
      { onSelect: (id) => opened.push(id) },
    );
    const [link] = focusable(container);
    expect(link.getAttribute("href")).toBe("https://example.com");
    const key = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    link.dispatchEvent(key);
    expect(key.defaultPrevented).toBe(false);
    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    link.addEventListener("click", (e) => e.preventDefault(), { once: true });
    link.dispatchEvent(click);
    expect(opened).toEqual([]);
    const button = link.closest("[role=button]");
    button.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(opened.length).toBe(1);
    done();
  });
  it("a link with formatting inside is one focus stop named by its whole text", () => {
    const { container, done } = compose(
      `${header()}<!-- p0 -->\n[one **two** three](https://example.com)\n`,
    );
    const links = focusable(container);
    expect(links.length).toBe(1);
    expect(links[0].getAttribute("aria-label") ?? links[0].textContent).toBe("one two three");
    expect(container.querySelectorAll("a").length).toBe(3);
    links[0].dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    links[0].focus();
    expect(container.querySelectorAll("a.link-focus").length).toBe(3);
    links[0].blur();
    expect(container.querySelectorAll("a.link-focus").length).toBe(0);
    done();
  });
  it("a link that wraps across lines is one focus stop", () => {
    const words = Array.from({ length: 60 }, (_, i) => `word${i}`).join(" ");
    const { container, done } = compose(
      `${header()}<!-- p0 -->\n[${words}](https://example.com)\n`,
    );
    expect(container.querySelectorAll("a").length).toBeGreaterThan(1);
    const links = focusable(container);
    expect(links.length).toBe(1);
    expect(links[0].getAttribute("aria-label")).toBe(words);
    done();
  });
});

describe("a complete footnote never continues onto another page (#58)", () => {
  it("the spacer after a one-word note on a short page makes no continued page", () => {
    const { composed, container, done } = compose(
      `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 1in\nsections:\n  2: {p2-p2, page: 6x2in landscape, margins 0.5in, header/footer 0.5in}\n---\n\n<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\nBREAK\n\n<!-- p2 -->\nSECOND[^1]\n\n<!-- footnotes.p0 -->\n[^1]: NOTE\n`,
    );
    expect(composed.layout.pages.length).toBe(2);
    expect(container.textContent).not.toContain("(continued)");
    expect(container.textContent).toContain("NOTE");
    done();
  });
  it("a page the text fills exactly starts the next page with text, not a spacer", () => {
    // 6x2in with 0.5in margins: a 96px frame holds three 29px lines.
    const paras = ["A1", "A2", "A3", "B1"].map((t, i) => `<!-- p${i} -->\n${t}`).join("\n\n");
    const { composed, done } = compose(
      `---\nview: tracked\npage: 6x2in landscape, margins 0.5in, header/footer 0.5in\n---\n\n${paras}\n`,
    );
    for (const page of composed.layout.pages.slice(1)) {
      const first = page.frames[0].fragments[0];
      expect(first.blockId.startsWith("space-"), first.blockId).toBe(false);
    }
    done();
  });
});

describe("list markers are Word's, from the engine (#59)", () => {
  const md = [
    "---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\n---\n",
    '<!-- p0 ListParagraph, num "1." -->\n1. Binary Fission',
    '<!-- p1 ListParagraph, num "2." -->\n2. Mitosis\n\n   <!-- p2 ListParagraph, num "a." -->\n   1. Define:',
    "<!-- p3 ListParagraph left 1in -->\nGap",
    '<!-- p4 ListParagraph, num "b.", level 1 -->\n2. Label and Explain:',
    '<!-- p5 ListParagraph, num "3." -->\n3. Meiosis',
  ].join("\n\n");
  it("draws the num label, not the markdown position", () => {
    const { container, done } = compose(md);
    const markers = [...container.querySelectorAll(".paged-marker")].map((m) => m.textContent);
    expect(markers).toEqual(["1.", "2.", "a.", "b.", "3."]);
    done();
  });
  it("indents a paragraph by its level clause, the drafter's nesting", () => {
    const { container, done } = compose(md);
    const left = (text) => {
      const block = [...container.querySelectorAll(".paged-block")].find((b) =>
        b.textContent.includes(text),
      );
      return block.querySelector(".paged-marker").style.left;
    };
    expect(left("Label and Explain")).toBe(left("Define:"));
    expect(left("Label and Explain")).not.toBe(left("Mitosis"));
    done();
  });
});

describe("Arabic-Indic digits are Arabic numbers, class AN (#60)", () => {
  const at = (composed, w) => bodyRuns(composed, 0).find((r) => r.text.includes(w)).x;
  it("two formatted Arabic-Indic numbers after English read right to left as a group", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 -->\nA **\u0661\u0662\u0663** _\u0664\u0665\u0666_\n`,
    );
    expect(at(composed, "A")).toBeLessThan(at(composed, "\u0664\u0665\u0666"));
    expect(at(composed, "\u0664\u0665\u0666")).toBeLessThan(at(composed, "\u0661\u0662\u0663"));
    done();
  });
  it("European digits after English keep reading left to right (W7)", () => {
    const { composed, done } = compose(`${header()}<!-- p0 -->\nA **123** _456_\n`);
    expect(at(composed, "A")).toBeLessThan(at(composed, "123"));
    expect(at(composed, "123")).toBeLessThan(at(composed, "456"));
    done();
  });
});

describe("keep with next reaches past the spacer (#62)", () => {
  it("a keep-next heading moves to the page of the paragraph after it", () => {
    const { composed, done } = compose(
      `---\nview: tracked\npage: 6x3in landscape, margins 0.5in, header/footer 0.5in\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n  "#": Heading1, Calibri bold 16pt, before 12pt, after 4pt, keep-next, keep-lines\n---\n\n<!-- p0 -->\nBEFORE_ONE\n\n<!-- p1 -->\nBEFORE_TWO\n\n<!-- p2 -->\nBEFORE_3\n\n<!-- p3 -->\nBEFORE_4\n\n<!-- p4 -->\nBEFORE_5\n\n<!-- p5 -->\n# KEEP_HEADING\n\n<!-- p6 -->\nFOLLOWING_BODY\n`,
    );
    const pageOf = (text) =>
      composed.layout.pages.findIndex((page) =>
        page.frames[0].fragments.some((f) =>
          (f.lines || []).some((l) => (l.runs || []).some((r) => r.text?.includes(text))),
        ),
      );
    expect(pageOf("FOLLOWING_BODY")).toBeGreaterThan(0);
    expect(pageOf("KEEP_HEADING")).toBe(pageOf("FOLLOWING_BODY"));
    done();
  });
});

describe("paragraph indents are Word's w:ind (#63)", () => {
  const words = (tag) => Array.from({ length: 40 }, (_, i) => `${tag}${i}`).join(" ");
  const lines = (composed, tag) =>
    composed.layout.pages[0].frames[0].fragments.flatMap((f) =>
      (f.lines || [])
        .filter((l) => l.runs.some((r) => r.text?.includes(tag)))
        .map((l) => Math.min(...l.runs.filter((r) => r.text?.trim()).map((r) => r.x))),
    );
  it("left, first-line and hanging indents place the first and following lines", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 -->\n${words("plain")}\n\n<!-- p1 first-line 0.5in, left 1in -->\n${words("ind")}\n\n<!-- p2 hanging 0.5in, left 1in -->\n${words("hang")}\n`,
    );
    const [plain, indented, hanging] = [
      lines(composed, "plain"),
      lines(composed, "ind"),
      lines(composed, "hang"),
    ];
    expect(plain[0]).toBe(0);
    expect(indented[0]).toBeCloseTo(144, 0);
    expect(indented[1]).toBeCloseTo(96, 0);
    expect(hanging[0]).toBeCloseTo(48, 0);
    expect(hanging[1]).toBeCloseTo(96, 0);
    done();
  });
  it("a style's indents reach its paragraphs; a paragraph's own clause wins per side (#96)", () => {
    const styles =
      "styles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n  Hang: Calibri 11pt, indent 1in, hanging 0.5in\n  First: Calibri 11pt, first-line 0.5in\n";
    const { composed, done } = compose(
      `${header(styles)}<!-- p0 Hang -->\n${words("sty")}\n\n<!-- p1 Hang, left 2in -->\n${words("own")}\n\n<!-- p2 First -->\n${words("fst")}\n\n<!-- p3 Hang, first-line 0.25in -->\n${words("pair")}\n`,
    );
    const [styled, own, first] = [
      lines(composed, "sty"),
      lines(composed, "own"),
      lines(composed, "fst"),
    ];
    // Word's PDF: the paragraph's own first-line replaces the style's hanging, the style's left stays.
    const pair = lines(composed, "pair");
    expect(pair[0]).toBeCloseTo(120, 0);
    expect(pair[1]).toBeCloseTo(96, 0);
    expect(styled[0]).toBeCloseTo(48, 0);
    expect(styled[1]).toBeCloseTo(96, 0);
    expect(own[0]).toBeCloseTo(144, 0);
    expect(own[1]).toBeCloseTo(192, 0);
    expect(first[0]).toBeCloseTo(48, 0);
    expect(first[1]).toBe(0);
    done();
  });
  it("a list paragraph's own indents place its label and lines as Word does (#138)", () => {
    // b081 p31: Word draws the label at the first-line indent, the text at the next 0.5in tab
    // stop, and the following lines at the left indent.
    const { container, composed, done } = compose(
      `${header()}<!-- p0 justify, first-line 0.4924in, left 0in, num "2." -->\n2. ${words("lst")}\n\n<!-- p1 hanging 0.25in, left 0.5in, num "3." -->\n3. ${words("hng")}\n`,
    );
    const [list, hang] = [lines(composed, "lst"), lines(composed, "hng")];
    expect(list[0]).toBeCloseTo(96, 0);
    expect(list[1]).toBeCloseTo(0, 0);
    expect(hang[0]).toBeCloseTo(48, 0);
    expect(hang[1]).toBeCloseTo(48, 0);
    const markers = [...container.querySelectorAll(".paged-marker")].map((m) => parseFloat(m.style.left));
    expect(markers[0]).toBeCloseTo(0.4924 * 96, 0);
    expect(markers[1]).toBeCloseTo(24, 0);
    done();
  });
  it.each(["**lead**", "*lead*", "`lead`"])("K166: inline %s leaves the list marker font and tab unchanged", (lead) => {
    // Premirror exposes measureSnapshot, but no font-measurement test utility.
    // This in-memory implementation makes a changed marker face cross a tab stop.
    const runtime = {
      measureSnapshot(snapshot) {
        return { ...snapshot, measuredRuns: Object.fromEntries(snapshot.blocks.flatMap((b) =>
          b.runs.map((r) => [r.id, { widthPx: /700|italic|JetBrains/.test(r.font) ? 50 : 20 }]),
        )) };
      },
    };
    const marker = (text, style = "Calibri 11pt") => {
      const snapshot = buildSnapshot(parseJubarte(
        `${header(`styles:\n  Normal: ${style}\n`)}<!-- p0 Normal, left 0.5in, hanging 0.25in, num "1." -->\n1. ${text} rest\n`,
      ));
      applyListGeometry(snapshot, runtime);
      return snapshot.blocks.find((b) => b.attrs.context?.list).attrs;
    };
    const plain = marker("lead"), marked = marker(lead);
    expect(plain.markerGeometry.width).toBe(20);
    expect(plain.listIndent.first).toBe(48);
    expect(marked.markerGeometry).toEqual(plain.markerGeometry);
    expect(marked.listIndent).toEqual(plain.listIndent);
    // Paragraph formatting still controls the marker independently of inline marks.
    const styled = marker("lead", "Arial bold italic 14pt");
    expect(styled.markerGeometry.font).toContain('italic 700');
    expect(styled.markerGeometry.font).toContain('Arial');
    expect(styled.markerGeometry.font).toContain(`${14 * 4 / 3}px`);
    expect(styled.markerGeometry.width).toBe(50);
    expect(styled.listIndent.first).toBe(96);
  });
  it("K167: a right-only list indent narrows wrapping without changing default left geometry", () => {
    const render = (right) => compose(
      `${header()}<!-- p0${right ? ', right 1in' : ''}, num "1." -->\n1. ${words("rightlist")}\n`,
    );
    const plain = render(false), narrow = render(true);
    try {
      const block = (view) => view.composed.snapshot.blocks.find((b) => b.attrs.context?.list);
      const drawn = (view) => view.composed.layout.pages.flatMap((p) => p.frames.flatMap((f) =>
        f.fragments.filter((f) => f.blockId === block(view).id).flatMap((f) => f.lines),
      ));
      const edge = (view) => Math.max(...drawn(view).flatMap((l) =>
        l.runs.filter((r) => r.text.trim()).map((r) => r.x + r.width),
      ));
      const limit = contentWidth(narrow.composed.layout.pages[0]) - 96;
      expect(edge(narrow)).toBeLessThanOrEqual(limit + 1);
      expect(edge(plain)).toBeGreaterThan(limit);
      expect(drawn(narrow).length).toBeGreaterThan(drawn(plain).length);
      expect(block(narrow).attrs.markerGeometry).toEqual(block(plain).attrs.markerGeometry);
      expect(lines(narrow.composed, "rightlist")).toEqual(
        Array(drawn(narrow).length).fill(lines(plain.composed, "rightlist")[0]),
      );
    } finally { plain.done(); narrow.done(); }
  });
  it.each([
    ["", "left 1in, hanging 0.5in, right 0.25in", 48, 96, 96],
    [", left 2in", "left 2in, hanging 0.5in, right 0.25in", 144, 192, 192],
    [", first-line 0.25in", "left 1in, first-line 0.25in, right 0.25in", 120, 144, 96],
    [", hanging 0in, right 0in", "left 1in, hanging 0in, right 0in", 96, 144, 96],
  ])("K168: parsed list style indents match direct indents with own overrides %s", (own, direct, label, first, rest) => {
    const styles = "styles:\n  Normal: Calibri 11pt\n  List: Calibri 11pt, indent 1in, hanging 0.5in, right 0.25in\n";
    const styled = compose(`${header(styles)}<!-- p0 List${own}, num "1." -->\n1. ${words("stylelist")}\n`);
    const explicit = compose(`${header(styles)}<!-- p0 Normal, ${direct}, num "1." -->\n1. ${words("stylelist")}\n`);
    try {
      const attrs = (view) => view.composed.snapshot.blocks.find((b) => b.attrs.context?.list).attrs;
      expect(attrs(styled).sourceData.documentStyle.indents).toEqual({left: 1, hanging: 0.5, right: 0.25});
      expect(attrs(styled).listIndent).toEqual(attrs(explicit).listIndent);
      expect(attrs(styled).markerGeometry).toEqual(attrs(explicit).markerGeometry);
      expect(attrs(styled).markerGeometry.left).toBe(label);
      const starts = lines(styled.composed, "stylelist");
      expect(starts.length).toBeGreaterThan(1);
      expect(starts[0]).toBe(first);
      expect(starts[1]).toBe(rest);
      expect(starts).toEqual(lines(explicit.composed, "stylelist"));
      const drawn = (view) => view.composed.layout.pages.flatMap((p) => p.frames.flatMap((f) =>
        f.fragments.flatMap((f) => f.lines.flatMap((l) => l.runs.map((r) => [r.text, r.x, r.width]))),
      ));
      expect(drawn(styled)).toEqual(drawn(explicit));
    } finally { styled.done(); explicit.done(); }
  });
  it("a manual line break continues the paragraph: the first-line indent applies once (#66)", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 first-line 1in -->\nFIRST\\\nSECOND\n\n<!-- p1 hanging 0.5in, left 1in -->\nHFIRST\\\nHSECOND\n`,
    );
    expect(lines(composed, "FIRST")[0]).toBeCloseTo(96, 0);
    expect(lines(composed, "SECOND")[0]).toBe(0);
    expect(lines(composed, "HFIRST")[0]).toBeCloseTo(48, 0);
    expect(lines(composed, "HSECOND")[0]).toBeCloseTo(96, 0);
    done();
  });
  it("a word wider than the line keeps the paragraph's indents (#72)", () => {
    const long = "X".repeat(150);
    const { composed, done } = compose(
      `${header()}<!-- p0 first-line 0.5in -->\nF${long}\n\n<!-- p1 hanging 0.5in, left 0.5in -->\nH${long}\n`,
    );
    const starts = (tag) =>
      composed.layout.pages[0].frames[0].fragments
        .filter((f) => (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))))
        .flatMap((f) => f.lines.map((l) => Math.round(Math.min(...l.runs.map((r) => r.x)))));
    const first = starts("F"),
      hanging = starts("H");
    expect(first[0]).toBe(48);
    expect(first[1]).toBe(0);
    expect(hanging[0]).toBe(0);
    expect(hanging[1]).toBe(48);
    done();
  });
  it("a right indent narrows the lines", () => {
    const { composed, done } = compose(`${header()}<!-- p0 right 2in -->\n${words("narrow")}\n`);
    const right = Math.max(...bodyRuns(composed, 0).map((r) => r.x + r.width));
    expect(right).toBeLessThanOrEqual(contentWidth(composed.layout.pages[0]) - 192 + 1);
    done();
  });
  it("negative indents run into the margin, as Word draws them (#83)", () => {
    const { composed, done } = compose(
      `${header()}<!-- p0 hanging 0in, left -0.5in -->\n${words("neg")}\n\n<!-- p1 hanging 0.5in, left 0in -->\n${words("hz")}\n\n<!-- p2 right -1in -->\n${words("wide")}\n`,
    );
    const negative = lines(composed, "neg"),
      hanging = lines(composed, "hz");
    expect(negative[0]).toBeCloseTo(-48, 0);
    expect(negative[1]).toBeCloseTo(-48, 0);
    expect(hanging[0]).toBeCloseTo(-48, 0);
    expect(hanging[1]).toBe(0);
    const right = Math.max(
      ...composed.layout.pages[0].frames[0].fragments
        .flatMap((f) => (f.lines || []).filter((l) => l.runs.some((r) => r.text?.includes("wide"))))
        .flatMap((l) => l.runs.filter((r) => r.text?.trim()).map((r) => r.x + r.width)),
    );
    expect(right).toBeGreaterThan(contentWidth(composed.layout.pages[0]) + 24);
    done();
  });
});

describe("a table narrower than the text area keeps Word's width (#65)", () => {
  it("a fixed 3in table in a landscape section draws 3in wide", () => {
    const { composed, done } = compose(
      `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p1-p5, page: Letter landscape, margins 1in, header/footer 0.5in}\n---\n\n<!-- p0 section-break -->\nFIRST\n\n<!-- t0 2x2, cells p1-p4 by row, widths 1.5in 1.5in, width 3in, layout fixed, header row repeats -->\n|COL1|COL2|\n|-|-|\n|LEFT|RIGHT|\n\n<!-- p5 empty -->\n`,
    );
    const t = composed.tableFragments.find((f) => f.pageIndex === 1);
    expect(t).toBeTruthy();
    expect(Math.round(t.width)).toBe(288);
    expect(
      t.columnWidths?.map(Math.round) ??
        t.cells.filter((c) => c.rowIndex === 0).map((c) => Math.round(c.width)),
    ).toEqual([144, 144]);
    done();
  });
});

describe("a table's layout and place are Word's (#67, #68, #69)", () => {
  const doc = (head, cell = "LEFT") =>
    `---\nview: tracked\npage: Letter landscape, margins 1in, header/footer 0.5in\n---\n\n<!-- ${head} -->\n|COL1|COL2|\n|-|-|\n|${cell}|RIGHT|\n`;
  const table = (markdown) => {
    const { composed, done } = compose(markdown);
    const t = composed.tableFragments[0];
    const runs = composed.layout.pages[0].frames[0].fragments
      .filter((f) => f.tableCell)
      .flatMap((f) => f.lines.flatMap((l) => l.runs));
    done();
    return { t, runs };
  };
  it("a fixed-layout table keeps its grid width; a long word breaks inside its column (#67)", () => {
    const { t } = table(
      doc(
        "t0 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, layout fixed",
        "W".repeat(60),
      ),
    );
    expect(Math.round(t.width)).toBe(288);
    expect(t.columnWidths.map(Math.round)).toEqual([144, 144]);
    // The broken word starts on the cell's first line: no empty lines before it.
    const cell = t.cells.find((c) => c.rowIndex === 1 && c.columnIndex === 0);
    expect(cell.lines[0].runs.map((r) => r.text).join("")).toMatch(/^W+$/);
  });
  it("a fixed-layout table lends a wide column's room to a word that fits the table (b097)", () => {
    const { t } = table(
      doc(
        "t0 2x2, cells p0-p3 by row, widths 0.4in 2.6in, width 3in, layout fixed",
        "Interdependencies",
      ),
    );
    expect(Math.round(t.width)).toBe(288);
    expect(t.columnWidths[0]).toBeGreaterThan(0.4 * 96);
  });
  it("an autofit table still grows for a long word", () => {
    const { t } = table(
      doc("t0 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in", "W".repeat(60)),
    );
    expect(t.width).toBeGreaterThan(288);
  });
  it("a centred or right-aligned table sits where Word puts it (#68)", () => {
    const centre = table(
      doc("t0 center 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, layout fixed"),
    );
    const right = table(
      doc("t0 right 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, layout fixed"),
    );
    const left = table(
      doc("t0 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, layout fixed"),
    );
    expect(Math.round(centre.t.x - left.t.x)).toBe(288);
    expect(Math.round(right.t.x - left.t.x)).toBe(576);
    const first = (r) =>
      Math.min(...r.runs.filter((x) => x.text?.includes("COL1")).map((x) => x.x));
    expect(Math.round(first(centre) - first(left))).toBe(288);
  });
  it("a table's indent moves it in from the margin (#69)", () => {
    const left = table(
      doc("t0 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, layout fixed"),
    );
    const indented = table(
      doc("t0 2x2, cells p0-p3 by row, widths 1.5in 1.5in, width 3in, indent 0.5in, layout fixed"),
    );
    expect(Math.round(indented.t.x - left.t.x)).toBe(48);
  });
});

describe("a table row splits across pages, as Word's rows do by default (#70)", () => {
  it("a tall row starts under the rows before it and continues on the next page", () => {
    const cell = Array.from({ length: 14 }, (_, i) => `ROW2_LINE_${i}_`).join("<br/>");
    const { composed, done } = compose(
      `---\nview: tracked\npage: A4 portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p1-p3, page: 6x4in landscape, margins 1in, header/footer 0.5in}\n---\n\n<!-- p0 section-break -->\nFIRST\n\n<!-- t0 2x1, cells p1-p2 by row, width auto -->\n|ROW1|\n|-|\n|${cell}|\n\n<!-- p3 empty -->\n`,
    );
    const onPage = (i) =>
      composed.layout.pages[i].frames[0].fragments
        .flatMap((f) => (f.lines || []).flatMap((l) => l.runs.map((r) => r.text)))
        .join(" ");
    expect(onPage(1)).toContain("ROW1");
    expect(onPage(1)).toContain("ROW2_LINE_0");
    // Nothing repeats and nothing is lost: the row continues where page 2 ended.
    const all = composed.layout.pages.map((_, i) => onPage(i)).join(" ");
    for (let i = 0; i < 14; i++) expect(all.split(`ROW2_LINE_${i}_`).length - 1).toBe(1);
    expect(onPage(2)).toContain("ROW2_LINE_13_");
    done();
  });
});

describe("a row Word keeps on one page moves whole (#71)", () => {
  const doc71 = (lines, clause) => {
    const cell = Array.from({ length: lines }, (_, i) => `ROW2_LINE_${i}`).join("<br/>");
    return `---\nview: tracked\npage: A4 portrait, margins 1in, header/footer 0.5in\nsections:\n  2: {p1-p3, page: 6x4in landscape, margins 1in, header/footer 0.5in}\n---\n\n<!-- p0 section-break -->\nFIRST\n\n<!-- t0 2x1, cells p1-p2 by row, width auto${clause} -->\n|ROW1|\n|-|\n|${cell}|\n\n<!-- p3 empty -->\n`;
  };
  const pagesOf = (composed, tag) =>
    composed.layout.pages.flatMap((p, i) =>
      p.frames[0].fragments.some((f) =>
        (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))),
      )
        ? [i]
        : [],
    );
  it("a cant-split row that fits a page starts on the next one", () => {
    const { composed, done } = compose(doc71(10, ", cant-split t0.row1"));
    expect(pagesOf(composed, "ROW1")).toEqual([1]);
    expect(pagesOf(composed, "ROW2_LINE_")).toEqual([2]);
    done();
  });
  it("a table's first row, kept on one page, leaves the text above it and moves whole", () => {
    const cell = Array.from({ length: 10 }, (_, i) => `ROW2_LINE_${i}`).join("<br/>");
    const source = (clause) =>
      `---\nview: tracked\npage: 6x4in landscape, margins 1in, header/footer 0.5in\n---\n\n<!-- p0 -->\nFIRST  \nSECOND  \nTHIRD\n\n<!-- t0 1x1, cells p1-p1 by row, width auto${clause} -->\n|${cell}|\n|-|\n\n<!-- p2 empty -->\n`;
    const split = compose(source(""));
    expect(pagesOf(split.composed, "ROW2_LINE_")).toEqual([0, 1]);
    split.done();
    const { composed, done } = compose(source(", cant-split t0.row0"));
    expect(pagesOf(composed, "FIRST")).toEqual([0]);
    expect(pagesOf(composed, "ROW2_LINE_")).toEqual([1]);
    done();
  });
  it("a cant-split row taller than a page still flows across pages", () => {
    const { composed, done } = compose(doc71(30, ", cant-split t0.row1"));
    const all = composed.layout.pages
      .flatMap((p) =>
        p.frames[0].fragments.flatMap((f) =>
          (f.lines || []).flatMap((l) => l.runs.map((r) => r.text)),
        ),
      )
      .join(" ");
    for (let i = 0; i < 30; i++)
      expect(all.match(new RegExp(`ROW2_LINE_${i}\\b`, "g"))).toHaveLength(1);
    expect(pagesOf(composed, "ROW2_LINE_").length).toBeGreaterThan(1);
    done();
  });
});

describe("a keep-lines paragraph is not split across pages (#75)", () => {
  const lines75 = (tag, n) => Array.from({ length: n }, (_, i) => `${tag}_${i}`).join("  \n");
  const pages75 = (composed, tag) =>
    composed.layout.pages.flatMap((p, i) =>
      p.frames[0].fragments.some((f) =>
        (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))),
      )
        ? [i]
        : [],
    );
  it("without keep-lines the paragraph still splits", () => {
    const { composed, done } = compose(
      `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\n---\n\n<!-- p0 -->\n${lines75("BEFORE", 40)}\n\n<!-- p1 -->\n${lines75("KEPT", 10)}\n`,
    );
    expect(pages75(composed, "KEPT_")).toHaveLength(2);
    done();
  });
  it("a kept paragraph taller than a page still flows across pages", () => {
    const { composed, done } = compose(
      `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nstyles:\n  KeepAll: Calibri 11pt, keep-lines\n---\n\n<!-- p0 -->\nBEFORE\n\n<!-- p1 KeepAll -->\n${lines75("KEPT", 60)}\n`,
    );
    const pages = pages75(composed, "KEPT_");
    expect(pages[0]).toBe(0);
    expect(pages.length).toBeGreaterThan(1);
    done();
  });
  it("moves whole to the next page when it fits there", () => {
    const lines = (tag, n) => Array.from({ length: n }, (_, i) => `${tag}_${i}`).join("  \n");
    const { composed, done } = compose(
      `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nstyles:\n  KeepAll: Calibri 11pt, keep-lines\n---\n\n<!-- p0 -->\n${lines("BEFORE", 40)}\n\n<!-- p1 KeepAll -->\n${lines("KEPT", 10)}\n`,
    );
    const pagesOf = (tag) =>
      new Set(
        composed.layout.pages.flatMap((p, i) =>
          p.frames[0].fragments.some((f) =>
            (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))),
          )
            ? [i]
            : [],
        ),
      );
    expect([...pagesOf("KEPT_")]).toHaveLength(1);
    expect([...pagesOf("KEPT_0")][0]).toBeGreaterThan(0);
    done();
  });
});

describe("keep constraints hold wherever the page ends (#76, #77)", () => {
  const fill = (n) => Array.from({ length: n }, (_, i) => `BEFORE_${i}`).join("\\\n");
  const pagesWith = (composed, tag) =>
    new Set(
      composed.layout.pages.flatMap((p, i) =>
        p.frames[0].fragments.some((f) =>
          (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))),
        )
          ? [i]
          : [],
      ),
    );
  const head = `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\nstyles:\n  KeepAll: Calibri 11pt, keep-lines\n---\n\n`;

  it("a chain of headings stays with the paragraph after it (#76)", () => {
    for (let n = 14; n <= 30; n++) {
      const { composed, done } = compose(
        `${head}<!-- p0 -->\n${fill(n)}\n\n# HEADING_A\n\n# HEADING_B\n\n# HEADING_C\n\nFINAL_BODY\n`,
      );
      const pages = new Set(["HEADING_", "FINAL_BODY"].flatMap((t) => [...pagesWith(composed, t)]));
      expect({ n, pages: [...pages] }).toEqual({ n, pages: [[...pages][0]] });
      done();
    }
  });

  it("a kept paragraph makes room for the footnote it references (#77)", () => {
    const note = Array.from({ length: 30 }, (_, i) => `N${String(i).padStart(3, "0")}`).join(" ");
    for (let n = 14; n <= 30; n++) {
      const { composed, done } = compose(
        `${head}<!-- p0 -->\n${fill(n)}\n\n<!-- p1 KeepAll -->\nLINE_ONE\\\nLINE_TWO\\\nLINE_THREE[^1]\\\nLINE_FOUR\n\n<!-- footnotes.p0 -->\n[^1]: ${note}\n`,
      );
      expect({ n, pages: [...pagesWith(composed, "LINE_")] }).toEqual({
        n,
        pages: [[...pagesWith(composed, "LINE_")][0]],
      });
      done();
    }
  });
});

describe("a table's first row is a header only when Word says so (#78)", () => {
  const table = (clause) =>
    `---\nview: tracked\n---\n\n<!-- t0 2x1, cells p0-p1 by row${clause} -->\n|FIRST|\n|-|\n|SECOND|\n`;
  const runOf = (composed, text) =>
    composed.layout.pages[0].frames[0].fragments
      .flatMap((f) => (f.lines || []).flatMap((l) => l.runs))
      .find((r) => r.text === text);
  it("a plain first row keeps normal weight and is no header", () => {
    const { composed, done } = compose(table(""));
    expect(runOf(composed, "FIRST").font).toContain(" 400 ");
    expect(composed.tableFragments[0].rows[0].header).toBe(false);
    done();
  });
  it("a repeating header row is still a header, drawn with its own formatting (#80)", () => {
    const { composed, done } = compose(table(", header row repeats"));
    expect(composed.tableFragments[0].rows[0].header).toBe(true);
    expect(runOf(composed, "FIRST").font).toContain(" 400 ");
    // Word adds no bold and no shading to a header row; neither does the page's stylesheet.
    const css = globalThis.process
      .getBuiltinModule("node:fs")
      .readFileSync("reader/style.css", "utf8");
    expect(css).not.toMatch(/\.paged-grid-table thead\{[^}]*background/);
    expect(css).not.toMatch(/\.paged-grid-table th\{[^}]*font-weight:\s*[6-9]00/);
    done();
  });
});

describe("a heading stays with a table whose first row has a footnote (#79)", () => {
  it("holds at every page offset", () => {
    const fill = (n) => Array.from({ length: n }, (_, i) => `BEFORE_${i}`).join("\\\n");
    const note = Array.from({ length: 30 }, (_, i) => `N${String(i).padStart(3, "0")}`).join(" ");
    for (let n = 14; n <= 30; n++) {
      const { composed, done } = compose(
        `---\nview: tracked\npage: Letter portrait, margins 1in, header/footer 0.5in\n---\n\n<!-- p0 -->\n${fill(n)}\n\n# HEADING\n\n<!-- t0 2x1, cells p2-p3 by row -->\n|ROW_ONE[^1]|\n|-|\n|ROW_TWO|\n\n<!-- footnotes.p0 -->\n[^1]: ${note}\n`,
      );
      const pageOf = (tag) =>
        composed.layout.pages.findIndex((p) =>
          p.frames[0].fragments.some((f) =>
            (f.lines || []).some((l) => l.runs.some((r) => r.text?.startsWith(tag))),
          ),
        );
      expect({ n, heading: pageOf("HEADING") }).toEqual({ n, heading: pageOf("ROW_ONE") });
      done();
    }
  });
});

describe("a cell is aligned once (#81)", () => {
  const doc = (normal, column) =>
    `---\nview: tracked\nstyles:\n  Normal: Calibri 11pt, ${normal}\n---\n\n<!-- t0 1x1, cells p0-p0 by row, widths 6in, width auto -->\n|CENTER|\n|${column}|\n`;
  const xOf = (composed) =>
    composed.layout.pages[0].frames[0].fragments
      .flatMap((f) => (f.lines || []).flatMap((l) => l.runs))
      .find((r) => r.text === "CENTER").x;
  it("a centred Normal and a centred column centre the text once", () => {
    const control = compose(doc("left", ":-:"));
    const centred = compose(doc("center", ":-:"));
    expect(xOf(centred.composed)).toBeCloseTo(xOf(control.composed), 1);
    control.done();
    centred.done();
  });
  it("a column left-aligned in a centred Normal stays left", () => {
    const left = compose(doc("left", "-"));
    const forced = compose(doc("center", ":-"));
    expect(xOf(forced.composed)).toBeCloseTo(xOf(left.composed), 1);
    left.done();
    forced.done();
  });
});

describe("CJK lines keep their punctuation where Word does (#82)", () => {
  const linesOf = (composed) =>
    composed.layout.pages
      .flatMap((p) =>
        p.frames[0].fragments.flatMap((f) =>
          (f.lines || []).map((l) => l.runs.map((r) => r.text).join("")),
        ),
      )
      .filter(Boolean);
  it("no line starts with closing punctuation or ends with an opening bracket, wherever the break falls", () => {
    for (let n = 80; n <= 100; n++) {
      const text = `${"漢".repeat(n)}。${"漢".repeat(10)}「${"漢".repeat(n)}」${"漢".repeat(20)}`;
      const { composed, done } = compose(
        `---\nview: tracked\npage: Letter portrait\n---\n\n${text}\n`,
      );
      const lines = linesOf(composed);
      expect(lines.join("")).toBe(text);
      for (const line of lines) {
        expect({ n, line: line.slice(0, 1) }).not.toEqual({
          n,
          line: expect.stringMatching(/[。」]/),
        });
        expect({ n, end: line.slice(-1) }).not.toEqual({ n, end: "「" });
      }
      done();
    }
  });
});

describe("a paragraph's style draws its bold, italic, underline and strike (#87)", () => {
  const styled = (font) =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: ${font}, after 8pt, line 1.08, left\n---\n\n<!-- p0 -->\nSTYLED\n`;
  const drawn = (container) =>
    [...container.querySelectorAll(".premirror-run")].find((r) => r.textContent.includes("STYLED"));
  it("bold italic underline strike in Normal reach every run", () => {
    const { container, done } = compose(styled("Calibri bold italic underline strike 11pt"));
    const run = drawn(container);
    expect(run.style.font).toContain("italic");
    expect(run.style.font).toContain("700");
    expect([...run.classList]).toEqual(expect.arrayContaining(["underline", "strikethrough"]));
    done();
  });
  it("a named style's bold and italic are already inline: an unmarked run stays plain (#92)", () => {
    for (const mark of ["bold", "italic"]) {
      const md = `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n  TestStyle: Calibri ${mark} 11pt\n---\n\n<!-- p0 TestStyle -->\n${mark === "bold" ? "**INHERITED**" : "_INHERITED_"} STYLED\n`;
      const { container, done } = compose(md);
      const run = [...container.querySelectorAll(".premirror-run")].find((r) =>
        r.textContent.includes("STYLED"),
      );
      const inherited = [...container.querySelectorAll(".premirror-run")].find((r) =>
        r.textContent.includes("INHERITED"),
      );
      expect(run.style.font, mark).not.toContain("italic");
      expect(run.style.font, mark).toContain("400");
      expect(inherited.style.font, mark).toContain(mark === "bold" ? "700" : "italic");
      done();
    }
  });
  it("a named style's underline and strike reach its runs, the engine prints neither inline (#96)", () => {
    const md = `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n  Emph: Calibri underline strike 11pt\n---\n\n<!-- p0 Emph -->\nSTYLED\n`;
    const { container, done } = compose(md);
    expect([...drawn(container).classList]).toEqual(
      expect.arrayContaining(["underline", "strikethrough"]),
    );
    done();
  });
  it("a double underline and a double strike keep their kind, not the font's name (#96)", () => {
    const md = `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n  Emph: Calibri underline-double dstrike 11pt\n---\n\n<!-- p0 Emph -->\nSTYLED\n`;
    const { container, done } = compose(md);
    const run = drawn(container);
    expect(run.style.font).not.toMatch(/underline|dstrike/);
    expect([...run.classList]).toEqual(
      expect.arrayContaining(["underline", "underline-double", "strikethrough", "strike-double"]),
    );
    done();
  });
  it("a plain Normal stays plain", () => {
    const { container, done } = compose(styled("Calibri 11pt"));
    const run = drawn(container);
    expect(run.style.font).not.toContain("italic");
    expect(run.style.font).toContain("400");
    expect([...run.classList]).not.toContain("underline");
    done();
  });
});

describe("a paragraph draws in its style's font: local first, then the bundled twin (#99)", () => {
  const doc = (styles, body) =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n${styles}---\n\n${body}`;
  const runOf = (container, text) =>
    [...container.querySelectorAll(".premirror-run")].find((r) => r.textContent.includes(text));
  it("an implicit Normal paragraph is Calibri, then Jubarte Page C", () => {
    const { container, done } = compose(doc("", "<!-- p0 -->\nPLAIN\n"));
    expect(runOf(container, "PLAIN").style.font).toContain(
      '"Calibri", "Jubarte Page C", sans-serif',
    );
    done();
  });
  it("a named style's family reaches its runs, with its twin behind it", () => {
    const { container, done } = compose(
      doc(
        "  Body: Arial 11pt\n  Legal: Times New Roman 12pt\n",
        "<!-- p0 Body -->\nSANS\n\n<!-- p1 Legal -->\nSERIF\n",
      ),
    );
    expect(runOf(container, "SANS").style.font).toContain(
      '"Arial", "Jubarte Page Sans", sans-serif',
    );
    expect(runOf(container, "SERIF").style.font).toContain(
      '"Times New Roman", "Jubarte Page Serif", serif',
    );
    expect(container.innerHTML).not.toContain("Source Serif 4");
    done();
  });
  it("a family with no twin falls back by class and the card says so", () => {
    const { container, composed, done } = compose(
      doc("  Body: Georgia 11pt\n", "<!-- p0 Body -->\nCLASSIC\n"),
    );
    expect(runOf(container, "CLASSIC").style.font).toContain(
      '"Georgia", "Jubarte Page Serif", serif',
    );
    expect(composed.warnings.join(" ")).toMatch(/Georgia/);
    done();
  });
  it("bold is Word's 700, which the bundled bold faces carry", () => {
    const { container, done } = compose(doc("", "<!-- p0 -->\n**HEAVY**\n"));
    expect(runOf(container, "HEAVY").style.font).toMatch(/^700 /);
    done();
  });
});

describe("each block carries the spacing Word applies to it (#101)", () => {
  const doc = (styles, body) =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n${styles}---\n\n${body}`;
  const spacingOf = (composed, text) =>
    composed.snapshot.blocks.find((b) => b.runs?.some((r) => r.text?.includes(text)))?.attrs
      .spacing;
  // header.rs::section_entry writes page_setup unquoted, then `; was:` and
  // a separate `fmt:` field. Quoted values and `; fmt` tails remain readable too.
  describe.each([
    "page: Letter portrait, line grid 15.6pt; was: Letter portrait, line grid 18pt",
    "page: Letter portrait, line grid 15.6pt; was: Letter portrait, line grid 18pt, fmt: r2 @AC",
    "page: Letter portrait, line grid 15.6pt",
    "page: Letter portrait, line grid 15.6pt, fmt: r2 @AC",
    "page: Letter portrait, line grid 15.6pt; fmt r2 @AC",
    'page: "Letter portrait, line grid 15.6pt; was: Letter portrait, line grid 18pt"',
  ])("K112 round 4: section 2 %s", (entry) => {
    it.each(["body", "footnote"])("uses the live grid for the %s paragraph", (story) => {
      const source =
        header(`sections:\n  2: {p1-p1, ${entry}}\n`) +
        "<!-- p0 section-break -->\nFIRST\n\n" +
        "<!-- p1 before 1.5 lines -->\nSECOND[^1]\n\n" +
        "<!-- footnotes.p1 before 1.5 lines -->\n[^1]: NOTE\n";
      const { composed, done } = compose(source);
      try {
        const spacing =
          story === "body"
            ? spacingOf(composed, "SECOND")
            : composed.snapshot.footnotes
                .flatMap((note) => note.blocks)
                .find((block) => block.runs?.some((run) => run.text?.includes("NOTE"))).attrs
                .spacing;
        expect(spacing.beforePt).toBe(23.4);
        expect(composed.warnings.filter((warning) => /page setting/.test(warning))).toEqual([]);
      } finally {
        done();
      }
    });
  });
  it.each([
    "line grid 15.6pt; fmt r2 @AC",
    "line grid 15.6pt; was: Letter portrait, line grid 18pt",
    "char grid 15.6pt",
  ])("K112 round 3: %s uses the live pitch without page warnings", (grid) => {
    const source =
      header().replace("page: Letter portrait", `page: Letter portrait, ${grid}`) +
      "<!-- p0 before 1.5 lines -->\nLIVE\n";
    const { composed, done } = compose(source);
    try {
      expect(spacingOf(composed, "LIVE").beforePt).toBe(23.4);
      expect(composed.geometry.warnings).toEqual([]);
      expect(composed.warnings.filter((warning) => /page setting/.test(warning))).toEqual([]);
    } finally {
      done();
    }
  });
  it.each(["footnotes", "endnotes"])(
    "K112 round 3: %s paragraph in section 2 uses its 18pt pitch",
    (story) => {
      const source =
        header("sections:\n  2: {p1-p1, page: Letter portrait, line grid 18pt}\n") +
        "<!-- p0 section-break -->\nFIRST\n\n<!-- p1 -->\nSECOND[^1]\n\n" +
        `<!-- ${story}.p1 before 1.5 lines -->\n[^1]: NOTE\n`;
      const { composed, done } = compose(source);
      try {
        const blocks =
          story === "footnotes"
            ? composed.snapshot.footnotes.flatMap((note) => note.blocks)
            : composed.snapshot.blocks;
        const note = blocks.find((block) => block.runs?.some((run) => run.text?.includes("NOTE")));
        expect(note.attrs.spacing).toMatchObject({ beforeLines: 1.5, beforePt: 27 });
      } finally {
        done();
      }
    },
  );
  it("K112: paragraph and cell line gaps reach layout as 12pt-based points", () => {
    const { composed, done } = compose(
      doc(
        "  Body: Arial 14pt, before 6pt, after 12pt\n",
        "<!-- p0 Body, size 10pt, before 1.5 lines, after 2 lines -->\nOWN\n\n" +
          "<!-- t0 1x1, cells p1-p1 by row, p1 before 1.5 lines after 2 lines -->\n| CELL |\n|---|\n",
      ),
    );
    try {
      expect(spacingOf(composed, "OWN")).toMatchObject({
        beforeLines: 1.5,
        afterLines: 2,
        beforePt: 18,
        afterPt: 24,
      });
      const cell = composed.snapshot.blocks.find((b) => b.type === "table").rows[0].cells[0];
      expect(cell.blocks[0].attrs.spacing).toMatchObject({
        beforeLines: 1.5,
        afterLines: 2,
        beforePt: 18,
        afterPt: 24,
      });
    } finally {
      done();
    }
  });
  it.each(["line grid", "line and char grid"])(
    "K112: %s pitch follows section boundaries for paragraphs and cells",
    (grid) => {
      const source =
        header(
          `styles:\n  Normal: Calibri 11pt, after 8pt\n` +
            `sections:\n  2: {p1-p2, page: Letter portrait, ${grid} 15.6pt}\n` +
            `  3: {p3-p4}\n`,
        ) +
        "<!-- p0 section-break, before 1.5 lines, after 2 lines -->\nFIRST\n\n" +
        "<!-- p1 before 1.5 lines, after 2 lines -->\nGRID\n\n" +
        "<!-- t0 1x1, cells p2-p2 by row, p2 before 1.5 lines after 2 lines -->\n| GRIDCELL |\n|---|\n\n" +
        "<!-- p3 before 1.5 lines, after 2 lines -->\nRESET\n\n" +
        "<!-- t1 1x1, cells p4-p4 by row, p4 before 1.5 lines after 2 lines -->\n| RESETCELL |\n|---|\n";
      const { composed, done } = compose(source);
      try {
        expect(spacingOf(composed, "FIRST")).toMatchObject({ beforePt: 18, afterPt: 24 });
        expect(spacingOf(composed, "GRID")).toMatchObject({ beforePt: 23.4, afterPt: 31.2 });
        expect(spacingOf(composed, "RESET")).toMatchObject({ beforePt: 18, afterPt: 24 });
        const tables = composed.snapshot.blocks.filter((b) => b.type === "table");
        expect(tables[0].rows[0].cells[0].blocks[0].attrs.spacing).toMatchObject({
          beforePt: 23.4,
          afterPt: 31.2,
        });
        expect(tables[1].rows[0].cells[0].blocks[0].attrs.spacing).toMatchObject({
          beforePt: 18,
          afterPt: 24,
        });
      } finally {
        done();
      }
    },
  );
  it("K112: the first section's pitch reaches a table and a section with omitted page setup", () => {
    const source =
      header("sections:\n  2: {p1-p2}\n").replace(
        "page: Letter portrait",
        "page: Letter portrait, line grid 15.6pt",
      ) +
      "<!-- p0 section-break, before 1.5 lines -->\nFIRST\n\n" +
      "<!-- p1 before 1.5 lines -->\nINHERITED\n\n" +
      "<!-- t0 1x1, cells p2-p2 by row, p2 before 1.5 lines -->\n| CELL |\n|---|\n";
    const { composed, done } = compose(source);
    try {
      expect(spacingOf(composed, "FIRST").beforePt).toBe(23.4);
      expect(spacingOf(composed, "INHERITED").beforePt).toBe(23.4);
      expect(
        composed.snapshot.blocks.find((b) => b.type === "table").rows[0].cells[0].blocks[0].attrs
          .spacing.beforePt,
      ).toBe(23.4);
    } finally {
      done();
    }
  });
  it("K112: row-group cell paragraph ids select the section pitch", () => {
    const source =
      header("sections:\n  2: {p1-p2, page: Letter portrait, line grid 15.6pt}\n") +
      "<!-- p0 section-break -->\nFIRST\n\n" +
      "<!-- t0 1x1, cells r0 p1-p2, p1-p2 before 1.5 lines after 2 lines -->\n| CELL |\n|---|\n";
    const { composed, done } = compose(source);
    try {
      const cell = composed.snapshot.blocks.find((b) => b.type === "table").rows[0].cells[0];
      expect(cell.blocks[0].attrs.spacing).toMatchObject({
        beforeLines: 1.5,
        afterLines: 2,
        beforePt: 23.4,
        afterPt: 31.2,
      });
    } finally {
      done();
    }
  });
  it("a paragraph's own clause wins, its style fills the rest, and Normal the rest of that", () => {
    const { composed, done } = compose(
      doc(
        "  Tight: Calibri 11pt, before 12pt, line 18pt exact, contextual spacing\n",
        "<!-- p0 -->\nPLAIN\n\n<!-- p1 Tight -->\nSTYLED\n\n<!-- p2 Tight, after 0pt, before auto -->\nOWN\n",
      ),
    );
    expect(spacingOf(composed, "PLAIN")).toEqual({
      beforePt: 0,
      afterPt: 8,
      beforeAuto: false,
      afterAuto: false,
      line: { rule: "auto", multiple: 259 / 240 },
      contextual: false,
    });
    expect(spacingOf(composed, "STYLED")).toEqual({
      beforePt: 12,
      afterPt: 8,
      beforeAuto: false,
      afterAuto: false,
      line: { rule: "exact", points: 18 },
      contextual: true,
    });
    expect(spacingOf(composed, "OWN")).toMatchObject({
      beforeAuto: true,
      afterPt: 0,
      line: { rule: "exact", points: 18 },
    });
    done();
  });
  it("a cell's paragraphs take their cell group's spacing over Normal's", () => {
    const table = [
      "<!-- t0 1x2, cells p1-p2 by row, p1-p2 before 0pt after 0pt -->",
      "| LEFT | RIGHT |",
      "|---|---|",
      "",
    ].join("\n");
    const { composed, done } = compose(doc("", `<!-- p0 -->\nLEAD\n\n${table}`));
    const cells = composed.snapshot.blocks.find((b) => b.type === "table").rows[0].cells;
    for (const cell of cells)
      expect(cell.blocks[0].attrs.spacing).toMatchObject({ beforePt: 0, afterPt: 0 });
    expect(spacingOf(composed, "LEAD").afterPt).toBe(8);
    done();
  });
});

describe("paragraphs take Word's line heights and spacing, not the 29px grid (#102)", () => {
  const PX = 4 / 3;
  const doc = (body, extra = "") =>
    `---\nview: tracked\npage: Letter portrait\n${extra}styles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n---\n\n${body}`;
  const at = (composed, text) => {
    for (const page of composed.layout.pages)
      for (const f of page.frames[0].fragments)
        for (const l of f.lines || [])
          if (l.runs.some((r) => r.text?.includes(text)))
            return { page: page.index, y: l.y, advance: l.advance };
    return null;
  };
  // Calibri 11pt at the engine's stored 259/240 (printed as 1.08):
  // hhea 1.2207 x 11 x 259/240 = 14.50pt (Word draws 14.40).
  const NORMAL = 1.220703 * 11 * (259 / 240) * PX;
  it("a Normal line is Calibri 11pt at 1.08, and the next paragraph follows after 8pt", () => {
    const { composed, done } = compose(doc("<!-- p0 -->\nALPHA\n\n<!-- p1 -->\nBETA\n"));
    expect(at(composed, "ALPHA")).toMatchObject({ page: 0, y: 0 });
    expect(at(composed, "ALPHA").advance).toBeCloseTo(NORMAL, 2);
    expect(at(composed, "BETA").y).toBeCloseTo(NORMAL + 8 * PX, 2);
    done();
  });
  // A cell's line, at its page y.
  const cellTop = (composed, text) => {
    for (const f of composed.layout.pages[0].frames[0].fragments)
      if (f.tableCell)
        for (const l of f.lines || []) if (l.runs.some((r) => r.text === text)) return l.y;
    return null;
  };
  const rows = (style, legend = "") =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 10pt, line 1.15, left${legend}\n---\n\n<!-- t0 3x1, cells p0-p2 by row${style} -->\n|A0|\n|-|\n|A1|\n|A2|\n`;
  it("an unstyled table's cells take Word's Table Grid: no space after, single lines (#124)", () => {
    const single = 1.220703 * 11 * PX;
    const grid = compose(rows(""));
    const pitch = cellTop(grid.composed, "A2") - cellTop(grid.composed, "A1");
    grid.done();
    const plain = compose(rows(", style TableNormal"));
    const loose = cellTop(plain.composed, "A2") - cellTop(plain.composed, "A1");
    plain.done();
    const named = compose(
      rows(", style Ledger", "\n  tables: TableNormal, Ledger, cell paragraphs after 2pt line 1"),
    );
    const ledger = cellTop(named.composed, "A2") - cellTop(named.composed, "A1");
    named.done();
    // Rows step one single line, never Normal's 10pt after.
    expect(pitch).toBeCloseTo(single, 1);
    expect(loose - pitch).toBeGreaterThan(10 * PX);
    expect(ledger - pitch).toBeCloseTo(2 * PX, 1);
  });
  it("the gap is the larger of space after and space before, not their sum", () => {
    const { composed, done } = compose(
      doc(
        "<!-- p0 after 36pt -->\nONE\n\n<!-- p1 before 18pt -->\nTWO\n\n<!-- p2 after 6pt -->\nTHREE\n\n<!-- p3 before 24pt -->\nFOUR\n",
      ),
    );
    expect(at(composed, "TWO").y - at(composed, "ONE").y).toBeCloseTo(NORMAL + 36 * PX, 2);
    expect(at(composed, "FOUR").y - at(composed, "THREE").y).toBeCloseTo(NORMAL + 24 * PX, 2);
    done();
  });
  it("contextual spacing drops the gap between paragraphs of one style", () => {
    const { composed, done } = compose(
      doc(
        "<!-- p0 Item -->\nFIRST\n\n<!-- p1 Item -->\nSECOND\n\n<!-- p2 -->\nAFTER\n",
        "",
      ).replace("left\n", "left\n  Item: Calibri 11pt, after 18pt, contextual spacing\n"),
    );
    expect(at(composed, "SECOND").y - at(composed, "FIRST").y).toBeCloseTo(NORMAL, 2);
    expect(at(composed, "AFTER").y - at(composed, "SECOND").y).toBeCloseTo(NORMAL + 18 * PX, 2);
    done();
  });
  it("exact and at-least rules set the line, and auto spacing is 14pt", () => {
    const { composed, done } = compose(
      doc(
        "<!-- p0 line 18pt exact -->\nEXACT\n\n<!-- p1 line 40pt atLeast, after auto -->\nLEAST\n\n<!-- p2 -->\nNEXT\n",
      ),
    );
    expect(at(composed, "EXACT").advance).toBeCloseTo(18 * PX, 2);
    expect(at(composed, "LEAST").advance).toBeCloseTo(40 * PX, 2);
    expect(at(composed, "NEXT").y - at(composed, "LEAST").y).toBeCloseTo(40 * PX + 14 * PX, 2);
    done();
  });
  it("space before is dropped at the top of a page after a break, kept after a section break", () => {
    const fill = Array.from({ length: 60 }, (_, i) => `<!-- p${i} -->\nFILL${i}\n`).join("\n");
    const { composed, done } = compose(
      doc(
        `${fill}\n<!-- p60 before 36pt -->\nFLOWED\n\n<!-- p61 before 36pt -->\nBREAKER\n\n` +
          "<!-- p62 section-break -->\n\n<!-- p63 before 36pt -->\nSECTIONED\n",
        "sections:\n  2: {p63-p63}\n",
      ).replace("<!-- p61 before 36pt -->", "<!-- p61 before 36pt, page-break -->"),
    );
    // Mid-page, the same 36pt before is kept. Word takes the larger of the space
    // after and the space before (word-metrics README), so FLOWED sits 36 - 8 =
    // 28pt further below FILL59 than FILL59 sits below FILL58 (CodeRabbit on #115).
    const flowed = at(composed, "FLOWED"),
      fill58 = at(composed, "FILL58"),
      fill59 = at(composed, "FILL59");
    expect(flowed.page).toBeGreaterThan(0);
    expect([fill58.page, fill59.page]).toEqual([flowed.page, flowed.page]);
    expect(flowed.y - fill59.y - (fill59.y - fill58.y)).toBeCloseTo((36 - 8) * PX, 2);
    const breaker = at(composed, "BREAKER");
    expect(breaker.page).toBeGreaterThan(0);
    expect(breaker.y).toBe(0);
    const sectioned = at(composed, "SECTIONED");
    expect(sectioned.y).toBeCloseTo(36 * PX, 2);
    done();
  });
  it("a paragraph that breaks the page before itself starts at the top, without its space before", () => {
    const { composed, done } = compose(
      doc("<!-- p0 -->\nLEAD\n\n<!-- p1 Brk -->\nBROKEN\n").replace(
        "left\n",
        "left\n  Brk: Calibri 11pt, before 36pt, page-break-before\n",
      ),
    );
    expect(at(composed, "BROKEN")).toMatchObject({ page: 1, y: 0 });
    done();
  });
  it("a paragraph that does not fit starts the next page at its top, without its space before", () => {
    // 24 Normal paragraphs take 720px of the 864px page; TOPPED needs 160px even without its 48px before.
    const fill = Array.from({ length: 24 }, (_, i) => `<!-- p${i} -->\nFILL${i}\n`).join("\n");
    const { composed, done } = compose(
      doc(`${fill}\n<!-- p24 before 36pt, line 120pt exact -->\nTOPPED\n`),
    );
    expect(at(composed, "FILL23").page).toBe(0);
    const topped = at(composed, "TOPPED");
    expect(topped.page).toBe(1);
    expect(topped.y).toBe(0);
    done();
  });
  it("the page draws a paragraph's lines at their composed tops, not 29px apart", () => {
    const words = Array.from({ length: 40 }, (_, i) => `word${i}`).join(" ");
    const { container, done } = compose(doc(`<!-- p0 -->\n${words}\n`));
    const lines = [...container.querySelectorAll(".paged-block .paged-line")];
    expect(lines.length).toBeGreaterThanOrEqual(2);
    expect(lines[1].parentElement).toBe(lines[0].parentElement);
    expect(parseFloat(lines[1].style.top)).toBeCloseTo(NORMAL, 2);
    expect(parseFloat(lines[0].parentElement.style.height)).toBeCloseTo(lines.length * NORMAL, 2);
    done();
  });
  it("runs sit on Word's baseline: auto keeps the line gap above, exact sets it at 0.8 of the line", () => {
    const { container, done } = compose(
      doc("<!-- p0 -->\nAUTOLINE\n\n<!-- p1 line 18pt exact -->\nEXACTLINE\n"),
    );
    const span = (text) =>
      [...container.querySelectorAll(".paged-line span")].find((e) => e.textContent === text);
    const ascent = 0.75 * 11 * PX;
    // Calibri: line gap 0.2207em, ascent 0.75em, glyph box 1em tall.
    expect(parseFloat(span("AUTOLINE").style.top)).toBeCloseTo(
      (0.220703 + 0.75) * 11 * PX - ascent,
      2,
    );
    expect(parseFloat(span("AUTOLINE").style.lineHeight)).toBeCloseTo(11 * PX, 2);
    expect(parseFloat(span("EXACTLINE").style.top)).toBeCloseTo(0.8 * 18 * PX - ascent, 2);
    done();
  });
  it("a line taller than the page takes a page of its own and the document goes on", () => {
    const { composed, done } = compose(
      doc("<!-- p0 -->\nBEFORE\n\n<!-- p1 line 700pt exact -->\nHUGE\n\n<!-- p2 -->\nAFTER\n"),
    );
    expect(at(composed, "HUGE")).toMatchObject({ page: 1, y: 0 });
    expect(at(composed, "AFTER").page).toBe(2);
    done();
  });
});

describe("table rows and footnotes take Word's line heights (#102)", () => {
  const PX = 4 / 3;
  const NORMAL = 1.220703 * 11 * (259 / 240) * PX;
  const head = (extra = "") =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n${extra}---\n\n`;
  const rowsOf = (composed) => composed.tableFragments[0].rows.map((r) => r.height);
  // Word's Table Grid, which a table line without a style is (the writer's), sets its cells'
  // paragraphs single and with no space after (#124); Normal Table sets nothing.
  const SINGLE = 1.220703 * 11 * PX;
  it("a row is as tall as its cell's lines, with the cell paragraph's own spacing", () => {
    const { composed, done } = compose(
      `${head()}<!-- t0 2x1, cells p0-p1 by row, p0-p0 before 0pt after 0pt, width auto, style TableNormal -->\n|TIGHT|\n|-|\n|LOOSE|\n`,
    );
    const [tight, loose] = rowsOf(composed);
    // Word's table fixture: a row with no paragraph spacing is its line (word-metrics, `table`).
    expect(tight).toBeCloseTo(NORMAL, 2);
    // Under Normal Table, Normal's space after counts inside a cell too.
    expect(loose).toBeCloseTo(NORMAL + 8 * PX, 2);
    done();
  });
  it("an unstyled table's rows are single lines with no space after: Word's Table Grid (#124)", () => {
    const { composed, done } = compose(
      `${head()}<!-- t0 2x1, cells p0-p1 by row, p1-p1 after 4pt, width auto -->\n|GRID|\n|-|\n|OWN|\n`,
    );
    const [grid, own] = rowsOf(composed);
    expect(grid).toBeCloseTo(SINGLE, 2);
    // A cell paragraph's own spacing still wins over the table style's.
    expect(own).toBeCloseTo(SINGLE + 4 * PX, 2);
    done();
  });
  it("lines inside a cell advance by Word's line height, not 29px", () => {
    for (const [style, height] of [
      ["", SINGLE],
      [", style TableNormal", NORMAL],
    ]) {
      const { composed, done } = compose(
        `${head()}<!-- t0 1x1, cells p0-p1 by row, width auto${style} -->\n|CELL_ONE<br/>CELL_TWO|\n|-|\n`,
      );
      const cell = composed.tableFragments[0].cells[0];
      const tops = cell.lines.map((l) => l.y);
      expect(tops).toHaveLength(2);
      expect(tops[1] - tops[0], style).toBeCloseTo(height, 2);
      done();
    }
  });
  it("a table whose rows the view names one range each still takes its cells' spacing (b097)", () => {
    // The engine writes `cells t0.row0 p0-p2 …` when a row's cells do not hold one paragraph each.
    const { composed, done } = compose(
      `${head()}<!-- t0 2x2, cells t0.row0 p0-p2 t0.row1 p3-p4, p0-p4 before 0pt after 0pt line 2, width auto -->\n|A|B|\n|-|-|\n|C|D|\n`,
    );
    const cell = composed.tableFragments[0].cells.find((c) =>
      c.lines.some((l) => l.runs.some((r) => r.text === "D")),
    );
    expect(cell.lines[0].advance).toBeCloseTo(2 * 1.220703 * 11 * PX, 2);
    expect(composed.diagnostics?.find?.((d) => /cells t0/.test(d.message ?? ""))).toBeUndefined();
    done();
  });
  it("footnote lines advance by the footnote style's height, not 29px", () => {
    const words = Array.from({ length: 60 }, (_, i) => `note${i}`).join(" ");
    const { composed, done } = compose(
      `${head("  FootnoteText: Calibri 10pt, line 1\n")}<!-- p0 -->\nBODY[^1]\n\n<!-- footnotes.p0 FootnoteText -->\n[^1]: ${words}\n`,
    );
    const lines = composed.footnoteFragments[0].lines;
    expect(lines.length).toBeGreaterThan(1);
    expect(lines[1].y - lines[0].y).toBeCloseTo(1.220703 * 10 * PX, 2);
    done();
  });
  // Word ends the band with the note's own space after, and parts a note's paragraphs by
  // their spacing alone: no 29px spacer line (006_input: the card ran a page longer).
  it("a footnote takes its paragraphs' spacing, not a 29px spacer after each", () => {
    const one = compose(`${head()}<!-- p0 -->\nBODY[^1]\n\n<!-- footnotes.p0 -->\n[^1]: NOTE\n`);
    const [single] = one.composed.footnoteFragments;
    const label = single.lines[0].y;
    expect(single.height - label).toBeCloseTo(NORMAL + 8 * PX, 2);
    one.done();
    const two = compose(
      `${head()}<!-- p0 -->\nBODY[^1]\n\n<!-- footnotes.p0 -->\n[^1]: FIRST\n\n    SECOND\n`,
    );
    const lines = two.composed.footnoteFragments[0].lines.filter((l) =>
      l.runs.some((r) => r.text?.trim()),
    );
    expect(
      lines.map((l) =>
        l.runs
          .map((r) => r.text)
          .join("")
          .trim(),
      ),
    ).toEqual(["FIRST", "SECOND"]);
    expect(lines[1].y - lines[0].y).toBeCloseTo(NORMAL + 8 * PX, 2);
    // The band holds the gap between the paragraphs too, as their drawn
    // lines do (gitar on arthrod/jubarte#117: an allocator that stacks
    // by advance alone would drop it).
    const [band] = two.composed.footnoteFragments;
    expect(band.height - band.lines[0].y).toBeCloseTo(2 * (NORMAL + 8 * PX), 2);
    two.done();
  });
});

describe("table and footnote slicing keep every line (#119, codex review of #117)", () => {
  const head =
    "---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 0pt, line 1\n---\n\n";
  let composeDocument;
  beforeAll(async () => {
    ({ composeDocument } = await import("../reader/pagination.js"));
  });
  const cellTexts = (out) =>
    out.tableFragments.flatMap((f) =>
      f.cells.flatMap((c) => c.lines.flatMap((l) => l.runs.map((r) => r.text))),
    );
  it("a cell line taller than the page takes a page and the table goes on", () => {
    const md = `${head}<!-- t0 2x1, cells p0-p1 by row, p0-p0 line 700pt exact, width auto -->\n|HUGE|\n|-|\n|AFTER|\n`;
    const out = composeDocument(parseJubarte(md));
    expect(cellTexts(out)).toEqual(["HUGE", "AFTER"]);
  });
  it("cells of different line heights lose no line at a page cut", () => {
    const cell = (prefix) => Array.from({ length: 50 }, (_, i) => prefix + i).join("<br/>");
    const md = `${head}<!-- t0 1x2, cells r0 p0 p1, p0-p0 line 15pt exact, p1-p1 line 22.5pt exact, width auto -->\n|${cell("A")}|${cell("B")}|\n|-|-|\n`;
    const out = composeDocument(parseJubarte(md));
    const drawn = cellTexts(out);
    expect(drawn).toHaveLength(100);
    expect(new Set(drawn).size).toBe(100);
    // A cut crosses no line, so no line hangs past the foot of its page's slice.
    for (const f of out.tableFragments)
      for (const c of f.cells)
        for (const l of c.lines) expect(c.y + l.y + l.advance).toBeLessThanOrEqual(f.height + 0.01);
  });
  it("a footnote referenced from a table row is scheduled by that reference", () => {
    const filler = Array.from({ length: 70 }, (_, i) => `<!-- p${i + 2} -->\nFILL${i}`).join(
      "\n\n",
    );
    const md = `${head}<!-- t0 1x2, cells r0 p0 p1, p0-p0 line 15pt exact, p1-p1 line 22.5pt exact, width auto -->\n|A0<br/>A1|REFERENCE[^1]|\n|-|-|\n\n${filler}\n\n[^1]: NOTE\n`;
    const out = composeDocument(parseJubarte(md));
    expect(out.footnoteFragments[0].orphan).toBe(false);
    expect(out.footnoteFragments[0].pageIndex).toBe(0);
  });
  it("a footnote line that fits the frame is laid out", () => {
    const md =
      head.replace("  Normal:", "  FootnoteText: Calibri 11pt, line 630pt exact\n  Normal:") +
      "<!-- p0 -->\nBODY[^1]\n\n<!-- footnotes.p0 FootnoteText -->\n[^1]: NOTE\n";
    expect(() => composeDocument(parseJubarte(md))).not.toThrow();
  });
  it("a heading stays with a table whose first cell spans two rows", () => {
    const md = `${head}<!-- p0 line 450pt exact -->\nLEAD\n\n<!-- p1 line 150pt exact -->\n# HEADING\n\n<!-- t0 2x1, cells p2-p2 by row, p2-p2 line 67.5pt exact, merged t0.row0.cell0 down 2, width auto -->\n|CELL|\n|-|\n||\n`;
    const out = composeDocument(parseJubarte(md));
    const pageOf = (word) =>
      out.layout.pages.find((p) =>
        p.frames[0].fragments.some((f) =>
          f.lines.some((l) => l.runs.some((r) => r.text.includes(word))),
        ),
      ).index;
    expect(pageOf("HEADING")).toBe(pageOf("CELL"));
  });
});

describe("pictures take their extent on the page (#95)", () => {
  const PX = 4 / 3;
  const NORMAL = 1.220703 * 11 * (259 / 240) * PX;
  const BELOW = NORMAL - (0.220703 + 0.75) * 11 * PX;
  const EMU = 9525;
  const drawing = (label, w, h, kind = "inline") =>
    `<!-- ${label} drawing:${Buffer.from(
      JSON.stringify({
        xml: `<w:drawing><wp:${kind}><wp:extent cx="${w * EMU}" cy="${h * EMU}"/></wp:${kind}></w:drawing>`,
      }),
    ).toString("base64url")} -->`;
  const doc = (body, defs) =>
    `---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n---\n\n${body}\n${defs}\n`;
  const lineOf = (composed, text) => {
    for (const page of composed.layout.pages)
      for (const f of page.frames[0].fragments)
        for (const l of f.lines || [])
          if (l.runs.some((r) => r.text?.includes(text))) return { page: page.index, ...l };
    return null;
  };
  const PICTURE = (w, h, kind) =>
    doc(
      "<!-- p0 -->\nABOVE\n\n<!-- p1 -->\n![PICALT][image1]\n\n<!-- p2 -->\nBELOW\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", w, h, kind)}`,
    );

  it("a paragraph holding only a picture is one line as tall as the picture, on the text's baseline", () => {
    const { composed, done } = compose(PICTURE(300, 200));
    const line = lineOf(composed, "PICALT");
    expect(line.advance).toBeCloseTo(200 + BELOW, 2);
    const run = line.runs.find((r) => r.picture);
    expect(run.picture).toMatchObject({
      id: "image1",
      mime: "image/png",
      drawWidth: 300,
      drawHeight: 200,
    });
    expect(run.top).toBeCloseTo(line.baseline - 200, 2);
    expect(lineOf(composed, "BELOW").y - line.y).toBeCloseTo(200 + BELOW + 8 * PX, 2);
    done();
  });
  it("a picture whose alt text mixes scripts is one picture, not one per direction (CodeRabbit on #121)", () => {
    const { composed, done } = compose(
      doc(
        "<!-- p0 -->\nABOVE\n\n<!-- p1 -->\n![Aא][image1]\n\n<!-- p2 -->\nBELOW\n",
        `[image1]: <image/png, 2 KB>\n${drawing("image1", 40, 30)}`,
      ),
    );
    const line = lineOf(composed, "א");
    const pictures = line.runs.filter((r) => r.picture);
    expect(pictures.map((r) => [r.text, r.x, r.width])).toEqual([["Aא", 0, 40]]);
    done();
  });
  it("a picture a little wider than the column keeps its extent, into the right margin, as Word draws it", () => {
    // 074's chart: 691px in a 672px column; Word draws it 691px wide (#95).
    const { composed, done } = compose(PICTURE(700, 360));
    const run = lineOf(composed, "PICALT").runs.find((r) => r.picture);
    expect(composed.layout.pages[0].frames[0].bounds.width).toBeLessThan(700);
    expect(run.picture.drawWidth).toBe(700);
    expect(run.picture.drawHeight).toBe(360);
    done();
  });
  it("a picture wider than the paper is scaled down to reach its edge, keeping its shape", () => {
    const { composed, done } = compose(PICTURE(2000, 400));
    const run = lineOf(composed, "PICALT").runs.find((r) => r.picture);
    const frame = composed.layout.pages[0].frames[0].bounds;
    const reach = 816; // Letter paper, 8.5in at 96dpi
    expect(run.picture.drawWidth).toBeCloseTo(reach - frame.x, 1);
    expect(run.picture.drawHeight).toBeCloseTo((400 * (reach - frame.x)) / 2000, 1);
    done();
  });
  it("a floating picture, or one inside a line of text, stays a chip at the text's height", () => {
    const floating = compose(PICTURE(300, 200, "anchor"));
    expect(lineOf(floating.composed, "PICALT").advance).toBeCloseTo(NORMAL, 2);
    floating.done();
    const inText = compose(
      doc(
        "<!-- p0 -->\nWORDS ![PICALT][image1] MORE\n",
        `[image1]: <image/png, 2 KB>\n${drawing("image1", 300, 200)}`,
      ),
    );
    expect(lineOf(inText.composed, "PICALT").advance).toBeCloseTo(NORMAL, 2);
    expect(inText.container.querySelector(".paged-picture")).toBeNull();
    inText.done();
  });
  it("each mounted document owns its picture loader (#273)", async () => {
    const a = document.createElement("div"), b = document.createElement("div");
    document.body.append(a, b);
    const seen = [];
    let left, right;
    await act(async () => {
    left = mountPagination(a, parseJubarte(PICTURE(300, 200)), {
      pictureLoader: async p => { seen.push(`left:${p.id}`); return "data:image/png;base64,TEVGVA=="; },
    });
    right = mountPagination(b, parseJubarte(PICTURE(300, 200)), {
      pictureLoader: async p => { seen.push(`right:${p.id}`); return "data:image/png;base64,UklHSFQ="; },
    });
    });
    expect(seen).toEqual(["left:image1", "right:image1"]);
    expect(a.querySelector("img").getAttribute("src")).toContain("TEVGVA==");
    expect(b.querySelector("img").getAttribute("src")).toContain("UklHSFQ=");
    left.destroy(); right.destroy(); a.remove(); b.remove();
  });
  it("draws the box at its size before the bytes arrive, then the picture the loader returns", async () => {
    const { setPictureLoader } = await import("../reader/pagination.js");
    let resolve;
    const asked = [];
    setPictureLoader((picture) => (asked.push(picture.id), new Promise((r) => (resolve = r))));
    const { container, done } = compose(PICTURE(300, 200));
    const box = container.querySelector(".paged-picture");
    expect(box.style.width).toBe("300px");
    expect(box.style.height).toBe("200px");
    expect(box.textContent).toBe("PICALT");
    expect(asked).toEqual(["image1"]);
    // Inside act: React commits the loader's update before act returns,
    // whatever the runtime's timer and message ordering (#303).
    await act(async () => resolve("data:image/png;base64,QUJD"));
    expect(box.querySelector("img")?.getAttribute("src")).toBe("data:image/png;base64,QUJD");
    expect(box.classList.contains("loaded")).toBe(true);
    setPictureLoader(null);
    done();
  });
  it("a picture the loader cannot get keeps its alt text", async () => {
    const { setPictureLoader } = await import("../reader/pagination.js");
    setPictureLoader(() => Promise.resolve(null));
    const { container, done } = compose(PICTURE(300, 200));
    await new Promise((r) => setTimeout(r, 0));
    const box = container.querySelector(".paged-picture");
    expect(box.querySelector("img")).toBeNull();
    expect(box.textContent).toBe("PICALT");
    setPictureLoader(null);
    done();
  });
  it("pictures that do not fit one line wrap at their extents, as Word wraps characters (#122)", () => {
    const md = doc(
      "<!-- p0 -->\n![PICA][image1] ![PICB][image2]\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", 400, 200)}\n[image2]: <image/png, 2 KB>\n${drawing("image2", 400, 100)}`,
    );
    const { composed, done } = compose(md);
    const a = lineOf(composed, "PICA"),
      b = lineOf(composed, "PICB");
    expect(a.runs.find((r) => r.picture).picture.drawWidth).toBe(400);
    expect(b.runs.find((r) => r.picture).picture.drawWidth).toBe(400);
    expect(b.y).toBeGreaterThan(a.y);
    expect(a.advance).toBeCloseTo(200 + BELOW, 2);
    expect(b.advance).toBeCloseTo(100 + BELOW, 2);
    done();
  });
  it("a picture keeps its paragraph's first-line indent (#122)", () => {
    const md = doc(
      "<!-- p0 first-line 0.5in -->\n![PICALT][image1]\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", 300, 200)}`,
    );
    const { composed, done } = compose(md);
    expect(lineOf(composed, "PICALT").runs.find((r) => r.picture).x).toBe(48);
    done();
  });
  it("a picture taller than the page is scaled to fit it, in the body and in a footnote (#122)", () => {
    const { composed, done } = compose(PICTURE(300, 1500));
    const frame = composed.layout.pages[0].frames[0].bounds;
    const line = lineOf(composed, "PICALT");
    expect(line.advance).toBeLessThanOrEqual(frame.height + 0.01);
    const run = line.runs.find((r) => r.picture);
    expect(run.picture.drawWidth / run.picture.drawHeight).toBeCloseTo(300 / 1500, 6);
    done();
    const note = doc(
      "<!-- p0 -->\nBODY[^1]\n\n[^1]: ![PICALT][image1]\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", 100, 1200)}`,
    );
    expect(() => compose(note).done()).not.toThrow();
  });
  it("a picture with no drawing comment is drawn at its stand-in's raster size (#122)", () => {
    const md = doc("<!-- p0 -->\n![PICALT][image1]\n", "[image1]: <image/png, 2 KB, 40x30 px>");
    const { composed, done } = compose(md);
    expect(lineOf(composed, "PICALT").runs.find((r) => r.picture).picture).toMatchObject({
      drawWidth: 40,
      drawHeight: 30,
    });
    done();
  });
  it("a picture too tall for the frame is scaled before it takes its room on the line (#125)", () => {
    const md = doc(
      "<!-- p0 -->\n![PICA][image1] ![PICB][image2]\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", 100, 100)}\n[image2]: <image/png, 2 KB>\n${drawing("image2", 1000, 10000)}`,
    );
    const { composed, done } = compose(md);
    const a = lineOf(composed, "PICA"),
      b = lineOf(composed, "PICB");
    expect(b.y).toBe(a.y);
    expect(composed.layout.pages.length).toBe(1);
    const tall = b.runs.find((r) => r.picture?.id === "image2").picture;
    expect(tall.drawWidth / tall.drawHeight).toBeCloseTo(0.1, 6);
    done();
  });
  it("a footnote picture fits a later section's shorter frame (#125)", () => {
    const md = `---\nview: tracked\npage: Letter portrait, margins 1in\nsections:\n  2: {p2-p2, page: Letter portrait, margins top 3in, right 1in, bottom 3in, left 1in}\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left\n---\n\n<!-- p0 -->\nFIRST\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nBODY[^1]\n\n<!-- footnotes.p0 -->\n[^1]: ![PICALT][image1]\n\n[image1]: <image/png, 2 KB>\n${drawing("image1", 100, 1200)}\n`;
    let view;
    expect(() => (view = compose(md))).not.toThrow();
    view.done();
  });
  // Two sections: margins `a`in, then `b`in, the note's FIRST reference in the first.
  const twoSections = (a, b, note, extra = "") =>
    `---\nview: tracked\npage: Letter portrait, margins top ${a}in, right 1in, bottom ${a}in, left 1in\nsections:\n  2: {p2-p2, page: Letter portrait, margins top ${b}in, right 1in, bottom ${b}in, left 1in}\nstyles:\n  Normal: Calibri 11pt, after 8pt, line 1.08, left${extra}\n---\n\n<!-- p0 -->\nFIRST[^1]\n\n<!-- p1 section-break -->\n\n<!-- p2 -->\nSECOND\n\n<!-- footnotes.p0 -->\n[^1]: ${note}\n\n[image1]: <image/png, 2 KB>\n${drawing("image1", 100, 400)}\n`;
  const words = Array.from({ length: 900 }, (_, i) => `N${String(i).padStart(4, "0")}`).join(" ");
  it("a picture line already drawn leaves the continued label its room in a shorter frame (#126)", () => {
    const { composed, done } = compose(twoSections(1, 4, `![PIC][image1]\n\n    ${words}`));
    const picture = (f) => f.lines.some((l) => l.runs.some((r) => r.picture));
    expect(picture(composed.footnoteFragments[0])).toBe(true);
    const continued = composed.footnoteFragments.filter((f) => f.continuedBefore && !picture(f));
    expect(continued.length).toBeGreaterThan(0);
    for (const f of continued) expect(f.lines[0].y).toBeGreaterThanOrEqual(18);
    done();
  });
  it("a rewrap keeps a later note paragraph's first-line indent (#126)", () => {
    const { composed, done } = compose(
      twoSections(1, 3, `${words}\n\n    LATERPARAGRAPH`, ", first-line 0.5in"),
    );
    const run = composed.footnoteFragments
      .flatMap((f) => f.lines.flatMap((l) => l.runs))
      .find((r) => r.text.includes("LATERPARAGRAPH"));
    expect(run.x).toBe(48);
    done();
  });
  it("a commented picture still opens its discussion by mouse and keyboard (#122)", () => {
    const md = doc(
      "<!-- p0 -->\n{==![PICALT][image1]==}{>>c0 @J: Review this picture<<}\n",
      `[image1]: <image/png, 2 KB>\n${drawing("image1", 300, 200)}`,
    );
    const { container, done } = compose(md);
    const box = container.querySelector(".paged-picture");
    expect(box.getAttribute("role")).toBe("button");
    expect(box.getAttribute("tabindex")).toBe("0");
    expect(box.dataset.discussions).toMatch(/comment/);
    done();
  });
});

describe("the composer's defaults follow Normal (gitar on arthrod/jubarte#105)", () => {
  let defaultTypography;
  beforeAll(async () => {
    ({ defaultTypography } = await import("../reader/pagination.js"));
  });
  const styled = (normal) =>
    parseJubarte(`---\nview: tracked\npage: Letter portrait\nstyles:\n  Normal: ${normal}\n---\n\nText.\n`);
  it.each([
    ["Arial 12pt", "Arial", 16],
    ["Times New Roman 10pt", "Times New Roman", 40 / 3],
  ])("Normal %s", (normal, family, px) => {
    const typography = defaultTypography(styled(normal));
    expect(typography.defaultFont).not.toContain("Source Serif");
    expect(typography.defaultFont).toContain(family);
    expect(typography.defaultFont.startsWith(`${px}px `)).toBe(true);
    expect(typography.defaultLineHeightPx).toBeGreaterThan(px);
  });
  it("no Normal is Word's Calibri 11pt", () => {
    const typography = defaultTypography(parseJubarte("Text.\n"));
    expect(typography.defaultFont).toContain("Calibri");
    expect(typography.defaultFont.startsWith(`${(11 * 4) / 3}px `)).toBe(true);
  });
});
