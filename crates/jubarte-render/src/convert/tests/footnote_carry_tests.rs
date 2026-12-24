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
    laid_with(&body(), &footnotes(long_seven))
}

/// The pages of a body with its notes part.
fn laid_with(body: &str, footnotes_xml: &str) -> Vec<Page> {
    let pkg = package(footnotes_xml);
    let (mut blocks, page) = parsed_with(&pkg, "", body);
    let display = number_footnote_refs(&mut blocks);
    let parts = load_footnote_parts(&pkg, "word/document.xml", &sheet());
    let catalog = FootnoteCatalog {
        notes: parts.notes,
        display,
        separator: parts.separator,
        continuation: parts.continuation,
    };
    let (pages, _) = layout_with_facts(&fonts(), &page, &HfChrome::default(), &blocks, 15, catalog);
    pages
}

/// A body of `fill` filler lines and a last line whose runs carry the
/// given footnote references, in order.
fn body_refs(fill: usize, refs: &[&str]) -> String {
    let mut s = String::new();
    for i in 0..fill {
        s.push_str(&para(&format!("Fill{i}")));
    }
    let mut runs = String::new();
    for (i, id) in refs.iter().enumerate() {
        if i > 0 {
            runs.push_str(&format!(
                r#"<w:r><w:t xml:space="preserve">{}</w:t></w:r>"#,
                i + 1
            ));
        }
        runs.push_str(&format!(r#"<w:r><w:footnoteReference w:id="{id}"/></w:r>"#));
    }
    s.push_str(&format!(
        r#"<w:p><w:pPr>{LINE}</w:pPr><w:r><w:t xml:space="preserve">RefLine</w:t></w:r>{runs}</w:p>"#
    ));
    s.push_str(&sect());
    s
}

/// The notes part: one note per entry, with its text.
fn notes_part(entries: &[(&str, &str)]) -> String {
    let mut s = format!(r#"<w:footnotes xmlns:w="{uri}">"#, uri = W::URI);
    for (id, text) in entries {
        s.push_str(&format!(
            r#"<w:footnote w:id="{id}"><w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:footnote>"#
        ));
    }
    s.push_str("</w:footnotes>");
    s
}

/// The rules a page draws: their widths.
fn rules(page: &Page) -> Vec<f32> {
    page.ops
        .iter()
        .filter_map(|op| match op {
            Op::FillRect { w, .. } => Some(*w),
            _ => None,
        })
        .collect()
}

/// The page's text, glyph by glyph joined.
fn all_text(pages: &[Page]) -> String {
    pages.iter().map(text).collect::<String>()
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

/// A carried note on the last page opens a new page: it never lies over
/// the body it was carried from (Word, #370).
#[test]
fn a_carried_note_on_the_last_page_opens_a_page_and_overlaps_nothing() {
    // 21 filler lines and the referencing line fill two pages; the
    // referencing line is the last line of the second, with no room
    // under it for the note.
    let pages = laid_with(
        &body_refs(21, &["1"]),
        &notes_part(&[("1", "NoteLast text over the body")]),
    );
    assert_eq!(pages.len(), 3, "the carried note opens the third page");
    assert!(
        text(&pages[1]).contains("RefLine"),
        "the referencing line stays on the last page: {}",
        text(&pages[1])
    );
    assert!(
        !text(&pages[1]).contains("NoteLast"),
        "the note is not painted over the body: {}",
        text(&pages[1])
    );
    assert!(
        text(&pages[2]).contains("NoteLast"),
        "the note opens the page after the last one: {}",
        text(&pages[2])
    );
}

/// Each note is decided on its own: a note that fits under its
/// reference stays there, and a note that starts but does not fit is
/// split, its head on this page and its tail on the next (Word, #370).
#[test]
fn two_notes_on_one_line_are_decided_one_by_one() {
    let long = format!("NoteTwo {} TAILWORD", "alpha bravo charlie ".repeat(12));
    let pages = laid_with(
        &body_refs(7, &["1", "2"]),
        &notes_part(&[("1", "NoteOne"), ("2", &long)]),
    );
    assert_eq!(pages.len(), 2, "the tail of the second note opens a page");
    assert!(
        text(&pages[0]).contains("RefLine"),
        "the referencing line stays: {}",
        text(&pages[0])
    );
    assert!(
        text(&pages[0]).contains("NoteOne"),
        "the note that fits keeps its place: {}",
        text(&pages[0])
    );
    assert!(
        !text(&pages[0]).contains("TAILWORD"),
        "the note that does not fit is split, not carried whole: {}",
        text(&pages[0])
    );
    assert!(
        text(&pages[0]).contains("NoteTwo"),
        "the head of the note that starts here stays: {}",
        text(&pages[0])
    );
    assert!(
        text(&pages[1]).contains("TAILWORD"),
        "the tail of the note opens the next page's area: {}",
        text(&pages[1])
    );
    assert!(
        !text(&pages[1]).contains("NoteOne"),
        "the note that fit does not travel: {}",
        text(&pages[1])
    );
}

/// A note taller than the page's note area continues over as many pages
/// as it needs: every character of it reaches the PDF (Word, #370).
#[test]
fn a_note_taller_than_the_note_area_spans_pages_and_loses_no_text() {
    let long = format!("NoteBig {}ENDWORD", "filler ".repeat(300));
    let pages = laid_with(&body_refs(1, &["1"]), &notes_part(&[("1", &long)]));
    assert!(pages.len() >= 3, "the note spans pages: {}", pages.len());
    let all = all_text(&pages);
    assert!(all.contains("NoteBig"), "the head of the note is laid");
    assert!(all.contains("ENDWORD"), "the tail of the note is laid");
    assert_eq!(
        all.matches("filler").count(),
        300,
        "every word of the note reaches the PDF"
    );
}

/// The continuation separator is a rule as wide as the column, where
/// the ordinary separator is 144pt (Word, #370).
#[test]
fn the_continuation_separator_is_as_wide_as_the_column() {
    let long = format!("NoteTwo {} TAILWORD", "alpha bravo charlie ".repeat(12));
    let pages = laid_with(
        &body_refs(7, &["1", "2"]),
        &notes_part(&[("1", "NoteOne"), ("2", &long)]),
    );
    assert_eq!(pages.len(), 2);
    let first = rules(&pages[0]);
    assert!(
        first.iter().any(|w| (w - 144.0).abs() < 0.01),
        "the ordinary separator keeps its 144pt rule: {first:?}"
    );
    let second = rules(&pages[1]);
    // The column: the page is 300pt wide with a 20pt margin each side.
    assert!(
        second.iter().any(|w| (w - 260.0).abs() < 0.01),
        "the continuation separator is as wide as the column: {second:?}"
    );
}

/// A body of `fill` filler lines, then one line per reference: the
/// first carries `first`, the second `second`.
fn body_two_refs(fill: usize, first: &str, second: &str) -> String {
    let mut s = String::new();
    for i in 0..fill {
        s.push_str(&para(&format!("Fill{i}")));
    }
    s.push_str(&format!(
        r#"<w:p><w:pPr>{LINE}</w:pPr><w:r><w:t xml:space="preserve">RefA</w:t></w:r><w:r><w:footnoteReference w:id="{first}"/></w:r></w:p>"#
    ));
    s.push_str(&format!(
        r#"<w:p><w:pPr>{LINE}</w:pPr><w:r><w:t xml:space="preserve">RefB</w:t></w:r><w:r><w:footnoteReference w:id="{second}"/></w:r></w:p>"#
    ));
    s.push_str(&sect());
    s
}

/// A note of one paragraph.
fn note_one(id: &str, text: &str) -> String {
    format!(
        r#"<w:footnote w:id="{id}"><w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:footnote>"#
    )
}

/// A note of two paragraphs: the first holds `head`, the second starts
/// `before` twips down and holds `tail`.
fn note_two_paras(id: &str, head: &str, before: u32, tail: &str) -> String {
    format!(
        r#"<w:footnote w:id="{id}"><w:p><w:r><w:t xml:space="preserve">{head}</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="{before}"/></w:pPr><w:r><w:t xml:space="preserve">{tail}</w:t></w:r></w:p></w:footnote>"#
    )
}

/// A note of one paragraph that starts `before` twips down.
fn note_before(id: &str, before: u32, text: &str) -> String {
    format!(
        r#"<w:footnote w:id="{id}"><w:p><w:pPr><w:spacing w:before="{before}"/></w:pPr><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p></w:footnote>"#
    )
}
/// A note of one paragraph per text: the first starts `before` twips
/// down, and every paragraph holds a single line.
fn note_paras(id: &str, before: u32, texts: &[&str]) -> String {
    let mut s = format!(r#"<w:footnote w:id="{id}">"#);
    for (i, text) in texts.iter().enumerate() {
        let spacing = if i == 0 {
            format!(r#"<w:pPr><w:spacing w:before="{before}"/></w:pPr>"#)
        } else {
            String::new()
        };
        s.push_str(&format!(
            r#"<w:p>{spacing}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#
        ));
    }
    s.push_str("</w:footnote>");
    s
}
/// The notes part: the given notes, in order.
fn notes_of(parts: &[String]) -> String {
    let mut s = format!(r#"<w:footnotes xmlns:w="{uri}">"#, uri = W::URI);
    for p in parts {
        s.push_str(p);
    }
    s.push_str("</w:footnotes>");
    s
}

/// The page's text lines that lie above the page's body top. The
/// body runs from 10pt to 240pt, so the note area may grow up to
/// 240pt and no note may be painted above it: a note that reaches
/// past it reaches into the body (Word, #370).
fn above_body_top(page: &Page) -> Vec<String> {
    lines(page)
        .into_iter()
        .filter(|(_, y)| *y > 240.0)
        .map(|(l, _)| l)
        .collect()
}

/// The page the text is painted on, and the line's height above the
/// foot of the page.
fn page_of(pages: &[Page], needle: &str) -> (usize, f32) {
    for (i, p) in pages.iter().enumerate() {
        if text(p).contains(needle) {
            return (i, y_of(p, needle));
        }
    }
    panic!("{needle} is on no page")
}

/// Two notes carried to a fresh page: the first is taller than the
/// page's note area, so its head opens the area and its tail goes on
/// to the page after. The second does not fit there either, so it
/// waits for that page too and follows the first note's tail (Word,
/// #370). It is never pushed whole onto the fresh page, whose note
/// area it would reach past.
#[test]
fn a_carried_note_that_does_not_fit_the_note_area_waits_for_the_next_page() {
    let tall = format!("{} ENDWORD", "alpha bravo charlie ".repeat(48));
    let notes = notes_of(&[
        note_two_paras("1", "NoteOneHead", 800, &tall),
        note_one(
            "2",
            &format!("NoteTwo {}", "charlie alpha bravo ".repeat(6)),
        ),
    ]);
    // Nine filler lines and the referencing line: the line has no room
    // under it for either note, so both are carried whole.
    let pages = laid_with(&body_refs(9, &["1", "2"]), &notes);
    assert!(
        pages.len() >= 3,
        "the notes span three pages: {}",
        pages.len()
    );
    assert!(
        text(&pages[1]).contains("NoteOneHead"),
        "the first note opens the fresh page's note area: {}",
        text(&pages[1])
    );
    assert!(
        !text(&pages[1]).contains("NoteTwo"),
        "the note that does not fit waits for the page after: {}",
        text(&pages[1])
    );
    // The order: the first note's tail, then the second note.
    let (tail_page, tail_y) = page_of(&pages, "ENDWORD");
    let (two_page, two_y) = page_of(&pages, "NoteTwo");
    assert!(
        tail_page <= two_page,
        "the tail of the first note comes before the second note: {tail_page} and {two_page}"
    );
    if tail_page == two_page {
        assert!(
            tail_y > two_y,
            "the tail of the first note is laid above the second note: {tail_y} and {two_y}"
        );
    }
    // No note reaches past the note area's top.
    for (i, p) in pages.iter().enumerate() {
        assert!(
            above_body_top(p).is_empty(),
            "page {} paints text above the note area's top: {:?}",
            i + 1,
            above_body_top(p)
        );
    }
}

/// A note that starts under its reference and does not fit is split:
/// its head stays and its tail goes on to the next page. A note after
/// it on the same line is carried with the tail, so the page keeps the
/// notes in document order (Word, #370).
#[test]
fn a_note_after_a_split_note_is_carried_with_its_tail() {
    let tall = format!("TAILWORD {}", "alpha bravo charlie ".repeat(20));
    let notes = notes_of(&[
        note_two_paras("1", "NoteOneHead", 800, &tall),
        note_one("2", "NoteTwo"),
    ]);
    // The referencing line has room for the head of the first note and
    // for the second note, but not for the first note whole.
    let pages = laid_with(&body_refs(7, &["1", "2"]), &notes);
    assert!(pages.len() >= 2, "{} pages", pages.len());
    assert!(
        text(&pages[0]).contains("NoteOneHead"),
        "the head of the first note stays under its reference: {}",
        text(&pages[0])
    );
    assert!(
        !text(&pages[0]).contains("NoteTwo"),
        "the note after the split one is carried with its tail: {}",
        text(&pages[0])
    );
    // The order: the tail of the first note, then the second note.
    let (tail_page, tail_y) = page_of(&pages, "TAILWORD");
    let (two_page, two_y) = page_of(&pages, "NoteTwo");
    assert!(
        tail_page <= two_page,
        "the tail of the first note comes before the second note: {tail_page} and {two_page}"
    );
    if tail_page == two_page {
        assert!(
            tail_y > two_y,
            "the tail of the first note is laid above the second note: {tail_y} and {two_y}"
        );
    }
    for (i, p) in pages.iter().enumerate() {
        assert!(
            above_body_top(p).is_empty(),
            "page {} paints text above the note area's top: {:?}",
            i + 1,
            above_body_top(p)
        );
    }
}

/// A note that cannot start under its reference is carried whole to
/// the next page. A note after it on the same page waits for that page
/// too, so the notes are painted in document order (Word, #370).
#[test]
fn a_note_after_a_carried_note_is_carried_with_it() {
    let notes = notes_of(&[note_before("1", 1200, "NoteOne"), note_one("2", "NoteTwo")]);
    // The first referencing line has no room for the first note under
    // it; the second has room for the second note.
    let pages = laid_with(&body_two_refs(7, "1", "2"), &notes);
    assert!(pages.len() >= 2, "{} pages", pages.len());
    assert!(
        !text(&pages[0]).contains("NoteTwo"),
        "the note after the carried one waits for the next page: {}",
        text(&pages[0])
    );
    assert!(
        text(&pages[1]).contains("NoteOne"),
        "the carried note opens the next page's note area: {}",
        text(&pages[1])
    );
    assert!(
        text(&pages[1]).contains("NoteTwo"),
        "the note after it follows it there: {}",
        text(&pages[1])
    );
    assert!(
        y_of(&pages[1], "NoteOne") > y_of(&pages[1], "NoteTwo"),
        "the carried note is laid first: {} and {}",
        y_of(&pages[1], "NoteOne"),
        y_of(&pages[1], "NoteTwo")
    );
    for (i, p) in pages.iter().enumerate() {
        assert!(
            above_body_top(p).is_empty(),
            "page {} paints text above the note area's top: {:?}",
            i + 1,
            above_body_top(p)
        );
    }
}

/// Two notes carried to a fresh page: the first fits its note area
/// whole, the second does not fit at all. The second waits for the page
/// after, where it follows the first note: it is never pushed whole onto
/// the fresh page, whose note area it would reach past (Word, #370).
#[test]
fn a_carried_note_that_does_not_fit_at_all_waits_for_the_next_page() {
    // The first note is seven paragraphs tall and fills the fresh
    // page's note area; the second one does not fit under it.
    let first: Vec<String> = (0..7).map(|i| format!("NoteOne line {i}")).collect();
    let first: Vec<&str> = first.iter().map(|s| s.as_str()).collect();
    let notes = notes_of(&[
        note_paras("1", 400, &first),
        note_paras("2", 0, &["NoteTwo", "NoteTwo line 2", "NoteTwo line 3"]),
    ]);
    // Ten filler lines and the referencing line: the line has no room
    // under it for either note, so both are carried whole.
    let pages = laid_with(&body_refs(10, &["1", "2"]), &notes);
    assert!(
        pages.len() >= 3,
        "the notes span three pages: {}",
        pages.len()
    );
    assert!(
        text(&pages[1]).contains("NoteOne"),
        "the first note opens the fresh page's note area: {}",
        text(&pages[1])
    );
    assert!(
        !text(&pages[1]).contains("NoteTwo"),
        "the note that does not fit waits for the page after: {}",
        text(&pages[1])
    );
    assert!(
        text(&pages[2]).contains("NoteTwo"),
        "the note that does not fit opens the area of the page after: {}",
        text(&pages[2])
    );
    for (i, p) in pages.iter().enumerate() {
        assert!(
            above_body_top(p).is_empty(),
            "page {} paints text above the note area's top: {:?}",
            i + 1,
            above_body_top(p)
        );
    }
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

#[test]
fn an_id_less_continuation_separator_keeps_its_own_paragraphs() {
    // Review of #376: a separator note without a w:id is read as the
    // part's separator; a continuation separator without one is read the
    // same way, not dropped for Word's default rule.
    let xml = format!(
        r#"<w:footnotes xmlns:w="{uri}"><w:footnote w:type="separator"><w:p><w:r><w:t>SepMark</w:t></w:r></w:p></w:footnote><w:footnote w:type="continuationSeparator"><w:p><w:r><w:t>ContMark</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
        uri = W::URI
    );
    let parts = load_footnote_parts(&package(&xml), "word/document.xml", &sheet());
    let text = |paras: &[FootnotePara]| -> String {
        paras
            .iter()
            .flat_map(|p| p.runs.iter())
            .map(|r| r.text.as_str())
            .collect()
    };
    assert_eq!(text(&parts.separator), "SepMark");
    assert_eq!(text(&parts.continuation), "ContMark");
    assert!(parts.notes.is_empty());
}
