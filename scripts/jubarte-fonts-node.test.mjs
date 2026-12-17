// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The font pack's Node side: jubarte-wasm/jubarte-fonts/index.js (the
// pack's own loader) and jubarte-wasm/npm/jubarte-fonts-node.js (the
// engine's, appended to the node builds), each run from a node_modules of
// the test's own (review of #441). Run: node --test scripts/
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const wasm = path.join(here, "..", "jubarte-wasm");
const packIndex = fs.readFileSync(path.join(wasm, "jubarte-fonts", "index.js"), "utf8");
const nodeLoader = fs.readFileSync(path.join(wasm, "npm", "jubarte-fonts-node.js"), "utf8");

/** A node_modules holding the engine and, when `pack` is given, a pack with that manifest. */
function install(pack, files = {}) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "jubarte-fonts-node-"));
  const engine = path.join(root, "node_modules", "jubarte-wasm", "node");
  fs.mkdirSync(engine, { recursive: true });
  // The engine as build-npm.sh leaves it: its exports, then the loader.
  fs.writeFileSync(
    path.join(engine, "jubarte_wasm.js"),
    "module.exports.registered = [];\n" +
      "module.exports.registerFont = (...args) => module.exports.registered.push(args);\n" +
      nodeLoader,
  );
  if (pack !== undefined) {
    const dir = path.join(root, "node_modules", "jubarte-fonts");
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify({ name: "jubarte-fonts", main: "index.js" }));
    fs.writeFileSync(path.join(dir, "index.js"), packIndex);
    fs.writeFileSync(path.join(dir, "manifest.json"), typeof pack === "string" ? pack : JSON.stringify(pack));
    for (const [name, bytes] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
      fs.writeFileSync(path.join(dir, name), bytes);
    }
  }
  const require = createRequire(path.join(root, "package.json"));
  return { root, require };
}

const mincho = { family: "MS Mincho", bold: 0, italic: true, file: "fonts/a.ttf" };

test("the pack lists each font with its bytes and its flags as booleans", () => {
  const { require } = install({ fonts: [mincho] }, { "fonts/a.ttf": "AB" });
  const pack = require("jubarte-fonts");
  const [font] = pack.fonts();
  assert.deepEqual({ ...font, bytes: [...font.bytes] }, { family: "MS Mincho", bold: false, italic: true, bytes: [65, 66] });
  assert.equal(path.basename(pack.manifestPath), "manifest.json");
  assert.deepEqual(pack.manifest().fonts, [mincho]);
});

test("an empty manifest is a pack without fonts", () => {
  const { require } = install({});
  assert.deepEqual(require("jubarte-fonts").fonts(), []);
});

test("a listed font outside the package is refused", () => {
  const { require } = install({ fonts: [{ ...mincho, file: "../escape.ttf" }] });
  assert.throws(() => require("jubarte-fonts").fonts(), /points outside the package/);
});

test("the engine registers every font of an installed pack", () => {
  const { require } = install({ fonts: [mincho] }, { "fonts/a.ttf": "AB" });
  const engine = require("jubarte-wasm/node/jubarte_wasm.js");
  assert.equal(engine.registered.length, 1);
  assert.deepEqual(engine.registered[0].slice(0, 3), ["MS Mincho", false, true]);
});

test("the engine loads without a pack", () => {
  const { require } = install(undefined);
  assert.deepEqual(require("jubarte-wasm/node/jubarte_wasm.js").registered, []);
});

test("a broken pack is raised, not swallowed", () => {
  const { require } = install("{ not json");
  assert.throws(() => require("jubarte-wasm/node/jubarte_wasm.js"), SyntaxError);
});
