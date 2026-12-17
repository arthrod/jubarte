// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The web builds' font pack loader (jubarte-wasm/npm/jubarte-fonts-web.js),
// run against a fetch of the test's own: where it looks for the pack, and
// that a pack that never answers does not hold init() (review of #441).
// Run: node --test scripts/
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const loader = fs.readFileSync(path.join(here, "..", "jubarte-wasm", "npm", "jubarte-fonts-web.js"), "utf8");

/**
 * The loader as build-npm.sh leaves it: appended to the web build's module,
 * which sits at node_modules/jubarte-wasm/web/jubarte_wasm.js. `registerFont`
 * is the module's own export there; here it records its calls.
 */
async function loadModule() {
  // The real path: a module's import.meta.url names it (macOS /var is a link).
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "jubarte-fonts-web-")));
  const dir = path.join(root, "node_modules", "jubarte-wasm", "web");
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, "jubarte_wasm.js");
  fs.writeFileSync(
    file,
    "const registerFont = (...args) => globalThis.__jubarteFontsTest.registered.push(args);\n" +
      loader +
      "\nexport { __jubarteFontPackInit };\n",
  );
  const module = await import(pathToFileURL(file).href);
  return { module, nodeModules: pathToFileURL(path.join(root, "node_modules") + "/").href };
}

/** A fetch that answers the URLs in `routes`, and 404 for any other. */
function fakeFetch(routes) {
  const asked = [];
  const fetch = (url, init = {}) => {
    const href = String(url);
    asked.push(href);
    const route = routes[href];
    if (route === "stall") {
      return new Promise((_, reject) => {
        init.signal?.addEventListener("abort", () => reject(init.signal.reason));
      });
    }
    if (route === "reject") return Promise.reject(new TypeError("fetch failed"));
    if (route === undefined) return Promise.resolve(new Response("", { status: 404 }));
    return Promise.resolve(new Response(route));
  };
  return { fetch, asked };
}

function manifest(file) {
  return JSON.stringify({ fonts: [{ family: "MS Mincho", bold: false, italic: false, file }] });
}

async function withFetch(routes, body) {
  const saved = globalThis.fetch;
  const fake = fakeFetch(routes);
  globalThis.fetch = fake.fetch;
  globalThis.__jubarteFontsTest = { registered: [] };
  try {
    return await body(fake);
  } finally {
    globalThis.fetch = saved;
  }
}

const engineInit = async () => "instance";

test("the pack beside the package (a hoisted install) is loaded", async () => {
  const { module, nodeModules } = await loadModule();
  const base = `${nodeModules}jubarte-fonts/`;
  await withFetch({ [`${base}manifest.json`]: manifest("fonts/a.ttf"), [`${base}fonts/a.ttf`]: "AB" }, async () => {
    assert.equal(await module.__jubarteFontPackInit(engineInit)(), "instance");
    const registered = globalThis.__jubarteFontsTest.registered;
    assert.equal(registered.length, 1, "the font registered before init() returned");
    assert.equal(registered[0][0], "MS Mincho");
  });
});

test("the pack nested under the package (npm's nested install) is loaded", async () => {
  const { module, nodeModules } = await loadModule();
  const base = `${nodeModules}jubarte-wasm/node_modules/jubarte-fonts/`;
  await withFetch({ [`${base}manifest.json`]: manifest("fonts/a.ttf"), [`${base}fonts/a.ttf`]: "AB" }, async () => {
    await module.__jubarteFontPackInit(engineInit)();
    assert.equal(globalThis.__jubarteFontsTest.registered.length, 1, "the nested pack registered");
  });
});

test("a caller's manifest URL is the only place looked", async () => {
  const { module } = await loadModule();
  const url = "https://example.test/pack/manifest.json";
  await withFetch(
    { [url]: manifest("fonts/a.ttf"), "https://example.test/pack/fonts/a.ttf": "AB" },
    async ({ asked }) => {
      await module.__jubarteFontPackInit(engineInit)({ fontPack: url });
      assert.equal(globalThis.__jubarteFontsTest.registered.length, 1);
      assert.deepEqual(asked, [url, "https://example.test/pack/fonts/a.ttf"]);
    },
  );
});

test("a pack that never answers does not hold init()", async () => {
  const { module, nodeModules } = await loadModule();
  const base = `${nodeModules}jubarte-fonts/`;
  await withFetch({ [`${base}manifest.json`]: manifest("fonts/a.ttf"), [`${base}fonts/a.ttf`]: "stall" }, async () => {
    const started = Date.now();
    const instance = await module.__jubarteFontPackInit(engineInit)({ fontPackTimeout: 50 });
    assert.equal(instance, "instance");
    assert.ok(Date.now() - started < 5000, "init() returned once the budget ran out");
    assert.equal(globalThis.__jubarteFontsTest.registered.length, 0);
  });
});

test("fontPack: false loads nothing", async () => {
  const { module } = await loadModule();
  await withFetch({}, async ({ asked }) => {
    await module.__jubarteFontPackInit(engineInit)({ fontPack: false });
    assert.deepEqual(asked, []);
  });
});

// Review of #441 (CodeRabbit, CodeAnt): a hoisted manifest whose request
// fails outright (a network error, not a 404) does not end the search.
test("a rejected request for the hoisted manifest goes on to the nested pack", async () => {
  const { module, nodeModules } = await loadModule();
  const nested = `${nodeModules}jubarte-wasm/node_modules/jubarte-fonts/`;
  await withFetch(
    {
      [`${nodeModules}jubarte-fonts/manifest.json`]: "reject",
      [`${nested}manifest.json`]: manifest("fonts/a.ttf"),
      [`${nested}fonts/a.ttf`]: "AB",
    },
    async () => {
      assert.equal(await module.__jubarteFontPackInit(engineInit)(), "instance");
      assert.equal(globalThis.__jubarteFontsTest.registered.length, 1, "the nested pack registered");
    },
  );
});

// An abort is the budget running out: the search stops there.
test("an aborted request ends the search", async () => {
  const { module, nodeModules } = await loadModule();
  const nested = `${nodeModules}jubarte-wasm/node_modules/jubarte-fonts/manifest.json`;
  await withFetch(
    { [`${nodeModules}jubarte-fonts/manifest.json`]: "stall", [nested]: manifest("fonts/a.ttf") },
    async ({ asked }) => {
      await module.__jubarteFontPackInit(engineInit)({ fontPackTimeout: 20 });
      assert.ok(!asked.includes(nested), `the nested manifest was asked for after the abort: ${asked}`);
    },
  );
});

// Review of #441 (CodeRabbit): with no AbortController there is no budget
// to bound the pack by, so the optional pack is skipped and init() returns
// at once.
test("a runtime without AbortController skips the pack", async () => {
  const { module, nodeModules } = await loadModule();
  const saved = globalThis.AbortController;
  globalThis.AbortController = undefined;
  try {
    await withFetch({ [`${nodeModules}jubarte-fonts/manifest.json`]: "stall" }, async ({ asked }) => {
      assert.equal(await module.__jubarteFontPackInit(engineInit)(), "instance");
      assert.deepEqual(asked, [], "no request without a budget to bound it");
    });
  } finally {
    globalThis.AbortController = saved;
  }
});
