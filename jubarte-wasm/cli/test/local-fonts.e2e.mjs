// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0

// The machine's own fonts in the browser (#439): with the Local Font
// Access permission the machine's own program answers, and without it
// the font pack answers.
//
// Chromium only: the API is macOS' and Windows'. A browser without it
// skips the test.
//
//   node --test jubarte-wasm/cli/test/local-fonts.e2e.mjs
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, normalize } from "node:path";

import { docxWithFamily } from "./docx-fixture.mjs";

const require = createRequire(import.meta.url);
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");

/// The Playwright the machine has, if it has one.
function loadPlaywright() {
  for (const candidate of [process.env.JUBARTE_PLAYWRIGHT, "playwright"].filter(Boolean)) {
    try {
      return require(candidate);
    } catch (error) {
      // the next candidate
    }
  }
  return null;
}

const playwright = loadPlaywright();

/// The web build, the font pack and the page that drives them, served
/// over http: the module and its wasm are fetched.
function serve() {
  return new Promise((resolve) => {
    const server = createServer((req, res) => {
      const path = decodeURIComponent(new URL(req.url, "http://127.0.0.1").pathname);
      if (path === "/npm/web/test.html") {
        res.setHeader("Content-Type", "text/html; charset=utf-8");
        res.end('<!doctype html><meta charset="utf-8"><title>fonts</title><body></body>');
        return;
      }
      const file = join(root, normalize(path));
      if (!file.startsWith(root) || !existsSync(file)) {
        res.statusCode = 404;
        res.end("not found");
        return;
      }
      const type = file.endsWith(".wasm")
        ? "application/wasm"
        : file.endsWith(".js")
          ? "text/javascript"
          : file.endsWith(".json")
            ? "application/json"
            : "application/octet-stream";
      res.setHeader("Content-Type", type);
      res.end(readFileSync(file));
    });
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

let server;
let browser;
let origin;
before(async () => {
  if (!playwright) return;
  server = await serve();
  browser = await playwright.chromium.launch();
  origin = "http://127.0.0.1:" + server.address().port;
});
after(async () => {
  await browser?.close();
  server?.close();
});

/// The report of a conversion in the browser, with the machine's own
/// fonts asked for first.
async function report(page, docx) {
  return page.evaluate(async (bytes) => {
    const module = await import("/npm/web/jubarte_wasm.js");
    await module.default();
    const granted = await module.requestLocalFonts();
    const data = Uint8Array.from(atob(bytes), (character) => character.charCodeAt(0));
    await module.docxToPdfWithSystemFonts(data);
    return { granted, report: JSON.parse(module.fontReport(data)) };
  }, docx.toString("base64"));
}

const skip = playwright ? false : "Playwright is not installed";

test("the machine's own program answers with the permission", { skip }, async () => {
  const context = await browser.newContext();
  await context.grantPermissions(["local-fonts"], { origin });
  const page = await context.newPage();
  await page.goto(origin + "/npm/web/test.html");
  const result = await report(page, docxWithFamily("Trebuchet MS"));
  assert.equal(result.granted, true, "the browser's own fonts are available");
  const row = result.report.find((entry) => entry.requested === "Trebuchet MS");
  assert.ok(row, "the report names the family");
  // The machine's own program, the one Word draws.
  assert.equal(row.physical, "TrebuchetMS");
  await context.close();
});

test("without the permission the font pack answers", { skip }, async () => {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(origin + "/npm/web/test.html");
  const state = await page.evaluate(async () =>
    (await navigator.permissions.query({ name: "local-fonts" })).state,
  );
  assert.equal(state, "prompt", "the permission was never granted");
  const result = await report(page, docxWithFamily("Trebuchet MS"));
  const row = result.report.find((entry) => entry.requested === "Trebuchet MS");
  assert.ok(row, "the report names the family");
  assert.notEqual(row.physical, "TrebuchetMS", "the machine's own program is not used");
  assert.ok(
    row.physical !== "TrebuchetMS",
    "a permission that was never granted answers with the pack",
  );
  // A family the pack has: the pack's own program answers.
  const packed = await report(page, docxWithFamily("Yu Gothic"));
  const packedRow = packed.report.find((entry) => entry.requested === "Yu Gothic");
  assert.ok(packedRow, "the report names the family");
  assert.match(packedRow.physical, /NotoSans/, packedRow.physical);
  await context.close();
});

test("the loader's own option leaves the machine's own fonts out", { skip }, async () => {
  const context = await browser.newContext();
  await context.grantPermissions(["local-fonts"], { origin });
  const page = await context.newPage();
  await page.goto(origin + "/npm/web/test.html");
  const result = await page.evaluate(async (bytes) => {
    const module = await import("/npm/web/jubarte_wasm.js");
    await module.default({ systemFonts: false });
    const granted = await module.requestLocalFonts();
    const data = Uint8Array.from(atob(bytes), (character) => character.charCodeAt(0));
    await module.docxToPdfWithSystemFonts(data);
    return { granted, report: JSON.parse(module.fontReport(data)) };
  }, docxWithFamily("Trebuchet MS").toString("base64"));
  assert.equal(result.granted, true, "the browser's own fonts are available");
  const row = result.report.find((entry) => entry.requested === "Trebuchet MS");
  assert.ok(row, "the report names the family");
  assert.notEqual(row.physical, "TrebuchetMS", "the machine's own program is not used");
  await context.close();
});
