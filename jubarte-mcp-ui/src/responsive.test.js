// @vitest-environment jsdom
// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The card at any width (#314): controls that can act, meta that wraps whole,
// a host's safe area respected. Geometry (a centered page, aligned columns)
// needs a layout engine: the browser measurer in jubarte-mcp-ui/HANDOFF.md.
import { readFileSync } from "node:fs";
import { beforeAll, beforeEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ app: null, pending: [] }));
vi.mock("@modelcontextprotocol/ext-apps", () => ({
  App: class {
    constructor() {
      host.app = this;
    }
    async connect() {}
    async requestDisplayMode() { return { mode: "inline" }; }
    getHostContext() {
      return null;
    }
    getHostCapabilities() {
      return { serverTools: {} };
    }
    callServerTool(request) {
      return new Promise((resolve) => host.pending.push({ request, resolve }));
    }
    openLink() {
      return Promise.resolve();
    }
  },
}));
vi.mock("./fonts.js", () => ({ loadFonts: async () => [] }));
vi.mock("../reader/pagination.js", () => ({
  setPictureLoader: () => {},
  mountPagination: () => ({
    destroy() {},
    composed: { layout: { pages: [{}] }, geometry: { label: "Letter portrait" }, warnings: [] },
  }),
}));

const $ = (id) => document.getElementById(id);
const settle = () => new Promise((resolve) => setTimeout(resolve, 20));
const controls = () => document.querySelector(".column-controls");
const answer = async () => {
  for (const p of host.pending.splice(0).filter((p) => p.request.name === "docx_preview")) {
    const { path, view = "tracked" } = p.request.arguments;
    p.resolve({ structuredContent: { path, name: path, view, sha256: "0123456789abcdef",
      markdown: `---\nview: tracked\n---\n\n${path}\n` } });
  }
  await settle();
};

beforeAll(async () => {
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
  };
  const html = readFileSync("src/document.html", "utf8");
  // Scripts go through the DOM, not a regex (code scanning #88-#90, #96-#98):
  // innerHTML never runs them, and each <script> element is then removed.
  document.documentElement.innerHTML = html;
  for (const script of document.querySelectorAll("script")) script.remove();
  await import("./view.js");
});
beforeEach(() => {
  host.pending.length = 0;
});

it("shows the layout controls only while two or more documents are open", async () => {
  expect(controls().hidden).toBe(true);
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({ structuredContent: { files: [{ path: "a.docx" }], truncated: false } });
  expect(controls().hidden).toBe(true);
  host.app.ontoolinput({ arguments: { path: "a.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "a.docx" } });
  await answer();
  expect(controls().hidden).toBe(true);
  const paths = ["a.docx", "b.docx"];
  host.app.ontoolinput({ arguments: { paths } });
  host.app.ontoolresult({ structuredContent: { paths } });
  await answer();
  expect(controls().hidden).toBe(false);
  host.app.ontoolinput({ arguments: { path: "a.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "a.docx" } });
  await answer();
  expect(controls().hidden).toBe(true);
});

it("keeps each part of a document's meta line whole when it wraps", async () => {
  host.app.ontoolinput({ arguments: { path: "a.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "a.docx" } });
  await answer();
  const parts = [...$("outmeta").querySelectorAll(".meta-part")].map((el) => el.textContent);
  expect(parts).toEqual(["1 page", "· Letter portrait", "· sha256 0123456789ab"]);
  expect($("outmeta").textContent).toBe("1 page · Letter portrait · sha256 0123456789ab");
});

it("shows a listed file's size beside its path, and nothing when the size is unknown", () => {
  host.app.ontoolinput({ arguments: {} });
  host.app.ontoolresult({
    structuredContent: { files: [{ path: "deep/a.docx", size: 20480 }, { path: "b.docx" }], truncated: false },
  });
  const meta = [...document.querySelectorAll("#files-grid .filemeta")].map((el) => el.textContent);
  expect(meta).toEqual(["deep/a.docx", "b.docx"]);
  const sizes = [...document.querySelectorAll("#files-grid li")].map((li) => li.querySelector(".filesize")?.textContent ?? null);
  expect(sizes).toEqual(["20 KB", null]);
});

it("pads the card by the host's safe-area insets", () => {
  host.app.onhostcontextchanged({ safeAreaInsets: { top: 4, right: 12, bottom: 8, left: 6 } });
  const style = document.body.style;
  expect([
    style.getPropertyValue("--safe-top"),
    style.getPropertyValue("--safe-right"),
    style.getPropertyValue("--safe-bottom"),
    style.getPropertyValue("--safe-left"),
  ]).toEqual(["4px", "12px", "8px", "6px"]);
});

it("aligns side-by-side pages without a column whose result is hidden (#318)", async () => {
  const paths = ["a.docx", "b.docx"];
  host.app.ontoolinput({ arguments: { paths } });
  host.app.ontoolresult({ structuredContent: { paths } });
  // b.docx opens; a.docx fails, so its result (and pages box) is hidden.
  for (const p of host.pending.splice(0).filter((p) => p.request.name === "docx_preview")) {
    const { path } = p.request.arguments;
    p.resolve(path === "a.docx"
      ? { isError: true, content: [{ type: "text", text: "unreadable" }] }
      : { structuredContent: { path, name: path, view: "tracked", sha256: "0123456789abcdef",
          markdown: `---\nview: tracked\n---\n\n${path}\n` } });
  }
  await settle();
  const fits = [...document.querySelectorAll('[data-document-column]:not([hidden]) [id$="pages-fit"]')];
  expect(fits).toHaveLength(2);
  const open = fits.find((el) => !el.closest('[id$="result"]').hidden);
  const failed = fits.find((el) => el.closest('[id$="result"]').hidden);
  expect(open && failed).toBeTruthy();
  // The card is scrolled: both columns start above the viewport, the open
  // column's pages at -380. A hidden box measures 0 wherever it would be.
  const rect = (top) => ({ top, bottom: top, left: 0, right: 0, width: 0, height: 0, x: 0, y: top });
  const spy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function () {
    if (this === open) return rect(-380);
    if (this === failed) return rect(0);
    if (this.matches("[data-document-column]")) return rect(-500);
    return rect(0);
  });
  try {
    window.dispatchEvent(new Event("resize"));
    await settle();
    expect(open.style.getPropertyValue("--align")).not.toMatch(/^[1-9]/);
  } finally {
    spy.mockRestore();
  }
});

it("keeps each meta separator with the part after it, never ending a wrapped line (#316)", async () => {
  host.app.ontoolinput({ arguments: { path: "a.docx" } });
  host.app.ontoolresult({ structuredContent: { path: "a.docx" } });
  await answer();
  // Outside a no-wrap part, a "·" can be the last thing on a line.
  const loose = [...$("outmeta").childNodes].filter((node) => node.nodeType === 3 && node.textContent.includes("·"));
  expect(loose).toEqual([]);
  expect($("outmeta").textContent).toBe("1 page · Letter portrait · sha256 0123456789ab");
});

it("sets the pages' spacing in one rule (#316)", () => {
  const css = readFileSync("src/view.css", "utf8");
  expect(css.match(/margin-top:\s*calc\(4px \+ var\(--align/g)).toHaveLength(1);
});

it("keeps the discussion drawer inside the host's safe area (#327)", () => {
  // The drawer is fixed to the viewport, so the body's safe-area padding
  // does not move it: its own bounds take the insets, zero by default.
  const css = readFileSync("src/view.css", "utf8");
  const rule = [...css.matchAll(/\[data-document-column\] \[id\$="embed-discussions"\] \{([^}]*)\}/g)]
    .map((m) => m[1])
    .find((body) => /position:\s*fixed/.test(body));
  expect(rule).toMatch(/inset:\s*var\(--safe-top, 0px\) var\(--safe-right, 0px\) var\(--safe-bottom, 0px\) auto/);
  expect(rule).toMatch(/width:\s*min\(320px, calc\(100% - var\(--safe-left, 0px\) - var\(--safe-right, 0px\)\)\)/);
  expect(rule).toMatch(/box-sizing:\s*border-box/);
});
