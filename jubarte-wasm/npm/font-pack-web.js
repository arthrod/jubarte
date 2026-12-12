// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The font pack's loader for the web builds that have the renderer (web,
// web-pdf). build-npm.sh appends this file to the built JavaScript and
// wraps its default export, so the pack loads once the instance is ready.
//
// The pack (jubarte-font-pack) is optional: a missing pack, a broken one or
// a font that will not register is not an error, and never a rejection of
// init(). The engine then draws with the fonts it embeds.

// The pack beside this package, in node_modules.
const __jubarteFontPackDefault = new URL("../../jubarte-font-pack/manifest.json", import.meta.url);

/** The base a relative pack location resolves against. */
function __jubarteFontPackBase() {
  try {
    if (typeof document !== "undefined" && document.baseURI) return document.baseURI;
  } catch (error) {
    // No document (a worker, a test): the module's own URL is the base.
  }
  return import.meta.url;
}

/**
 * The options a caller handed to init(), when they are the plain object
 * form. Anything else (a URL, a request, a module, bytes) is the
 * wasm-bindgen init's own argument, and passes straight through.
 */
function __jubarteFontPackOptions(options) {
  if (!options || typeof options !== "object") return undefined;
  const proto = Object.getPrototypeOf(options);
  if (proto !== Object.prototype && proto !== null) return undefined;
  return options;
}

/** Fetch the manifest and the fonts it lists, and register each of them. */
async function __jubarteLoadFontPack(location) {
  const manifestUrl = location ? new URL(location, __jubarteFontPackBase()) : __jubarteFontPackDefault;
  const manifest = await fetch(manifestUrl);
  if (!manifest.ok) throw new Error(`font pack: ${manifestUrl} answered ${manifest.status}`);
  const listed = (await manifest.json()).fonts || [];
  for (const font of listed) {
    const file = await fetch(new URL(font.file, manifestUrl));
    if (!file.ok) throw new Error(`font pack: ${font.file} answered ${file.status}`);
    const bytes = new Uint8Array(await file.arrayBuffer());
    registerFont(font.family, Boolean(font.bold), Boolean(font.italic), bytes);
  }
}

/**
 * The init the module exports: the engine's own init, wrapped so the font
 * pack loads once the instance is ready.
 */
function __jubarteFontPackInit(engineInit) {
  return async function init(options) {
    const settings = __jubarteFontPackOptions(options);
    let fontPack;
    let forwarded = options;
    if (settings) {
      // The fontPack option belongs to this wrapper: the engine's init must
      // not see it.
      if ("fontPack" in settings) fontPack = settings.fontPack;
      forwarded = "module_or_path" in settings ? { module_or_path: settings.module_or_path } : undefined;
    }
    const instance = await engineInit(forwarded);
    if (fontPack !== false) {
      try {
        await __jubarteLoadFontPack(fontPack);
      } catch (error) {
        // The pack is optional: no pack, a broken pack or a font that will
        // not register is not a failure of the engine.
        if (typeof console !== "undefined" && console.debug) {
          console.debug("jubarte: the font pack was not loaded:", error);
        }
      }
    }
    return instance;
  };
}
