// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The font pack's loader for the web builds that have the renderer (web,
// web-pdf). build-npm.sh appends this file to the built JavaScript and
// wraps its default export, so the pack loads once the instance is ready.
//
// The pack (jubarte-fonts) is optional: a missing pack, a broken one or
// a font that will not register is not an error, and never a rejection of
// init(). The engine then draws with the fonts it embeds.

// The pack beside this package, in node_modules (a hoisted install).
const __jubarteFontPackDefault = new URL("../../jubarte-fonts/manifest.json", import.meta.url);

/**
 * Where the pack is looked for when the caller names no manifest: beside
 * this package (npm's default, hoisted layout), then under it (npm's
 * nested install strategy puts it in jubarte-wasm/node_modules). The
 * nested path is built at run time, so a bundler does not try to bundle
 * a file the layout it builds may not have.
 */
function __jubarteFontPackDefaults() {
  const nested = ["..", "node_modules", "jubarte-fonts", "manifest.json"].join("/");
  return [__jubarteFontPackDefault, new URL(nested, import.meta.url)];
}

/** How long init() waits for the pack before it goes on without it (ms). */
const __jubarteFontPackTimeout = 30000;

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

/**
 * Fetch the manifest and the fonts it lists, and register each of them.
 * `signal` aborts every request, body reads included.
 */
async function __jubarteLoadFontPack(location, signal) {
  const candidates = location ? [new URL(location, __jubarteFontPackBase())] : __jubarteFontPackDefaults();
  let manifest;
  let manifestUrl;
  for (const candidate of candidates) {
    const answer = await fetch(candidate, { signal });
    if (answer.ok) {
      manifest = answer;
      manifestUrl = candidate;
      break;
    }
  }
  if (!manifest) throw new Error(`font pack: no manifest at ${candidates.join(", ")}`);
  const listed = (await manifest.json()).fonts || [];
  for (const font of listed) {
    const file = await fetch(new URL(font.file, manifestUrl), { signal });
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
    let timeout = __jubarteFontPackTimeout;
    let forwarded = options;
    if (settings) {
      // The fontPack options belong to this wrapper: the engine's init must
      // not see them.
      if ("fontPack" in settings) fontPack = settings.fontPack;
      if (typeof settings.fontPackTimeout === "number") timeout = settings.fontPackTimeout;
      forwarded = "module_or_path" in settings ? { module_or_path: settings.module_or_path } : undefined;
    }
    const instance = await engineInit(forwarded);
    if (fontPack !== false) {
      // A request that stalls must not hold init(): past the budget every
      // request is aborted and the engine goes on with the fonts it
      // embeds. The fonts registered by then stay registered.
      const controller = typeof AbortController === "function" ? new AbortController() : undefined;
      const timer = controller
        ? setTimeout(() => controller.abort(new Error(`font pack: no answer in ${timeout} ms`)), timeout)
        : undefined;
      try {
        await __jubarteLoadFontPack(fontPack, controller?.signal);
      } catch (error) {
        // The pack is optional: no pack, a broken pack or a font that will
        // not register is not a failure of the engine.
        if (typeof console !== "undefined" && console.debug) {
          console.debug("jubarte: the font pack was not loaded:", error);
        }
      } finally {
        if (timer !== undefined) clearTimeout(timer);
      }
    }
    return instance;
  };
}
