// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The machine's own fonts and the font pack, for the web builds (#439).
//
// The pack (jubarte-fonts) is optional: a missing pack, a broken one or
// a font that will not register is not an error, and never a rejection of
// init(). The engine then draws with the fonts it embeds.
//
// The machine's own fonts come from Local Font Access: the browser holds
// them, and the app asks for them with requestLocalFonts() from a user
// gesture, because the browser asks the user for the permission and the
// API needs that gesture to do so. A conversion registers only the
// families the document asks for. A browser without the API, a refused
// permission and any failure are not errors: the pack answers instead,
// and nothing is ever asked for implicitly.

const __jubarteFontPackDefault = new URL("../../jubarte-fonts/manifest.json", import.meta.url);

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

// The fonts the browser gave us, and the bytes fetched for them.
let __jubarteLocalFonts = null;
const __jubarteLocalBytes = new Map();

// Whether the machine's own fonts are used at all: the caller's option
// turns them off, and the font pack answers instead.
let __jubarteSystemFontsOn = true;

/**
 * Ask the browser for the machine's own fonts (Local Font Access).
 *
 * Call it from a user gesture: the browser asks the user for the
 * permission, and the API needs that gesture to do so. The fonts are
 * kept for the conversions that follow; only the families a document
 * asks for are registered.
 *
 * A browser without the API, a refused permission and any failure are
 * not errors: the font pack answers instead. The function says whether
 * the machine's own fonts are available.
 */
export async function requestLocalFonts() {
  if (typeof window === "undefined" || typeof window.queryLocalFonts !== "function") {
    return false;
  }
  try {
    if (navigator.permissions && typeof navigator.permissions.query === "function") {
      const status = await navigator.permissions.query({ name: "local-fonts" });
      if (status && status.state === "denied") return false;
    }
    const fonts = await window.queryLocalFonts();
    if (!Array.isArray(fonts)) return false;
    __jubarteLocalFonts = fonts;
    return true;
  } catch (error) {
    // No permission, no API, or a browser that refuses: the pack answers.
    return false;
  }
}

/**
 * Whether the browser lets this page read the machine's own fonts.
 *
 * The permission is asked for, never taken: a page that may not read the
 * machine's fonts answers with the font pack instead, and a conversion
 * never prompts.
 */
async function __jubarteLocalFontsGranted() {
  if (typeof navigator === "undefined" || !navigator.permissions) return false;
  if (typeof navigator.permissions.query !== "function") return false;
  try {
    const status = await navigator.permissions.query({ name: "local-fonts" });
    return Boolean(status && status.state === "granted");
  } catch (error) {
    // A browser that does not know the permission: the pack answers.
    return false;
  }
}

/** The bytes of a local font, fetched once and kept. */
async function __jubarteLocalFontBytes(font) {
  const key = String(font.postscriptName || font.fullName || font.family || "");
  if (__jubarteLocalBytes.has(key)) return __jubarteLocalBytes.get(key);
  let bytes = null;
  try {
    const blob = await font.blob();
    bytes = new Uint8Array(await blob.arrayBuffer());
  } catch (error) {
    bytes = null;
  }
  __jubarteLocalBytes.set(key, bytes);
  return bytes;
}

/** The face of a program a PostScript name names: a collection holds
 * several faces, and the browser names the one it gives. */
function __jubarteLocalFaceIndex(bytes, postscriptName) {
  const reader = __jubarteReader((offset, length) => bytes.subarray(offset, offset + length));
  const head = reader.read(0, 12);
  if (head.length < 12) return -1;
  let count = 1;
  if (head[0] === 0x74 && head[1] === 0x74 && head[2] === 0x63 && head[3] === 0x66) {
    count = __jubarteU32(head, 8);
  }
  for (let index = 0; index < count; index++) {
    const facts = __jubarteFacts(fontFaceFacts, reader, index);
    if (facts && facts.postscript && facts.postscript === postscriptName) return index;
  }
  return count === 1 ? 0 : -1;
}

/**
 * Register the machine's own faces of every family a document asks for.
 *
 * Only the families the document names are registered, and only the
 * faces the browser names: a collection's faces share one blob, and the
 * PostScript name says which of them this is.
 */
async function __jubarteRegisterLocalFonts(docx) {
  if (!__jubarteSystemFontsOn) return;
  if (!__jubarteLocalFonts) return;
  // Only a granted permission answers: a conversion never prompts, and a
  // page that may not read the machine's fonts draws with the pack.
  if (!(await __jubarteLocalFontsGranted())) return;
  let needs;
  try {
    needs = JSON.parse(documentFontFamilies(docx));
  } catch (error) {
    return;
  }
  const wanted = new Set(
    needs.map((need) => String(need.family || "").trim().toLowerCase())
  );
  if (!wanted.size) return;
  for (const font of __jubarteLocalFonts) {
    const family = String(font.family || "").trim().toLowerCase();
    const full = String(font.fullName || "").trim().toLowerCase();
    if (!wanted.has(family) && !wanted.has(full)) continue;
    const bytes = await __jubarteLocalFontBytes(font);
    if (!bytes || !bytes.length) continue;
    const index = __jubarteLocalFaceIndex(bytes, font.postscriptName);
    if (index < 0) continue;
    const reader = __jubarteReader((at, length) => bytes.subarray(at, at + length));
    const facts = __jubarteFacts(fontFaceFacts, reader, index);
    if (!facts || !facts.outlines) continue;
    // The Word family name: Windows reports "Calibri Light" as the
    // family Calibri and the style Light, and Word lays it out as its
    // own family.
    const name = facts.wordFamily || font.family;
    if (!name) continue;
    registerFontFaces(
      bytes,
      JSON.stringify([
        {
          family: name,
          bold: Boolean(facts.bold),
          italic: Boolean(facts.italic),
          faceIndex: index,
        },
      ]),
      "system"
    );
  }
}

/**
 * Render a DOCX to PDF, with the machine's own fonts.
 *
 * The browser holds the machine's fonts, and its Local Font Access API
 * hands them over a blob at a time: the conversion is therefore
 * asynchronous, and this is the conversion that registers them first.
 * The families the document asks for are the ones registered; the rest
 * of the machine's fonts are left alone.
 *
 * The bytes fetched here are kept, so a later plain `docxToPdf` draws
 * with the same fonts.
 */
export async function docxToPdfWithSystemFonts(docx, ...args) {
  await __jubarteRegisterLocalFonts(docx);
  return docxToPdf(docx, ...args);
}

/**
 * The init the module exports: the engine's own init, wrapped so the font
 * pack loads once the instance is ready.
 */
function __jubarteFontPackInit(engineInit) {
  return async function init(options) {
    const settings = __jubarteFontPackOptions(options);
    if (settings && settings.systemFonts === false) {
      __jubarteSystemFontsOn = false;
    }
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
