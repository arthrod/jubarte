// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0
//
// The machine's own fonts, for the npm build (#439).
//
// This file is appended to the built JavaScript of the node and the web
// builds. It holds the parts both share, and it is no module of its own:
// the same file serves a CommonJS build and an ES module.
//
// The engine's own policy comes from the wasm build, which exports it:
// the folders a family is looked for in, the file names a catalogue slot
// answers to, and what a font program says about itself. The JavaScript
// side only reads the files.

// A reader over a font file: the bytes at an offset.
function __jubarteReader(read) {
  return { read };
}

function __jubarteU32(bytes, at) {
  return (
    ((bytes[at] << 24) |
      (bytes[at + 1] << 16) |
      (bytes[at + 2] << 8) |
      bytes[at + 3]) >>>
    0
  );
}

// The table directory of a font file: the place of every table. A
// collection holds several faces, each with its own directory.
function __jubarteTables(reader, faceIndex) {
  const head = reader.read(0, 12);
  if (head.length < 12) return null;
  let at = 0;
  if (head[0] === 0x74 && head[1] === 0x74 && head[2] === 0x63 && head[3] === 0x66) {
    // A collection: the face's own directory is at its own offset.
    const offsets = reader.read(12, 4 * (faceIndex + 1));
    if (offsets.length < 4 * (faceIndex + 1)) return null;
    at = __jubarteU32(offsets, faceIndex * 4);
  }
  const dir = reader.read(at, 12);
  if (dir.length < 12) return null;
  const count = (dir[4] << 8) | dir[5];
  const records = reader.read(at + 12, 16 * count);
  const tables = new Map();
  for (let index = 0; index < count; index++) {
    const record = index * 16;
    if (record + 16 > records.length) break;
    const tag = String.fromCharCode(
      records[record],
      records[record + 1],
      records[record + 2],
      records[record + 3]
    );
    tables.set(tag, {
      offset: __jubarteU32(records, record + 8),
      length: __jubarteU32(records, record + 12),
    });
  }
  return tables;
}

// What a face says about itself: the engine reads the tables.
//
// `readFacts` is the engine's own `fontFaceFacts`: the node build keeps
// it in the module's exports, the web build in the module's scope.
function __jubarteFacts(readFacts, reader, faceIndex) {
  const tables = __jubarteTables(reader, faceIndex);
  if (!tables) return null;
  const slice = (tag) => {
    const table = tables.get(tag);
    return table ? reader.read(table.offset, table.length) : new Uint8Array(0);
  };
  const facts = JSON.parse(
    readFacts(slice("name"), slice("OS/2"), slice("post"))
  );
  // A face without TrueType outlines cannot be embedded in a PDF.
  facts.outlines = tables.has("glyf");
  return facts;
}

// The face of a family a program carries: the name the program gives
// itself, and the Word family it answers for.
function __jubarteFamilyOf(facts) {
  return facts.wordFamily || "";
}
