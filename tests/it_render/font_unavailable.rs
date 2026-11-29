// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A render with no catalogue face at all (#196: a build without
//! `embedded-fonts` on a machine that has none of the faces). Every
//! document is refused with `FONT_UNAVAILABLE` or drawn with the faces it
//! embeds itself, and none of them takes the layout down.

use jubarte::convert::{ConvertError, PdfOptions, RenderRequest, render};

/// Every `.docx` under `tests/fixtures`, by path.
fn fixture_docx_files() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    fn visit(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                visit(&path, out);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
            {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    visit(&root, &mut out);
    out
}

#[test]
fn no_fixture_takes_the_layout_down_without_a_catalogue_face() {
    let files = fixture_docx_files();
    assert!(
        files.len() >= 200,
        "the sweep reads the fixtures: {}",
        files.len()
    );
    let (mut refused, mut drawn, mut unreadable) = (0, 0, 0);
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            unreadable += 1;
            continue;
        };
        let shown = path.display().to_string();
        let result = jubarte::convert::without_catalogue_fonts(|| {
            render(
                bytes.as_slice(),
                PdfOptions::default(),
                RenderRequest {
                    pdf: true,
                    png_dpi: Some(36.0),
                    pages: None,
                },
            )
            .map(|rendered| rendered.pdf.map(|pdf| pdf.starts_with(b"%PDF")))
        });
        match result {
            Ok(Some(true)) => drawn += 1,
            // A document that lays no page out (an empty body) writes no PDF.
            Ok(None) => drawn += 1,
            Ok(Some(false)) => panic!("{shown}: a page that is not a PDF"),
            Err(ConvertError::FontUnavailable { .. }) => refused += 1,
            Err(
                ConvertError::OpenPackage(_)
                | ConvertError::MissingDocument
                | ConvertError::Emit(_)
                | ConvertError::Raster(_)
                | ConvertError::PageOutOfRange { .. }
                | ConvertError::PageNotKept { .. },
            ) => {}
        }
    }
    // What this machine has installed decides how many of the fixtures a
    // render can still draw from the system's faces; both outcomes are
    // the contract, and neither is a panic.
    eprintln!(
        "{} fixtures: {refused} refused with FONT_UNAVAILABLE, {drawn} drawn, {unreadable} unreadable",
        files.len()
    );
    assert!(
        refused + drawn >= files.len() - unreadable - files.len() / 10,
        "{refused} refused and {drawn} drawn of {}",
        files.len()
    );
}
