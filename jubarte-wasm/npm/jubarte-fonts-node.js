// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The machine's own fonts and the font pack, for the node builds (#439).
//
// The pack (jubarte-fonts) is an optional dependency: a missing pack is
// not an error, the engine then draws with the fonts it embeds. Any other
// failure is a real fault, and is raised rather than swallowed.
//
// The machine's own fonts come first: a document that asks for a family
// the machine has is painted with the machine's own face, the face Word
// draws. Only the families a document asks for are looked for, and only
// the table directory and the name, OS/2 and post tables of a file are
// read to find them: a whole font file is read only when a family is
// really used.
//
// The engine's own policy (which folders a family is looked for in,
// which file names a catalogue slot answers to, what a font program says
// about itself) comes from the wasm build, so the node build reads the
// same places the native build reads.

const __jubarteFs = require("node:fs");
const __jubarteOs = require("node:os");
const __jubartePath = require("node:path");

// The font pack, when it is installed beside this package.
try {
  const pack = require("jubarte-fonts");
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

// The machine's own fonts: a family -> the faces that answer for it.
// Built once, lazily, and kept for the life of the process.
const __jubarteSystemIndex = new Map();

// Whether the machine's own fonts are read at all. The caller may turn
// them off, and $JUBARTE_SYSTEM_FONTS=off turns them off as it does in
// the native build.
let __jubarteSystemFontsOn = true;

function __jubarteSystemFontsEnabled() {
  if (!__jubarteSystemFontsOn) return false;
  return process.env.JUBARTE_SYSTEM_FONTS !== "off";
}

// The machine's own environment, as the engine's font policy needs it
// (#439). The wasm build has no environment of its own: the folders it
// looks a family for in are the native build's own, so the native
// build's environment is what it is given.
let __jubarteEnvironmentJson = null;
function __jubarteEnvironment() {
  if (__jubarteEnvironmentJson !== null) return __jubarteEnvironmentJson;
  const home = __jubarteOs.homedir();
  const env = {
    home: home || null,
    platform: process.platform,
    fontDir: process.env.JUBARTE_FONT_DIR || null,
    appData: process.env.APPDATA || null,
    localAppData: process.env.LOCALAPPDATA || null,
    windowsDir: process.env.WINDIR || null,
    systemRoot: process.env.SystemRoot || null,
    xdgDataHome: process.env.XDG_DATA_HOME || null,
  };
  __jubarteEnvironmentJson = JSON.stringify(env);
  return __jubarteEnvironmentJson;
}

// The engine's own policy for a family: the folders it is looked for
// in, the file names a catalogue slot answers to, and what a font
// program says about itself.
function __jubartePolicy(family) {
  const wasm = module.exports;
  return JSON.parse(
    wasm.fontSearchPolicy(family, true, __jubarteEnvironment())
  );
}

// A folder's entries, sorted: the native build reads them in that order.
function __jubarteListing(dir) {
  let entries;
  try {
    entries = __jubarteFs.readdirSync(dir, { withFileTypes: true });
  } catch (error) {
    // A folder that is not there, or that may not be read, holds no
    // font: the search moves on.
    return [];
  }
  return entries
    .filter((entry) => entry.isFile() || entry.isSymbolicLink())
    .map((entry) => __jubartePath.join(dir, entry.name))
    .sort();
}

// The folders under the roots the native build walks: breadth first,
// sorted within each folder, and bounded by the bounds the policy
// carries, so a deep or looping tree stays bounded. Symbolic links are
// not followed.
function __jubarteNestedDirs(roots, depth, limit) {
  const dirs = [];
  let level = [];
  for (const root of roots) {
    dirs.push(root);
    level.push(root);
  }
  for (let step = 0; step < depth; step++) {
    const next = [];
    for (const dir of level) {
      let entries;
      try {
        entries = __jubarteFs.readdirSync(dir, { withFileTypes: true });
      } catch (error) {
        // A folder that is not there, or that may not be read, holds no
        // font: the search moves on.
        continue;
      }
      const children = entries
        .filter((entry) => entry.isDirectory())
        .map((entry) => __jubartePath.join(dir, entry.name))
        .sort();
      next.push(...children);
    }
    const room = limit - dirs.length;
    if (room <= 0) break;
    const kept = next.slice(0, room);
    if (!kept.length) break;
    dirs.push(...kept);
    level = kept;
  }
  return dirs;
}

function __jubarteIsFile(file) {
  try {
    return __jubarteFs.statSync(file).isFile();
  } catch (error) {
    return false;
  }
}

function __jubarteIsDir(file) {
  try {
    return __jubarteFs.statSync(file).isDirectory();
  } catch (error) {
    return false;
  }
}

// A reader over a font file: the bytes at an offset, and no more. The
// table directory and the three tables the engine reads are all the
// index needs.
function __jubarteFileReader(file) {
  let fd;
  try {
    fd = __jubarteFs.openSync(file, "r");
  } catch (error) {
    return null;
  }
  return {
    read(offset, length) {
      if (length <= 0) return new Uint8Array(0);
      const buffer = Buffer.allocUnsafe(length);
      const read = __jubarteFs.readSync(fd, buffer, 0, length, offset);
      return new Uint8Array(buffer.buffer, buffer.byteOffset, read);
    },
    close() {
      try {
        __jubarteFs.closeSync(fd);
      } catch (error) {
        // The file is gone; nothing to close.
      }
    },
  };
}

// What a face of a file says about itself.
function __jubarteFileFacts(file, faceIndex) {
  const reader = __jubarteFileReader(file);
  if (!reader) return null;
  try {
    return __jubarteFacts(module.exports.fontFaceFacts, reader, faceIndex);
  } catch (error) {
    return null;
  } finally {
    reader.close();
  }
}

// How many faces a font file holds: one, or the faces of a collection.
function __jubarteFaceCount(file) {
  const reader = __jubarteFileReader(file);
  if (!reader) return 0;
  try {
    const head = reader.read(0, 12);
    if (head.length < 12) return 0;
    if (
      head[0] !== 0x74 ||
      head[1] !== 0x74 ||
      head[2] !== 0x63 ||
      head[3] !== 0x66
    ) {
      return 1;
    }
    const count = __jubarteU32(head, 8);
    return count > 0 ? count : 0;
  } catch (error) {
    return 0;
  } finally {
    reader.close();
  }
}

function __jubarteExtension(file) {
  const at = file.lastIndexOf(".");
  return at < 0 ? "" : file.slice(at + 1).toLowerCase();
}

function __jubarteStem(file) {
  const name = __jubartePath.basename(file);
  const at = name.lastIndexOf(".");
  return at < 0 ? name : name.slice(0, at);
}

// The style a face is, as the engine reads it.
function __jubarteStyle(facts) {
  return { bold: Boolean(facts.bold), italic: Boolean(facts.italic) };
}

// The ranking the native build gives a candidate face: the family name
// it carries decides, and a face off its style's width or weight comes
// further back. None when the face is not the family's.
function __jubarteGeneralPass(facts, family) {
  const want = family.toLowerCase();
  let base = null;
  for (const entry of facts.families) {
    if (String(entry.name).toLowerCase() !== want) continue;
    if (entry.id === 1) {
      base = 0;
      break;
    }
    if (entry.id === 16 && base === null) base = 4;
  }
  if (base === null) return null;
  return base + (facts.passAdjust || 0);
}

// The faces that answer for a family: the file, the face of it, and the
// style. The index is built once and kept.
function __jubarteSystemFaces(family) {
  const key = family.trim().toLowerCase();
  const cached = __jubarteSystemIndex.get(key);
  if (cached) return cached;
  let faces = [];
  try {
    faces = __jubarteFindSystemFaces(family);
  } catch (error) {
    // A folder that may not be read, or a font that is not one: the
    // family is simply not on this machine.
    faces = [];
  }
  __jubarteSystemIndex.set(key, faces);
  return faces;
}

function __jubarteFindSystemFaces(family) {
  const policy = __jubartePolicy(family);
  const candidates = [];
  // A family the catalogue slot paints is drawn with that slot's own
  // program: the file names Word gives the slot, in the folders the slot
  // prefers. The slot's file is not on this machine, the family is
  // looked for by its own name, as the native build does.
  if (policy.catalogue) {
    __jubarteSlotFaces(policy, candidates);
    if (!candidates.length) {
      __jubarteInstalledFaces(policy, policy.slotFamily || family, candidates);
    }
  } else if (policy.cjkStems && policy.cjkStems.length) {
    // An East Asian family answers to its own file stems, and to nothing
    // else: Word keeps those faces in its own folders.
    __jubarteCjkFaces(policy, family, candidates);
  } else {
    // The machine's own folders, Word's cloud-font cache and jubarte's
    // own folder.
    __jubarteInstalledFaces(policy, family, candidates);
  }
  return __jubartePickFaces(candidates);
}

// The catalogue slot's own files: the names Word gives them, in the
// folders the slot prefers.
function __jubarteSlotFaces(policy, candidates) {
  const styles = [
    [false, false],
    [true, false],
    [false, true],
    [true, true],
  ];
  for (let index = 0; index < 4; index++) {
    const names = policy.slotFiles[index];
    if (!names || !names.length) continue;
    for (const dir of policy.slotDirs) {
      let found = null;
      for (const name of names) {
        const file = __jubartePath.join(dir, name);
        if (__jubarteIsFile(file)) {
          found = file;
          break;
        }
      }
      if (!found) continue;
      candidates.push({
        file: found,
        faceIndex: 0,
        bold: styles[index][0],
        italic: styles[index][1],
        pass: 0,
        group: 0,
        late: 0,
      });
      break;
    }
  }
  // Word's cloud-font cache holds the slot's own program under a
  // numeric name: the PostScript name says which program it is.
  if (!policy.slotCloudDir || !policy.slotPostscripts.length) return;
  for (const file of __jubarteListing(policy.slotCloudDir)) {
    if (__jubarteExtension(file) !== "ttf") continue;
    const facts = __jubarteFileFacts(file, 0);
    if (!facts || !facts.postscript) continue;
    for (const entry of policy.slotPostscripts) {
      const [name, bold, italic] = entry;
      if (name !== facts.postscript) continue;
      candidates.push({
        file,
        faceIndex: 0,
        bold: Boolean(bold),
        italic: Boolean(italic),
        pass: 0,
        group: 0,
        late: 0,
      });
    }
  }
}

// The faces of an East Asian family, from the folders Word keeps them
// in: the file stems the family answers to, and the face of each file
// that carries the family's name.
function __jubarteCjkFaces(policy, family, candidates) {
  const wasm = module.exports;
  const want = wasm.foldFontFamily(family);
  const files = [];
  for (const dir of policy.cjkDirs) {
    for (const file of __jubarteListing(dir)) {
      const ext = __jubarteExtension(file);
      if (ext !== "ttf" && ext !== "otf" && ext !== "ttc") continue;
      const stem = wasm.foldFontFamily(__jubarteStem(file));
      const rank = policy.cjkStems.indexOf(stem);
      if (rank < 0) continue;
      const name = __jubartePath.basename(file);
      if (files.some((entry) => entry.name === name)) continue;
      files.push({ rank, file, name });
    }
  }
  files.sort((a, b) => a.rank - b.rank);
  for (const entry of files) {
    const count = __jubarteFaceCount(entry.file);
    for (let index = 0; index < count; index++) {
      const facts = __jubarteFileFacts(entry.file, index);
      if (!facts || !facts.outlines) continue;
      let pass = null;
      for (const name of facts.families) {
        if (wasm.foldFontFamily(String(name.name)) !== want) continue;
        if (name.id === 1) {
          pass = 0;
          break;
        }
        if (name.id === 16 && pass === null) pass = 1;
      }
      if (pass === null && entry.rank === 0 && index === 0) pass = 2;
      if (pass === null) continue;
      candidates.push({
        file: entry.file,
        faceIndex: index,
        bold: Boolean(facts.bold),
        // The East Asian rule reads the slant on its own.
        italic: Boolean(facts.italicBit) || Boolean(facts.italicAngle),
        pass,
        group: 1,
        late: 0,
      });
    }
  }
}

// The faces of a family from the machine's own folders, from Word's
// cloud-font cache and from jubarte's own folder.
function __jubarteInstalledFaces(policy, family, candidates) {
  const wasm = module.exports;
  // The family is looked for by its own name: the file's own name table
  // has to carry it, as the native build requires.
  const scan = family;
  const key = wasm.normalizeFontName(scan);
  const latin = key.length >= 3;
  const found = [];
  const collected = [];
  const dirs = [];
  for (const dir of policy.dirs) dirs.push([dir, false]);
  // The roots the machine's folders are nested under (Linux keeps its
  // faces in folders under them): the folders under them are searched
  // too, as the native build searches them.
  if (policy.dirRoots && policy.dirRoots.length) {
    const nested = __jubarteNestedDirs(
      policy.dirRoots,
      policy.dirDepth || 0,
      policy.dirLimit || 0,
    );
    for (const dir of nested) dirs.push([dir, false]);
  }
  for (const dir of __jubarteCloudDirs(policy, scan)) dirs.push([dir, true]);
  if (policy.userDir) dirs.push([policy.userDir, false]);
  for (const [dir, familyFolder] of dirs) {
    for (const file of __jubarteListing(dir)) {
      const ext = __jubarteExtension(file);
      const stem = wasm.normalizeFontName(__jubarteStem(file));
      // A collection is named for its whole family: its faces answer to
      // their own names.
      if (ext === "ttc" && latin && stem.length >= 3 && key.startsWith(stem)) {
        const count = __jubarteFaceCount(file);
        for (let index = 0; index < count; index++) {
          const candidate = __jubarteCandidate(file, index, scan, 1);
          if (candidate) collected.push(candidate);
        }
        continue;
      }
      if (ext !== "ttf" && ext !== "otf") continue;
      // A system file may be named short of its family: its own name
      // decides. Word's own folder keeps the name-index path below.
      const shortOk = !dir.endsWith("DFonts");
      const named =
        latin &&
        (stem.startsWith(key) ||
          (shortOk && stem.length >= 5 && key.startsWith(stem)));
      if (!(familyFolder || named)) continue;
      const candidate = __jubarteCandidate(file, 0, scan, 0);
      if (candidate) found.push(candidate);
    }
  }
  // Windows abbreviates its file names: its folders also answer by the
  // family name inside each file.
  for (const [dir] of dirs) {
    if (!__jubarteWindowsFontsDir(dir)) continue;
    for (const file of __jubarteListing(dir)) {
      const ext = __jubarteExtension(file);
      if (ext !== "ttf" && ext !== "otf") continue;
      const candidate = __jubarteCandidate(file, 0, scan, 0);
      if (candidate) found.push(candidate);
    }
  }
  found.push(...collected);
  if (!found.length && latin) {
    // Word's own fonts carry abbreviated file names: match its folder by
    // the family name inside each file.
    for (const [dir] of dirs) {
      if (!dir.endsWith("DFonts")) continue;
      for (const file of __jubarteListing(dir)) {
        const ext = __jubarteExtension(file);
        if (ext !== "ttf" && ext !== "otf") continue;
        const candidate = __jubarteCandidate(file, 0, scan, 0);
        if (candidate) found.push(candidate);
      }
    }
  }
  candidates.push(...found);
}

// A Windows font folder: the system's or the per-user one.
function __jubarteWindowsFontsDir(dir) {
  const parts = dir.split(/[\\/]/).filter(Boolean);
  return (
    parts.length >= 2 &&
    parts[parts.length - 1].toLowerCase() === "fonts" &&
    parts[parts.length - 2].toLowerCase() === "windows"
  );
}

// One candidate face of a family: its file, its face, its style and how
// far it is from the family's own.
function __jubarteCandidate(file, faceIndex, family, late) {
  const facts = __jubarteFileFacts(file, faceIndex);
  if (!facts || !facts.outlines) return null;
  const pass = __jubarteGeneralPass(facts, family);
  if (pass === null) return null;
  const style = __jubarteStyle(facts);
  return {
    file,
    faceIndex,
    bold: style.bold,
    italic: style.italic,
    pass,
    group: 2,
    late,
  };
}

// Word's cloud-font cache: the folder of the family, and the folders of
// the families it is a style of.
function __jubarteCloudDirs(policy, family) {
  if (!policy.cloudRoot) return [];
  const wasm = module.exports;
  const root = policy.cloudRoot;
  const own = __jubartePath.join(root, family);
  if (__jubarteIsDir(own)) return [own];
  const out = [own];
  const want = wasm.foldFontFamily(family);
  for (const dir of __jubarteListing(root)) {
    if (!__jubarteIsDir(dir)) continue;
    const parent = wasm.foldFontFamily(__jubartePath.basename(dir));
    if (
      parent.length >= 3 &&
      parent.length < want.length &&
      want.startsWith(parent)
    ) {
      out.push(dir);
    }
  }
  // A family whose name has no Latin in it: Word files it under its
  // English name, and the folder's own fonts carry the name.
  if (!/[a-z0-9]{3}/i.test(want)) {
    for (const dir of __jubarteListing(root)) {
      if (!__jubarteIsDir(dir)) continue;
      if (out.includes(dir)) continue;
      for (const file of __jubarteListing(dir)) {
        const ext = __jubarteExtension(file);
        if (ext !== "ttf" && ext !== "otf") continue;
        const facts = __jubarteFileFacts(file, 0);
        if (!facts) continue;
        const carries = facts.families.some(
          (name) => wasm.foldFontFamily(String(name.name)) === want
        );
        if (carries) {
          out.push(dir);
          break;
        }
      }
    }
  }
  return out;
}

// The best face per style: the catalogue slot's own file first, then
// the best ranked face of the machine's own folders.
function __jubartePickFaces(candidates) {
  // The native build ranks the candidates by how well the face answers
  // for the family, and keeps the order it found them in for the ties.
  // A face off its collection answers after a loose file of the same
  // rank: Word draws its own face over a system's collection.
  const ordered = candidates
    .map((candidate, order) => Object.assign({}, candidate, { order }))
    .sort(
      (a, b) =>
        a.group - b.group || a.pass - b.pass || a.late - b.late || a.order - b.order
    );
  const out = [];
  for (const candidate of ordered) {
    const style = candidate.bold
      ? candidate.italic
        ? "bi"
        : "b"
      : candidate.italic
        ? "i"
        : "r";
    if (out.some((face) => face.style === style)) continue;
    out.push(Object.assign({}, candidate, { style }));
  }
  return out;
}

// Register the machine's own faces of a family.
function __jubarteRegisterSystemFamily(family) {
  const wasm = module.exports;
  const faces = __jubarteSystemFaces(family);
  if (!faces.length) return;
  const policy = __jubartePolicy(family);
  // The name the faces answer under: the catalogue slot's family when
  // the family names one, else the family itself.
  const name = policy.registerAs || policy.slotFamily || family;
  const byFile = new Map();
  for (const face of faces) {
    if (!byFile.has(face.file)) byFile.set(face.file, []);
    byFile.get(face.file).push(face);
  }
  for (const [file, group] of byFile) {
    let bytes;
    try {
      bytes = __jubarteFs.readFileSync(file);
    } catch (error) {
      continue;
    }
    const specs = group.map((face) => ({
      family: name,
      bold: face.bold,
      italic: face.italic,
      faceIndex: face.faceIndex,
    }));
    wasm.registerFontFaces(bytes, JSON.stringify(specs), "system");
  }
}

// The machine's own faces of every family a document asks for.
function __jubarteRegisterSystemFonts(docx) {
  if (!__jubarteSystemFontsEnabled()) return;
  let needs;
  try {
    needs = JSON.parse(module.exports.documentFontFamilies(docx));
  } catch (error) {
    // A package that cannot be read has no fonts to register.
    return;
  }
  const seen = new Set();
  for (const need of needs) {
    const family = String(need.family || "");
    if (!family) continue;
    const key = family.trim().toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    __jubarteRegisterSystemFamily(family);
  }
}

// The conversion reads the machine's own fonts first: the families the
// document asks for are registered before it is laid out.
const __jubarteDocxToPdf = module.exports.docxToPdf;
if (typeof __jubarteDocxToPdf === "function") {
  module.exports.docxToPdf = function (docx, ...rest) {
    __jubarteRegisterSystemFonts(docx);
    return __jubarteDocxToPdf(docx, ...rest);
  };
}

// The font report reads the machine's own fonts first, like the
// conversion does.
const __jubarteFontReport = module.exports.fontReport;
if (typeof __jubarteFontReport === "function") {
  module.exports.fontReport = function (docx) {
    __jubarteRegisterSystemFonts(docx);
    return __jubarteFontReport(docx);
  };
}

// The loader's own option: systemFonts false leaves the machine's own
// fonts out, as $JUBARTE_SYSTEM_FONTS=off does.
function __jubarteSetSystemFonts(options) {
  if (
    options &&
    typeof options === "object" &&
    !Array.isArray(options) &&
    !(options instanceof Uint8Array) &&
    options.systemFonts === false
  ) {
    __jubarteSystemFontsOn = false;
  } else {
    __jubarteSystemFontsOn = true;
  }
}

// The node build has no init of its own: the loader takes the option.
module.exports.setSystemFonts = function (options) {
  __jubarteSetSystemFonts(options);
};

// The init takes the loader's own option as well.
const __jubarteInit = module.exports.default;
if (typeof __jubarteInit === "function") {
  module.exports.default = function (options) {
    __jubarteSetSystemFonts(options);
    return __jubarteInit(options);
  };
}
