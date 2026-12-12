// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The font pack's loader for the Node builds that have the renderer (node,
// node-pdf). build-npm.sh appends this file to the built JavaScript.
//
// The pack (jubarte-font-pack) is an optional dependency: a missing pack is
// not an error, the engine then draws with the fonts it embeds. Any other
// failure is a real fault, and is raised rather than swallowed.

// The font pack, when it is installed beside this package.
try {
  const pack = require("jubarte-font-pack");
  if (typeof module.exports.registerFont === "function") {
    for (const font of pack.fonts()) {
      module.exports.registerFont(font.family, font.bold, font.italic, font.bytes);
    }
  }
} catch (error) {
  // MODULE_NOT_FOUND means the optional dependency is not installed: the
  // engine draws with the fonts it embeds. Any other error is a fault.
  if (!error || error.code !== "MODULE_NOT_FOUND") throw error;
}
