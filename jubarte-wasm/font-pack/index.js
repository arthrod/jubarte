// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The font pack's Node loader: it reads the manifest and hands the fonts
// the manifest lists to the engine, which registers them for its renderer.
// No dependency, and an empty manifest is not an error: the pack then
// carries no font, and the engine draws with the fonts it embeds.

"use strict";

const fs = require("fs");
const path = require("path");

// The manifest, beside this file.
const manifestPath = path.join(__dirname, "manifest.json");

/** The manifest's entries: `{family, bold, italic, file}`. */
function manifest() {
  return JSON.parse(fs.readFileSync(manifestPath, "utf8"));
}

/** The path of a listed font, which must stay inside this package. */
function fontPath(file) {
  const full = path.resolve(__dirname, file);
  const inside = path.relative(__dirname, full);
  if (inside.startsWith("..") || path.isAbsolute(inside)) {
    throw new Error(`jubarte-font-pack: ${file} points outside the package`);
  }
  return full;
}

/** Every font the manifest lists, with its bytes. */
function fonts() {
  const listed = manifest().fonts || [];
  return listed.map((entry) => ({
    family: entry.family,
    bold: Boolean(entry.bold),
    italic: Boolean(entry.italic),
    bytes: fs.readFileSync(fontPath(entry.file)),
  }));
}

module.exports = { fonts, manifest, manifestPath };
