// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A render with no face from the machine and none from the catalogue
//! (#196: a build without `embedded-fonts` on a machine that has none of
//! the faces). Every document is refused with `FONT_UNAVAILABLE` or drawn
//! with the faces it embeds itself, and none takes the layout down.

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
fn no_fixture_takes_the_layout_down_without_any_font() {
    let files = fixture_docx_files();
    assert!(
        files.len() >= 200,
        "the sweep reads the fixtures: {}",
        files.len()
    );
    let (mut refused, mut drawn, mut other, mut unreadable) = (0, 0, 0, 0);
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else {
            unreadable += 1;
            continue;
        };
        let shown = path.display().to_string();
        let result = jubarte::convert::without_any_font(|| {
            render(
                bytes.as_slice(),
                PdfOptions::default(),
                RenderRequest {
                    pdf: true,
                    png_dpi: None,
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
            // A fixture a conversion refuses for another reason (a probe
            // of a refusal elsewhere in the suite): the fonts play no part.
            Err(_) => other += 1,
        }
    }
    eprintln!(
        "{} fixtures: {refused} refused with FONT_UNAVAILABLE, {drawn} drawn from their own embedded faces, {other} refused otherwise",
        files.len()
    );
    assert!(
        refused + drawn + other + unreadable == files.len(),
        "{refused} + {drawn} + {other} + {unreadable} of {}",
        files.len()
    );
    assert!(
        other + unreadable <= files.len() / 50,
        "{other} of {} fixtures were refused for another reason, {unreadable} unreadable",
        files.len()
    );
    // Only a document that embeds every face it paints in draws without
    // any other; the fixtures are ordinary Word documents.
    assert!(
        drawn <= files.len() / 20,
        "{drawn} of {} drew without any font but their own",
        files.len()
    );
    assert!(
        refused >= files.len() * 9 / 10,
        "{refused} of {} refused",
        files.len()
    );
}
