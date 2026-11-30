// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

// The README pin rewrite of scripts/bump-version.mjs: a version string is
// interpolated into a RegExp, so it must be escaped whole — a `$` in it
// anchors the pattern and leaves the pin stale. Run: node --test scripts/
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { bumpCargoVersions, bumpReadmePins, bumpSkillVersion, escapeRegExp } from "./bump-version.mjs";

test("escapeRegExp makes any string match itself, backslash included", () => {
  for (const text of ['1.\\0.$"', "0.12.0", "[a-z]+\\d{2}"]) {
    assert.ok(new RegExp(`^${escapeRegExp(text)}$`).test(text), text);
  }
});

test("a pin holding regex metacharacters is still found and rewritten", () => {
  // Backslash, dot, dollar and quote in one pin (CodeQL #1059,
  // js/incomplete-sanitization): escaping only the dots let `$` anchor the
  // pattern, so the pin was left exactly as it was.
  const hostile = '1.\\0.$"';
  const readme = `jubarte = "${hostile}"\njubarte@${hostile}\n`;
  const bumped = bumpReadmePins(readme, hostile, "2.0.0");
  assert.ok(bumped.includes('jubarte = "2.0.0"'), bumped);
  assert.ok(bumped.includes("jubarte@2.0.0"), bumped);
  assert.ok(!bumped.includes(hostile), bumped);
});

test("an ordinary version moves every README pin", () => {
  const readme = [
    'jubarte = "0.11.0"',
    "jubarte@0.11.0",
    "https://badge.socket.dev/cargo/package/jubarte-redlines/0.11.0",
    'jubarte-redlines = { version = "0.11", default-features = false }',
  ].join("\n");
  assert.equal(
    bumpReadmePins(readme, "0.11.0", "0.12.0"),
    [
      'jubarte = "0.12.0"',
      "jubarte@0.12.0",
      "https://badge.socket.dev/cargo/package/jubarte-redlines/0.12.0",
      'jubarte-redlines = { version = "0.12", default-features = false }',
    ].join("\n"),
  );
});

function stageCodemod(t) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "jubarte-bump-"));
  t.after(() => fs.rmSync(scratch, { recursive: true, force: true }));
  const root = path.join(scratch, "real");
  fs.mkdirSync(path.join(root, "scripts"), { recursive: true });
  fs.copyFileSync(fileURLToPath(new URL("./bump-version.mjs", import.meta.url)), path.join(root, "scripts/bump-version.mjs"));
  fs.writeFileSync(path.join(root, "Cargo.toml"), '[package]\nname = "jubarte-redlines"\nversion = "0.12.0"\n');
  fs.writeFileSync(path.join(root, "README.md"), 'jubarte = "0.12.0"\njubarte@0.12.0\n');
  fs.writeFileSync(path.join(root, "gemini-extension.json"), '{"version":"0.12.0"}\n');
  for (const dir of ['skills/jubarte', 'crates/jubarte-mcp/skill/jubarte']) {
    fs.mkdirSync(path.join(root, dir), { recursive: true });
    fs.writeFileSync(path.join(root, dir, 'SKILL.md'), '---\nname: jubarte\nmetadata:\n  version: "0.12.0"\n---\n');
  }
  return { scratch, root };
}

test("the workspace version and every = pin bump together", () => {
  const cargo = [
    "[workspace.package]",
    'version = "0.18.0"',
    "",
    "[workspace.dependencies]",
    'jubarte-dom = { path = "crates/jubarte-dom", version = "=0.18.0" }',
    'jubarte-opc = { path = "crates/jubarte-opc", version = "=0.18.0" }',
    'serde = "1"',
  ].join("\n");
  const bumped = bumpCargoVersions(cargo, "0.19.0");
  assert.match(bumped, /^version = "0\.19\.0"$/m);
  assert.equal((bumped.match(/version = "=0\.19\.0"/g) ?? []).length, 2);
  assert.ok(!bumped.includes("0.18.0"));
  assert.ok(bumped.includes('serde = "1"'));
});

test("a third-party exact pin keeps its version", () => {
  // jubarte-mcp pins rmcp exactly (`=3.12.0`). The blanket `=x.y.z` rewrite
  // moved it to the release's version, a release of rmcp that does not
  // exist, and step 1 of the 0.21.0 rehearsal stopped on it.
  const cargo = [
    "[workspace.package]",
    'version = "0.20.0"',
    "[workspace.dependencies]",
    'jubarte-dom = { path = "crates/jubarte-dom", version = "=0.20.0" }',
    'jubarte-mcp = { path = "crates/jubarte-mcp", version = "=0.20.0", default-features = false }',
    'rmcp = { version = "=3.12.0", default-features = false, features = ["server"] }',
    'other = "=0.20.0"',
    "",
  ].join("\n");
  const bumped = bumpCargoVersions(cargo, "0.21.0");
  assert.equal((bumped.match(/version = "=0\.21\.0"/g) ?? []).length, 2);
  assert.ok(bumped.includes('rmcp = { version = "=3.12.0"'), bumped);
  assert.ok(bumped.includes('other = "=0.20.0"'), bumped);
});

test("the real manifest keeps every third-party pin", () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const cargo = fs.readFileSync(path.join(here, "..", "Cargo.toml"), "utf8");
  const bumped = bumpCargoVersions(cargo, "9.9.9");
  for (const line of cargo.split("\n").filter((l) => /^[\w-]+ = \{.*version = "=/.test(l) && !l.includes('path = "'))) {
    assert.ok(bumped.includes(line), line);
  }
});

test("the real manifest's workspace version bumps, its comment kept", () => {
  // Cargo.toml's version line carries a trailing comment; a pattern anchored
  // at the line's end moved the pins and left the workspace version behind.
  const here = path.dirname(fileURLToPath(import.meta.url));
  const cargo = fs.readFileSync(path.join(here, "..", "Cargo.toml"), "utf8");
  const [, prev] = cargo.match(/^version = "(\d+\.\d+\.\d+)"/m);
  const bumped = bumpCargoVersions(cargo, "9.9.9");
  const line = bumped.split("\n").find((l) => l.startsWith("version = "));
  assert.equal(line, cargo.split("\n").find((l) => l.startsWith("version = ")).replace(prev, "9.9.9"));
  assert.ok(!new RegExp(`version = "=?${escapeRegExp(prev)}"`).test(bumped));
});

for (const flags of [[], ["--preserve-symlinks-main"]]) {
  test(`the codemod bumps through a symlinked directory ${flags.join(" ")}`, (t) => {
    const { scratch, root } = stageCodemod(t);
    const link = path.join(scratch, "linked");
    fs.symlinkSync(root, link, "junction");
    const result = spawnSync(process.execPath, [...flags, path.join(link, "scripts/bump-version.mjs"), "9.9.9"], {
      encoding: "utf8", env: { ...process.env, JUBARTE_RELEASE_SH: "1" },
    });
    assert.equal(result.status, 0, result.stderr);
    assert.match(fs.readFileSync(path.join(root, "Cargo.toml"), "utf8"), /^version = "9\.9\.9"$/m);
    assert.equal(fs.readFileSync(path.join(root, "README.md"), "utf8"), 'jubarte = "9.9.9"\njubarte@9.9.9\n');
    assert.equal(JSON.parse(fs.readFileSync(path.join(root, "gemini-extension.json"), "utf8")).version, "9.9.9");
    for (const dir of ['skills/jubarte', 'crates/jubarte-mcp/skill/jubarte']) {
      assert.match(fs.readFileSync(path.join(root, dir, 'SKILL.md'), 'utf8'), /  version: "9\.9\.9"/);
    }
  });
}

for (const importer of ["eval", "script"]) {
  test(`importing the codemod from ${importer} does not run main`, (t) => {
    const { root } = stageCodemod(t);
    const source = `import ${JSON.stringify(pathToFileURL(path.join(root, "scripts/bump-version.mjs")).href)};`;
    const args = ["--input-type=module", "-e", source];
    if (importer === "script") {
      const entry = path.join(root, "importer.mjs");
      fs.writeFileSync(entry, source);
      args.splice(0, args.length, entry, "9.9.9");
    }
    const result = spawnSync(process.execPath, args, { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout + result.stderr, "");
    assert.match(fs.readFileSync(path.join(root, "Cargo.toml"), "utf8"), /^version = "0\.12\.0"$/m);
  });
}

test("the codemod bumps a version that carries a trailing comment", (t) => {
  // The root Cargo.toml: `version = "0.18.0" # the release script bumps this…`.
  const { root } = stageCodemod(t);
  const manifest = [
    "[workspace.package]",
    'version = "0.12.0" # the release script bumps this and the "=" pins together',
    "",
    "[workspace.dependencies]",
    'jubarte-dom = { path = "crates/jubarte-dom", version = "=0.12.0" }',
    "",
  ].join("\n");
  fs.writeFileSync(path.join(root, "Cargo.toml"), manifest);
  const result = spawnSync(process.execPath, [path.join(root, "scripts/bump-version.mjs"), "9.9.9"], {
    encoding: "utf8", env: { ...process.env, JUBARTE_RELEASE_SH: "1" },
  });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(
    fs.readFileSync(path.join(root, "Cargo.toml"), "utf8"),
    manifest.replace('"0.12.0" #', '"9.9.9" #').replace("=0.12.0", "=9.9.9"),
  );
});

// SonarCloud javascript:S5852 on #327: `[ \t]+.*\r?\n` inside a repeated
// group backtracked over a long blank line that ends in a stray CR, quadratic
// in its length (40 000 spaces took 0.8 s). The rewrite reads line by line.
test("a long hostile metadata line is refused in linear time", () => {
  const hostile = "---\nmetadata:\n" + " ".repeat(200_000) + "\rx\n---\n";
  const start = performance.now();
  assert.throws(() => bumpSkillVersion(hostile, "1.2.3"), /missing skill metadata\.version/);
  const elapsed = performance.now() - start;
  assert.ok(elapsed < 250, `${elapsed.toFixed(0)} ms`);
});

test("skill frontmatter written with CRLF bumps, its line endings kept", () => {
  const skill = '---\r\nname: jubarte\r\nmetadata:\r\n  author: J\r\n  version: "0.1.0"  \r\n---\r\n  version: "0.1.0"\r\n';
  assert.equal(bumpSkillVersion(skill, "0.2.0"), skill.replace('  version: "0.1.0"  ', '  version: "0.2.0"  '));
});

test("a skill without frontmatter or metadata.version is refused", () => {
  for (const skill of ["name: x\n", "\n---\nmetadata:\n  version: \"1.0.0\"\n---\n", "---\nmetadata:\n  version: \"1.0.0\"\n"]) {
    assert.throws(() => bumpSkillVersion(skill, "1.2.3"), /missing skill frontmatter/, JSON.stringify(skill));
  }
  for (const skill of ["---\nname: x\n---\n", "---\nmetadata:\nversion: \"1.0.0\"\n---\n", "---\nmetadata:\n  author: x\n---\n  version: \"1.0.0\"\n"]) {
    assert.throws(() => bumpSkillVersion(skill, "1.2.3"), /missing skill metadata\.version/, JSON.stringify(skill));
  }
});
