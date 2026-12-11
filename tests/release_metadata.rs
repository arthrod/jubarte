// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Meta tests for convert packaging: bundled Carlito/Liberation font assets,
//! their OFL license files, the render crate's `THIRD_PARTY_NOTICES.md`,
//! `Cargo.toml` `include` globs, and cross-file version/changelog consistency.
//!
//! These do not re-test `convert::docx_to_pdf` itself (unchanged in this
//! diff) — only the new/edited files: fonts, licenses, notices,
//! `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`. The desktop app's version
//! and CHANGELOG are its own repository's (arthrod/jubarte-app), checked by
//! its scripts/release-engine.sh before an engine release publishes.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"))
}

fn read_bytes(rel: &str) -> Vec<u8> {
    let path = repo_root().join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"))
}

// ---------------------------------------------------------------------------
// Bundled font assets (crates/jubarte-render/assets/fonts/*.ttf)
// ---------------------------------------------------------------------------

const CARLITO_FONTS: &[&str] = &[
    "Carlito-Regular.ttf",
    "Carlito-Bold.ttf",
    "Carlito-Italic.ttf",
    "Carlito-BoldItalic.ttf",
];

const LIBERATION_SANS_FONTS: &[&str] = &[
    "LiberationSans-Regular.ttf",
    "LiberationSans-Bold.ttf",
    "LiberationSans-Italic.ttf",
    "LiberationSans-BoldItalic.ttf",
];

const LIBERATION_SERIF_FONTS: &[&str] = &[
    "LiberationSerif-Regular.ttf",
    "LiberationSerif-Bold.ttf",
    "LiberationSerif-Italic.ttf",
    "LiberationSerif-BoldItalic.ttf",
];

const LIBERATION_MONO_FONTS: &[&str] = &[
    "LiberationMono-Regular.ttf",
    "LiberationMono-Bold.ttf",
    "LiberationMono-Italic.ttf",
    "LiberationMono-BoldItalic.ttf",
];

/// The face equations take when the machine has no Cambria Math (#387).
const MATH_FONTS: &[&str] = &["JubarteMath-Regular.ttf"];

fn all_bundled_fonts() -> Vec<&'static str> {
    CARLITO_FONTS
        .iter()
        .chain(LIBERATION_SANS_FONTS.iter())
        .chain(LIBERATION_SERIF_FONTS.iter())
        .chain(LIBERATION_MONO_FONTS.iter())
        .chain(MATH_FONTS.iter())
        .copied()
        .collect()
}

fn font_path(name: &str) -> String {
    format!("crates/jubarte-render/assets/fonts/{name}")
}

#[test]
fn every_bundled_font_file_exists_and_is_a_plausible_size() {
    for name in all_bundled_fonts() {
        let bytes = read_bytes(&font_path(name));
        assert!(
            bytes.len() > 10_000,
            "{name} is suspiciously small ({} bytes) — looks truncated/placeholder",
            bytes.len()
        );
        assert!(
            bytes.len() < 5_000_000,
            "{name} is suspiciously large ({} bytes)",
            bytes.len()
        );
    }
}

#[test]
fn every_bundled_font_has_a_recognized_sfnt_signature() {
    for name in all_bundled_fonts() {
        let bytes = read_bytes(&font_path(name));
        assert!(bytes.len() >= 4, "{name} too short to have a header");
        let ok = bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) // TrueType
            || bytes.starts_with(b"OTTO") // OpenType/CFF
            || bytes.starts_with(b"true") // legacy Apple TrueType
            || bytes.starts_with(b"ttcf"); // TrueType collection
        assert!(
            ok,
            "{name} has an unrecognized sfnt signature: {:?}",
            &bytes[..4]
        );
    }
}

#[test]
fn every_bundled_font_parses_with_ttf_parser_and_has_glyphs_and_cmap() {
    for name in all_bundled_fonts() {
        let bytes = read_bytes(&font_path(name));
        let face = ttf_parser::Face::parse(&bytes, 0)
            .unwrap_or_else(|e| panic!("{name} failed to parse with ttf-parser: {e:?}"));
        assert!(
            face.number_of_glyphs() > 0,
            "{name} parsed but reports zero glyphs"
        );
        assert!(
            face.tables().cmap.is_some(),
            "{name} is missing a cmap table (required for text shaping/embedding)"
        );
        assert!(face.units_per_em() > 0, "{name} reports zero units-per-em");
    }
}

#[test]
fn bold_and_italic_variants_are_distinct_from_regular() {
    // Guards against accidentally committing a duplicated/placeholder font
    // file under the wrong style name.
    let families: [&[&str]; 4] = [
        CARLITO_FONTS,
        LIBERATION_SANS_FONTS,
        LIBERATION_SERIF_FONTS,
        LIBERATION_MONO_FONTS,
    ];
    for family in families {
        let &[regular, bold, italic, bold_italic] = family else {
            panic!("expected exactly 4 styles per family");
        };
        let regular_bytes = read_bytes(&font_path(regular));
        for other in [bold, italic, bold_italic] {
            let other_bytes = read_bytes(&font_path(other));
            assert_ne!(
                regular_bytes, other_bytes,
                "{regular} and {other} are byte-for-byte identical"
            );
        }
    }
}

#[test]
fn rustybuzz_can_load_every_bundled_font() {
    // rustybuzz is the shaping engine `convert::docx_to_pdf` relies on; a
    // font that ttf-parser accepts but rustybuzz rejects would silently
    // break shaping at runtime.
    for name in all_bundled_fonts() {
        let bytes = read_bytes(&font_path(name));
        assert!(
            rustybuzz::Face::from_slice(&bytes, 0).is_some(),
            "{name} failed to load via rustybuzz::Face::from_slice"
        );
    }
}

// ---------------------------------------------------------------------------
// Font license files
// ---------------------------------------------------------------------------

#[test]
fn carlito_license_file_is_ofl_and_credits_typoland() {
    let text = read("crates/jubarte-render/assets/fonts/LICENSE-Carlito");
    assert!(
        text.contains("SIL OPEN FONT LICENSE"),
        "LICENSE-Carlito missing OFL header"
    );
    assert!(
        text.contains("Version 1.1"),
        "LICENSE-Carlito missing OFL version"
    );
    assert!(
        text.contains("tyPoland"),
        "LICENSE-Carlito missing tyPoland Lukasz Dziedzic attribution"
    );
    assert!(
        text.contains("Carlito"),
        "LICENSE-Carlito does not mention the reserved font name"
    );
}

#[test]
fn liberation_license_file_is_ofl_and_credits_red_hat() {
    let text = read("crates/jubarte-render/assets/fonts/LICENSE-Liberation");
    assert!(
        text.contains("SIL OPEN FONT LICENSE"),
        "LICENSE-Liberation missing OFL header"
    );
    assert!(
        text.contains("Version 1.1") || text.contains("1.1"),
        "LICENSE-Liberation missing OFL version"
    );
    assert!(
        text.contains("Red Hat"),
        "LICENSE-Liberation missing Red Hat, Inc. attribution"
    );
    assert!(
        text.contains("Liberation"),
        "LICENSE-Liberation does not mention the reserved font name"
    );
}

// ---------------------------------------------------------------------------
// THIRD_PARTY_NOTICES.md — the render crate's notice covers its fonts
// ---------------------------------------------------------------------------

/// The row of the render crate's notice table that lists `files`.
fn render_notice_row(files: &str) -> String {
    read("crates/jubarte-render/THIRD_PARTY_NOTICES.md")
        .lines()
        .find(|line| line.starts_with('|') && line.contains(files))
        .unwrap_or_else(|| panic!("THIRD_PARTY_NOTICES.md has no row for {files}"))
        .to_string()
}

#[test]
fn render_notices_cover_carlito_fonts_with_ofl() {
    let row = render_notice_row("`assets/fonts/Carlito-*.ttf`");
    for want in [
        "OFL-1.1",
        "tyPoland Lukasz Dziedzic",
        "assets/fonts/LICENSE-Carlito",
    ] {
        assert!(
            row.contains(want),
            "the Carlito row does not name {want}: {row}"
        );
    }
}

#[test]
fn render_notices_cover_liberation_fonts_with_ofl() {
    let row = render_notice_row("`assets/fonts/Liberation*.ttf`");
    for want in [
        "OFL-1.1",
        "Red Hat, Inc.",
        "assets/fonts/LICENSE-Liberation",
    ] {
        assert!(
            row.contains(want),
            "the Liberation row does not name {want}: {row}"
        );
    }
}

#[test]
fn the_math_face_is_a_renamed_truetype_stix_two_math_under_ofl() {
    // The PDF writer embeds TrueType outlines only, and "STIX Two" is a
    // Reserved Font Name, so the modified face must carry another name.
    let bytes = read_bytes(&font_path("JubarteMath-Regular.ttf"));
    assert!(
        bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]),
        "JubarteMath-Regular.ttf must have TrueType outlines"
    );
    let face = ttf_parser::Face::parse(&bytes, 0).expect("JubarteMath parses");
    assert!(
        face.tables().math.is_some(),
        "JubarteMath has no MATH table"
    );
    let family: Vec<String> = face
        .names()
        .into_iter()
        .filter(|n| n.name_id == ttf_parser::name_id::FAMILY)
        .filter_map(|n| n.to_string())
        .collect();
    // Every name but the copyright, trademark and licence ones (0, 7, 13,
    // 14), which travel unchanged, drops the reserved name.
    let kept: Vec<String> = face
        .names()
        .into_iter()
        .filter(|n| ![0, 7, 13, 14].contains(&n.name_id))
        .filter_map(|n| n.to_string())
        .filter(|n| n.contains("STIX"))
        .collect();
    assert!(
        kept.is_empty(),
        "the modified face keeps the reserved name: {kept:?}"
    );
    // Vulgar fractions, and the parts the MATH table assembles a tall
    // integral from, survive the cut.
    for c in ['\u{2153}', '\u{2154}', '\u{222B}', '\u{2A0C}'] {
        assert!(
            face.glyph_index(c).is_some(),
            "JubarteMath lacks U+{:04X}",
            c as u32
        );
    }
    for name in ["uni222B.up", "uni222C.up", "uni2233.up"] {
        assert!(
            face.glyph_index_by_name(name).is_some(),
            "JubarteMath lacks the assembly glyph {name}"
        );
    }
    assert!(family.iter().any(|f| f == "Jubarte Math"), "{family:?}");
    let text = read("crates/jubarte-render/assets/fonts/LICENSE-JubarteMath")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for want in [
        "SIL OPEN FONT LICENSE",
        "Version 1.1",
        "Reserved Font Name STIX Two",
        "Modified Version",
        "Tiro Typeworks",
    ] {
        assert!(text.contains(want), "LICENSE-JubarteMath lacks {want:?}");
    }
    let row = render_notice_row("`assets/fonts/JubarteMath-Regular.ttf`");
    for want in ["OFL-1.1", "assets/fonts/LICENSE-JubarteMath", "STIX Two"] {
        assert!(
            row.contains(want),
            "the Jubarte Math row does not name {want}: {row}"
        );
    }
}

#[test]
fn the_render_crate_ships_its_notices() {
    let manifest = read("crates/jubarte-render/Cargo.toml");
    let package = manifest.split("[dependencies]").next().unwrap_or_default();
    assert!(
        package.contains("\"/THIRD_PARTY_NOTICES.md\""),
        "crates/jubarte-render/Cargo.toml `include` must ship THIRD_PARTY_NOTICES.md beside the fonts"
    );
}

#[test]
fn the_installable_fonts_carry_their_licence_texts() {
    // scripts/install.sh and the release archives copy these beside the fonts
    for (file, licence, holder) in [
        (
            "LICENSE-Selawik",
            "SIL OPEN FONT LICENSE",
            "Microsoft Corporation",
        ),
        ("LICENSE-RobotoCondensed", "Apache License", "Google Inc."),
    ] {
        let text = read(&format!("assets/fonts/extra/{file}"));
        assert!(
            text.contains(licence),
            "{file} does not carry the {licence} text"
        );
        assert!(text.contains(holder), "{file} does not name {holder}");
    }
    let notice = read("assets/fonts/extra/THIRD_PARTY_NOTICES.md");
    for glob in ["`RobotoCondensed-*.ttf`", "`Selawik-*.ttf`"] {
        assert!(
            notice.contains(glob),
            "assets/fonts/extra/THIRD_PARTY_NOTICES.md has no row for {glob}"
        );
    }
}

// ---------------------------------------------------------------------------
// Cargo.toml packaging (`include`) + new dependencies
// ---------------------------------------------------------------------------

/// Pull out the contents of the `include = [ ... ]` array in `Cargo.toml` as
/// a list of trimmed, quote-stripped entries. Intentionally simple (no toml
/// crate dependency) since we only need the literal strings between the
/// brackets.
fn cargo_toml_include_entries() -> Vec<String> {
    let text = read("Cargo.toml");
    let start = text.find("include = [").expect("include array present");
    let after = &text[start + "include = [".len()..];
    let end = after.find(']').expect("include array closed");
    let body = &after[..end];
    body.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_end_matches(',').trim_matches('"').to_string())
        .collect()
}

#[test]
fn cargo_toml_include_entries_are_all_anchored() {
    // Regression guard for the bug fixed in this PR: cargo `include` globs
    // use gitignore semantics, so an unanchored "README.md" would also match
    // every README.md nested under e.g. jubarte-app/**/node_modules. Every
    // entry must start with "/".
    let entries = cargo_toml_include_entries();
    assert!(!entries.is_empty(), "expected at least one include entry");
    for entry in &entries {
        assert!(
            entry.starts_with('/'),
            "unanchored include pattern {entry:?} can match nested paths outside the crate root"
        );
    }
}

#[test]
fn cargo_toml_include_ships_the_bundled_fonts() {
    // The fonts moved to the render crate (plan D6): its manifest ships
    // them, not the root's.
    let entries = read("crates/jubarte-render/Cargo.toml")
        .split("[dependencies]")
        .next()
        .unwrap_or_default()
        .to_string();
    assert!(
        entries.contains("/assets/**"),
        "crates/jubarte-render/Cargo.toml `include` must ship assets/** so the published crate embeds the fonts"
    );
}

#[test]
fn cargo_toml_declares_the_font_and_image_dependencies() {
    let text = read("crates/jubarte-render/Cargo.toml");
    for dep in ["ttf-parser", "rustybuzz", "image"] {
        assert!(
            text.contains(dep),
            "Cargo.toml [dependencies] is missing `{dep}`, required by convert::docx_to_pdf"
        );
    }
}

#[test]
fn cargo_lock_is_consistent_with_the_new_dependencies() {
    let lock = read("Cargo.lock").replace("\r\n", "\n");
    for pkg in [
        "name = \"ttf-parser\"",
        "name = \"rustybuzz\"",
        "name = \"image\"",
    ] {
        assert!(
            lock.contains(pkg),
            "Cargo.lock does not contain a resolved entry for {pkg}"
        );
    }
    // The workspace member's own lock entry must track the manifest version.
    let v = env!("CARGO_PKG_VERSION");
    assert!(
        lock.contains(&format!("name = \"jubarte\"\nversion = \"{v}\"")),
        "Cargo.lock's jubarte entry is not pinned to {v}"
    );
}

// ---------------------------------------------------------------------------
// Version / changelog consistency across the crate and the desktop app
// ---------------------------------------------------------------------------

/// Desktop app version: since 0.9.2 the app ships at the engine's version.
const EXPECTED_VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
fn root_changelog_has_a_dated_entry_and_release_link_for_the_version() {
    let changelog = read("CHANGELOG.md");
    let heading = format!("## [{EXPECTED_VERSION}]");
    assert!(
        changelog.contains(&heading),
        "CHANGELOG.md is missing a `{heading}` section"
    );
    // The test is named "dated entry", so require the date rather than
    // accepting a bare `## [0.7.1]`. Matched as a shape, not a pinned
    // constant, so cutting a release does not mean editing two places.
    let dated = changelog
        .lines()
        .filter(|line| line.starts_with(&heading))
        .any(|line| {
            let rest = line[heading.len()..].trim_start();
            let Some(date) = rest.strip_prefix("- ") else {
                return false;
            };
            let date = date.trim();
            date.len() == 10
                && date.as_bytes()[4] == b'-'
                && date.as_bytes()[7] == b'-'
                && date.char_indices().all(|(i, c)| {
                    if i == 4 || i == 7 {
                        c == '-'
                    } else {
                        c.is_ascii_digit()
                    }
                })
        });
    assert!(
        dated,
        "CHANGELOG.md `{heading}` heading must carry a `- YYYY-MM-DD` release date"
    );
    let link = format!(
        "[{EXPECTED_VERSION}]: https://github.com/jandira-tech/jubarte/releases/tag/v{EXPECTED_VERSION}"
    );
    assert!(
        changelog.contains(&link),
        "CHANGELOG.md is missing the release-link footer for {EXPECTED_VERSION}"
    );
    // The heading must appear before its own release-link footnote.
    let heading_idx = changelog.find(&heading).unwrap();
    let link_idx = changelog.find(&link).unwrap();
    assert!(
        heading_idx < link_idx,
        "release link footer for {EXPECTED_VERSION} appears before its section heading"
    );
}

#[test]
fn root_changelog_orders_the_new_version_above_the_previous_one() {
    let changelog = read("CHANGELOG.md");
    let idx_071 = changelog.find("## [0.7.1]").expect("0.7.1 section present");
    let idx_070 = changelog.find("## [0.7.0]").expect("0.7.0 section present");
    assert!(
        idx_071 < idx_070,
        "0.7.1 changelog entry must be listed above the older 0.7.0 entry"
    );
}

// ---------------------------------------------------------------------------
// README.md — new PDF-conversion / multi-language-binding documentation
// ---------------------------------------------------------------------------

#[test]
fn readme_documents_the_convert_cli_and_library_entry_point() {
    let readme = read("README.md");
    assert!(
        readme.contains("jubarte convert"),
        "README.md CLI section no longer documents `jubarte convert`"
    );
    assert!(
        readme.contains("convert::docx_to_pdf"),
        "README.md library table no longer documents `convert::docx_to_pdf`"
    );
}

#[test]
fn readme_advertises_python_and_npm_packages() {
    let readme = read("README.md");
    assert!(
        readme.contains("pypi.org/project/jubarte-docx"),
        "README.md is missing the PyPI package link"
    );
    assert!(
        readme.contains("npmjs.com/package/jubarte-wasm"),
        "README.md is missing the npm package link"
    );
    assert!(
        readme.contains("jubarte-python/"),
        "README.md repository layout no longer lists jubarte-python/"
    );
}
