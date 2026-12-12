// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0

// The machine's own fonts in the npm build (#439): the index that finds
// a family's face, the policy it follows, and the browser's own path.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { dirname, join } from "node:path";
import os from "node:os";

import { docxWithFamily } from "./docx-fixture.mjs";

const require = createRequire(import.meta.url);
const wasm = require("../../npm/node/jubarte_wasm.js");
const here = dirname(fileURLToPath(import.meta.url));

// The engine's policy needs the machine's own environment: the wasm build
// has none of its own.
const environment = JSON.stringify({
  home: os.homedir(),
  platform: process.platform,
  fontDir: process.env.JUBARTE_FONT_DIR || null,
  appData: process.env.APPDATA || null,
  localAppData: process.env.LOCALAPPDATA || null,
  windowsDir: process.env.WINDIR || null,
  systemRoot: process.env.SystemRoot || null,
  xdgDataHome: process.env.XDG_DATA_HOME || null,
});

/// The tables of a font file, read with positioned reads: the index
/// reads no more of a file than its directory and its three tables.
function tables(file) {
  const bytes = readFileSync(file);
  const count = bytes.readUInt16BE(4);
  const out = new Map();
  for (let index = 0; index < count; index++) {
    const at = 12 + 16 * index;
    out.set(bytes.toString("latin1", at, at + 4), {
      offset: bytes.readUInt32BE(at + 8),
      length: bytes.readUInt32BE(at + 12),
    });
  }
  const slice = (tag) => {
    const table = out.get(tag);
    if (!table) return new Uint8Array(0);
    return new Uint8Array(bytes.subarray(table.offset, table.offset + table.length));
  };
  return { slice, glyf: out.has("glyf") };
}

test("the policy is the native build's: its folders and its file names", () => {
  const times = JSON.parse(wasm.fontSearchPolicy("Times New Roman", true, environment));
  // Times New Roman is drawn with the installed face, not with the copy
  // Word keeps beside it.
  assert.equal(times.slotFamily, "Times New Roman");
  assert.equal(times.slotFiles[0][0], "Times New Roman.ttf");
  assert.ok(
    times.slotDirs[0].endsWith("/System/Library/Fonts/Supplemental"),
    times.slotDirs[0],
  );
  assert.equal(times.catalogue, true);
  assert.equal(times.registerAs, "Times New Roman");
  // A family the catalogue has no slot for is looked for by its own name.
  const other = JSON.parse(wasm.fontSearchPolicy("Trebuchet MS", true, environment));
  assert.equal(other.catalogue, false);
  assert.equal(other.registerAs, "Trebuchet MS");
  assert.ok(other.dirs.length > 0, "the machine's own folders");
  // The folders the machine's own faces are looked for in are the
  // native build's, in the native build's order.
  assert.equal(other.dirs[0], "/System/Library/Fonts/Supplemental");
  assert.equal(other.dirs[1], "/Library/Fonts");
});

test("the index finds a family's face in a collection", () => {
  const collection = "/System/Library/Fonts/Helvetica.ttc";
  if (!existsSync(collection)) return; // the machine has no such collection
  const report = JSON.parse(wasm.fontReport(docxWithFamily("Helvetica")));
  const row = report.find((entry) => entry.requested === "Helvetica");
  assert.ok(row, "the report names Helvetica");
  // The face of the collection, and not the engine's own stand-in.
  assert.match(row.physical, /^Helvetica/, row.physical);
  assert.notEqual(row.physical, "LiberationSans");
});

test("a family with typographic names is the family Word gives it", () => {
  const file =
    "/Applications/Microsoft Word.app/Contents/Resources/DFonts/calibril.ttf";
  if (!existsSync(file)) return; // Word's own fonts are on some machines only
  const read = tables(file);
  const facts = JSON.parse(
    wasm.fontFaceFacts(read.slice("name"), read.slice("OS/2"), read.slice("post")),
  );
  // Windows reports "Calibri Light" as the family Calibri and the style
  // Light; Word lays it out as a family of its own.
  assert.equal(facts.wordFamily, "Calibri Light");
  assert.ok(
    facts.families.some((entry) => entry.id === 16 && entry.name === "Calibri"),
    JSON.stringify(facts.families),
  );
});

test("the browser's own path: no API, a refused permission, a granted one", async () => {
  // The web loader is an ES module of its own; it is loaded here with the
  // base the built file has, so its pack's URL resolves.
  const source = join(here, "..", "..", "npm", "jubarte-fonts-web.js");
  const built = pathToFileURL(
    join(here, "..", "..", "npm", "web", "jubarte_wasm.js"),
  ).href;
  const code = readFileSync(source, "utf8").replaceAll("import.meta.url", JSON.stringify(built));
  const web = await import("data:text/javascript," + encodeURIComponent(code));
  const withNavigator = async (state, api, run) => {
    const asked = [];
    const previousWindow = globalThis.window;
    const previousNavigator = globalThis.navigator;
    Object.defineProperty(globalThis, "window", {
      value: api
        ? {
            queryLocalFonts: async () => {
              asked.push("asked");
              return [];
            },
          }
        : {},
      configurable: true,
    });
    Object.defineProperty(globalThis, "navigator", {
      value: {
        permissions: {
          query: async () => {
            asked.push("permission");
            return { state };
          },
        },
      },
      configurable: true,
    });
    try {
      return { result: await run(), asked };
    } finally {
      Object.defineProperty(globalThis, "window", {
        value: previousWindow,
        configurable: true,
      });
      Object.defineProperty(globalThis, "navigator", {
        value: previousNavigator,
        configurable: true,
      });
    }
  };
  // A browser without the API: the pack answers, and nothing is asked.
  const unsupported = await withNavigator("granted", false, () => web.requestLocalFonts());
  assert.equal(unsupported.result, false);
  assert.deepEqual(unsupported.asked, []);
  // A refused permission: the pack answers, and the browser is not asked
  // for its fonts.
  const denied = await withNavigator("denied", true, () => web.requestLocalFonts());
  assert.equal(denied.result, false);
  assert.ok(!denied.asked.includes("asked"), JSON.stringify(denied.asked));
  // A granted permission: the browser's fonts are asked for and kept.
  const granted = await withNavigator("granted", true, () => web.requestLocalFonts());
  assert.equal(granted.result, true);
  assert.ok(granted.asked.includes("asked"), JSON.stringify(granted.asked));
  assert.ok(granted.asked.includes("permission"), JSON.stringify(granted.asked));
});

// The machine's own face the browser holds, read from a real program:
// the loader reads its tables and finds the face the PostScript name
// names.
const trebuchet = "/System/Library/Fonts/Supplemental/Trebuchet MS.ttf";
const noTrebuchet = existsSync(trebuchet)
  ? false
  : "the machine has no Trebuchet MS to hand over";

test(
  "a conversion registers the machine's own faces only with the permission",
  { skip: noTrebuchet },
  async () => {
    // The web loader is an ES module of its own; it is loaded here with
    // the base the built file has, so its pack's URL resolves. This case
    // has a module of its own: the loader keeps the browser's fonts in
    // the module it lives in.
    const built = pathToFileURL(
      join(here, "..", "..", "npm", "web", "jubarte_wasm.js"),
    ).href;
    // The shared helpers come first, as the built file has them.
    const shared = readFileSync(
      join(here, "..", "..", "npm", "jubarte-system-fonts.js"),
      "utf8",
    );
    const source = readFileSync(
      join(here, "..", "..", "npm", "jubarte-fonts-web.js"),
      "utf8",
    );
    const code = (shared + "\n" + source).replaceAll(
      "import.meta.url",
      JSON.stringify(built),
    );
    const web = await import(
      "data:text/javascript," + encodeURIComponent(code) + "#conversion"
    );

    const program = readFileSync(trebuchet);
    let state = "granted";
    const asked = [];
    const registered = [];
    const saved = Object.getOwnPropertyDescriptors(globalThis);
    const define = (key, value) =>
      Object.defineProperty(globalThis, key, {
        value,
        writable: true,
        configurable: true,
      });
    define("window", {
      queryLocalFonts: async () => {
        asked.push("asked");
        return [
          {
            family: "Trebuchet MS",
            fullName: "Trebuchet MS",
            postscriptName: "TrebuchetMS-Regular",
            blob: async () => new Blob([program]),
          },
        ];
      },
    });
    define("navigator", { permissions: { query: async () => ({ state }) } });
    // The engine's own answers, stubbed: this case is about what the
    // loader registers, not about what the engine does with it.
    define("fontFaceFacts", () =>
      JSON.stringify({
        families: [],
        wordFamily: "Trebuchet MS",
        bold: false,
        italic: false,
        postscript: "TrebuchetMS-Regular",
        italicBit: false,
        italicAngle: false,
        hasOs2: true,
        slanted: false,
        passAdjust: 0,
      }));
    define("documentFontFamilies", () =>
      JSON.stringify([{ family: "Trebuchet MS", bold: false, italic: false }]));
    define("registerFontFaces", (bytes, faces, source) => {
      registered.push({ faces: JSON.parse(faces), source });
    });
    define("docxToPdf", () => "pdf");
    try {
      // The browser's own fonts are asked for, from a gesture.
      assert.equal(await web.requestLocalFonts(), true);
      assert.equal(asked.length, 1, "the browser was asked once");
      // A permission that is not granted any more: the conversion asks
      // for nothing and registers nothing. The font pack answers.
      state = "prompt";
      await web.docxToPdfWithSystemFonts(new Uint8Array([1]));
      assert.deepEqual(registered, [], "no face is registered without the permission");
      // With the permission, the machine's own face is registered, under
      // the family name Word gives it.
      state = "granted";
      await web.docxToPdfWithSystemFonts(new Uint8Array([1]));
      assert.equal(registered.length, 1, "the machine's own face is registered");
      assert.equal(registered[0].source, "system");
      assert.equal(registered[0].faces[0].family, "Trebuchet MS");
    } finally {
      for (const key of [
        "window",
        "navigator",
        "fontFaceFacts",
        "documentFontFamilies",
        "registerFontFaces",
        "docxToPdf",
      ]) {
        if (saved[key]) Object.defineProperty(globalThis, key, saved[key]);
        else delete globalThis[key];
      }
    }
  },
);

test("the loader's own option leaves the machine's own fonts out", () => {
  assert.equal(
    typeof wasm.setSystemFonts,
    "function",
    "the loader takes the option",
  );
  wasm.setSystemFonts({ systemFonts: false });
  try {
    const report = JSON.parse(wasm.fontReport(docxWithFamily("Trebuchet MS")));
    const row = report.find((entry) => entry.requested === "Trebuchet MS");
    assert.ok(row, "the report names the family");
    assert.notEqual(
      row.physical,
      "TrebuchetMS",
      "the machine's own program is not used",
    );
  } finally {
    wasm.setSystemFonts({ systemFonts: true });
  }
});
