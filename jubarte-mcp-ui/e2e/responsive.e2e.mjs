// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The card at a phone's, a tablet's and a desktop's width (#314): nothing
// runs past the frame's edge, pages fit their column and sit in its middle,
// columns side by side start their pages at one height, and the layout
// controls show only while two documents or more are open. Runs against the
// server JUBARTE_MCP names (the Rust `jubarte mcp`, or the Python one).
import assert from "node:assert/strict";
import { copyFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { startHarness } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const adoption = join(here, "../../examples/adoption/08-accept-reject");
const WIDTHS = [360, 768, 900, 1440];
const STATES = {
  list: {},
  single: { path: "redline.docx" },
  three: { paths: ["original.docx", "revised.docx", "redline.docx"] },
  // A long name wraps its column's header, so the headers of one row differ
  // in height: the case that needs alignment per row (codex review of #316).
  uneven: { paths: ["original.docx", "revised-after-the-second-round-of-comments-from-counsel.docx", "redline.docx"] },
};

let root;
let h;
let browser;
before(async () => {
  root = mkdtempSync(join(tmpdir(), "jubarte-responsive-"));
  for (const f of ["original.docx", "revised.docx", "redline.docx"]) copyFileSync(join(adoption, f), join(root, f));
  copyFileSync(join(adoption, "revised.docx"), join(root, "revised-after-the-second-round-of-comments-from-counsel.docx"));
  h = await startHarness({ root });
  browser = await chromium.launch({ channel: "chrome", headless: !process.env.HEADED });
});
after(async () => {
  await browser?.close();
  await h?.close();
  if (root) rmSync(root, { recursive: true, force: true });
});

/** Opens docx_view at a width, the host's chat column as wide as the window. */
async function card(width, args) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  const q = new URLSearchParams({ tool: "docx_view", args: JSON.stringify(args), authorization: h.authorizeCall("docx_view", args) });
  await page.goto(`${h.hostUrl}?${q}`);
  await page.addStyleTag({ content: "body{padding:8px !important} .turn{max-width:none !important}" });
  // The view is the sandbox proxy's srcdoc frame: already there, or the
  // next frame to navigate to it. No polling delay (review of #327).
  const isView = (f) => f.url() === "about:srcdoc";
  const view = page.frames().find(isView)
    ?? await page.waitForEvent("framenavigated", { predicate: isView, timeout: 15_000 });
  assert.ok(view, "the view loaded inside the sandbox proxy");
  return { page, view };
}

/**
 * Retries `check` until it passes or `timeout` ms go by, then throws its
 * last failure: layout settles after the pages exist (fonts, scheduled
 * alignment), and a fixed delay either wastes time or measures too early.
 */
async function eventually(check, timeout = 10_000) {
  const end = Date.now() + timeout;
  for (;;) {
    try {
      return await check();
    } catch (error) {
      if (Date.now() >= end) throw error;
      await new Promise((ok) => setTimeout(ok, 50));
    }
  }
}

/** What #314 asks of the card, read from its own frame. */
function measure() {
  const root = document.documentElement;
  const width = root.clientWidth;
  const past = [];
  for (const el of document.querySelectorAll("body *")) {
    if (el.closest(".watermark, [hidden]")) continue;
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height || getComputedStyle(el).position === "fixed") continue;
    if (r.right > width + 0.5 || r.left < -0.5) past.push(`${el.tagName.toLowerCase()}#${el.id}.${el.className}`);
  }
  const columns = [...document.querySelectorAll("[data-document-column]:not([hidden])")];
  const fits = columns.map((c) => c.querySelector("[id$='pages-fit']")).filter((f) => f && !f.closest("[hidden]"));
  const pages = fits.map((fit) => {
    const box = fit.getBoundingClientRect();
    const viewport = fit.querySelector(".premirror-page-viewport");
    const page = viewport.getBoundingClientRect();
    // The page is drawn at its natural width, or scaled down to the column:
    // never smaller (codex review of #316).
    const expected = Math.min(parseFloat(viewport.style.width), box.width);
    return {
      fits: page.width <= box.width + 1,
      sized: Math.abs(page.width - expected) <= 2 && page.height > 0,
      centered: Math.abs(page.left - box.left - (box.right - page.right)) <= 2,
      top: Math.round(page.top),
      row: Math.round(fit.closest("[data-document-column]").getBoundingClientRect().top),
    };
  });
  const rows = new Set(columns.map((c) => Math.round(c.getBoundingClientRect().top)));
  const controls = document.querySelector(".column-controls");
  return {
    overflow: root.scrollWidth - width,
    past,
    pages,
    sideBySide: columns.length > 1 && rows.size === 1,
    controls: !controls.hidden && controls.getBoundingClientRect().height > 0,
  };
}

for (const [state, args] of Object.entries(STATES)) {
  for (const width of WIDTHS) {
    test(`${state} at ${width}px fits the frame (#314)`, async () => {
      const { page, view } = await card(width, args);
      try {
        if (state === "list") await view.locator("#files-grid .file").first().waitFor({ timeout: 60_000 });
        else await view.waitForFunction((n) => document.querySelectorAll("[data-document-column]:not([hidden]) .premirror-page-viewport").length === n, state === "three" || state === "uneven" ? 3 : 1, { timeout: 60_000 });
        await view.evaluate(() => document.fonts.ready.then(() => undefined));
        await eventually(async () => {
          const m = await view.evaluate(measure);
          assert.equal(m.overflow, 0, "no horizontal scroll");
          assert.deepEqual(m.past, [], "nothing past the frame's edge");
          for (const p of m.pages) {
            assert.ok(p.fits, "the page fits its column");
            assert.ok(p.centered, "the page sits in the middle of its column");
            assert.ok(p.sized, "the page is as wide as it can be: its own width, or its column's");
          }
          // Columns that share a row start their pages at one height, also
          // when the columns wrap onto a second row.
          const byRow = Map.groupBy(m.pages, (p) => p.row);
          for (const [row, pages] of byRow) {
            if (pages.length > 1) assert.equal(new Set(pages.map((p) => p.top)).size, 1, `row ${row}: pages start at one height: ${pages.map((p) => p.top)}`);
          }
          if (state === "three" && width === 1440) assert.ok(m.sideBySide, "three columns side by side on a desktop");
          assert.equal(m.controls, state === "three" || state === "uneven", "layout controls only with two documents or more");
        });
      } finally {
        await page.close();
      }
    });
  }
}
