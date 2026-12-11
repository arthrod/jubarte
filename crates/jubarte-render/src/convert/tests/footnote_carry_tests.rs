// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A footnote that does not fit under its reference opens the footnote
//! area of the next page, as Word does (#369). Word keeps the
//! referencing line on its page and prints the note whole at the foot
//! of the next one, where it comes before that page's own notes.

use super::layout_scenario_branch_tests::{fonts, parsed_with};
use super::*;

/// A body line: 20pt exactly, no space before or after it.
const LINE: &str = r#"<w:spacing w:before="0" w:after="0" w:line="400" w:lineRule="exact"/>"#;

/// The page: 300x250pt with a 10pt margin all round, so the body runs
/// from 10pt to 240pt and the note area grows up from the foot.
fn sect() -> String {
    r#"<w:sectPr><w:pgSz w:w="6000" w:h="5000"/><w:pgMar w:top="200" w:bottom="200" w:left="400" w:right="400" w:header="200" w:footer="200"/></w:sectPr>"#.to_string()
}

fn para(text: &str) -> String {
    format!(r#"<w:p><w:pPr>{LINE}</w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

/// A paragraph whose last run carries a footnote reference.
fn ref_para(text: &str, id: &str) -> String {
    format!(
        r#"<w:p><w:pPr>{LINE}</w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r><w:r><w:footnoteReference w:id="{id}"/></w:r></w:p>"#
    )
}

/// The body: note 5 is cited on the first line, note 7 on the eighth
/// (its line ends 170pt down, 203.16pt is the foot of the page with
/// note 5 in it) and note 8 on the line after the foot, so it lands
/// on the next page.
fn body() -> String {
    let mut s = ref_para("RefFive", "5");
    for i in 0..6 {
        s.push_str(&para(&format!("Fill{i}")));
    }
    s.push_str(&ref_para("Alpha", "7"));
    s.push_str(&para("Fill7"));
    s.push_str(&ref_para("RefEight", "8"));
    s.push_str(&para("Omega"));
    s.push_str(&sect());
    s
}

/// The notes part. The long note 7 carries 40pt of space before it,
/// so it needs more room under its reference than the page has.
fn footnotes(long_seven: bool) -> String {
    let before = if long_seven {
        r#"<w:pPr><w:spacing w:before="800"/></w:pPr>"#
    } else {
        ""
    };
    format!(
        r#"<w:footnotes xmlns:w="{uri}"><w:footnote w:id="5"><w:p><w:r><w:t>NoteFive</w:t></w:r></w:p></w:footnote><w:footnote w:id="7"><w:p>{before}<w:r><w:t>NoteSeven</w:t></w:r></w:p></w:footnote><w:footnote w:id="8"><w:p><w:r><w:t>NoteEight</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
        uri = W::URI
    )
}

fn package(footnotes_xml: &str) -> PartFs {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "[Content_Types].xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(
        br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#,
    )
    .unwrap();
    zip.start_file(
        "word/footnotes.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(footnotes_xml.as_bytes()).unwrap();
    PartFs::open(&zip.finish().unwrap().into_inner()).unwrap()
}

fn sheet() -> StyleSheet {
    StyleSheet {
        defaults: Defaults::word(),
        by_id: HashMap::new(),
        tables: HashMap::new(),
        theme: ThemeFonts::default(),
        latent: true,
        default_table: true,
    }
}

fn laid(long_seven: bool) -> Vec<Page> {
    let pkg = package(&footnotes(long_seven));
    let (mut blocks, page) = parsed_with(&pkg, "", &body());
    let display = number_footnote_refs(&mut blocks);
    let (notes, separator) = load_footnotes(&pkg, "word/document.xml", &sheet());
    let catalog = FootnoteCatalog {
        notes,
        display,
        separator,
    };
    let (pages, _) = layout_with_facts(&fonts(), &page, &HfChrome::default(), &blocks, 15, catalog);
    pages
}

/// A page's text, glyph by glyph joined.
fn text(page: &Page) -> String {
    page.ops
        .iter()
        .filter_map(|op| match op {
            Op::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// A page's lines: the text of each baseline, with its y (the
/// distance from the foot of the page).
fn lines(page: &Page) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    for op in &page.ops {
        let Op::Text { text, y, .. } = op else {
            continue;
        };
        match out.last_mut() {
            Some((line, ly)) if (*ly - *y).abs() < 0.5 => line.push_str(text),
            _ => out.push((text.clone(), *y)),
        }
    }
    out
}

fn y_of(page: &Page, needle: &str) -> f32 {
    lines(page)
        .into_iter()
        .find(|(line, _)| line.contains(needle))
        .unwrap_or_else(|| panic!("{needle} is not on the page"))
        .1
}

#[test]
fn a_note_that_does_not_fit_under_its_reference_opens_the_next_page() {
    let pages = laid(true);
    assert!(pages.len() >= 2, "{} pages", pages.len());
    assert!(
        text(&pages[0]).contains("Alpha"),
        "the referencing line stays on its page: {}",
        text(&pages[0])
    );
    assert!(
        !text(&pages[0]).contains("NoteSeven"),
        "the note does not sit under its reference: {}",
        text(&pages[0])
    );
    assert!(
        text(&pages[1]).contains("NoteSeven"),
        "the note opens the next page's footnote area: {}",
        text(&pages[1])
    );
    // The carried note keeps its number and is laid before the notes
    // the next page claims for itself.
    assert!(
        y_of(&pages[1], "NoteSeven") > y_of(&pages[1], "NoteEight"),
        "the carried note is laid first"
    );
}

#[test]
fn a_note_that_fits_keeps_its_reference_on_the_same_page() {
    let pages = laid(false);
    assert!(pages.len() >= 2, "{} pages", pages.len());
    assert!(text(&pages[0]).contains("Alpha"), "{}", text(&pages[0]));
    assert!(
        text(&pages[0]).contains("NoteSeven"),
        "a note that fits stays with its reference: {}",
        text(&pages[0])
    );
    assert!(
        !text(&pages[1]).contains("NoteSeven"),
        "the note does not travel to the next page: {}",
        text(&pages[1])
    );
}
