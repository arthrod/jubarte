// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! An East Asian paragraph with an `atLeast` line on a document grid
//! (#438).
//!
//! Word lays a table cell's `atLeast` line on the section's line grid: a
//! line whose height is under the grid takes one grid line (18pt on an
//! 18pt grid), where a line over it takes as many as it needs. The
//! family the paragraph names decides the height, so a stand-in program
//! that keeps its own line can push the line over the grid and double
//! it: Word's 18pt became 36pt.
//!
//! The family here is ＭＳ ゴシック, whose name Word spells with
//! full-width Latin, and whose line is 1.3 times its own hhea box (one
//! em): 13.65pt at 10.5pt, under the grid.

use super::*;
use std::io::{Cursor, Write};

/// The font the tests register: the cut-down Noto face that sits
/// beside this file, cut out of the npm font pack by
/// `fixtures/make_fixtures.py`.
fn fixture_font(file: &str) -> Vec<u8> {
    let path = format!(
        "{}/src/convert/tests/fixtures/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|e| panic!("the fixture font {file}: {e}"))
}

/// A package whose table cell holds two `atLeast` paragraphs in
/// `family`, on a section with an 18pt line grid.
fn docx_with_at_least_cell(family: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("[Content_Types].xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>"#,
        )
        .unwrap();
        z.start_file("_rels/.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdM" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/_rels/document.xml.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rIdC" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/styles.xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="21"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults></w:styles>"#,
        )
        .unwrap();
        // The cell's lines step on the section's grid, as they do in Word
        // with `w:adjustLineHeightInTable`.
        z.start_file("word/settings.xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat><w:adjustLineHeightInTable/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#,
        )
        .unwrap();
        z.start_file("word/fontTable.xml", opt).unwrap();
        z.write_all(
            format!(
                r#"<?xml version="1.0"?><w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="{family}"><w:altName w:val="MS Gothic"/><w:charset w:val="80"/><w:family w:val="modern"/><w:pitch w:val="fixed"/></w:font></w:fonts>"#
            )
            .as_bytes(),
        )
        .unwrap();
        z.start_file("word/document.xml", opt).unwrap();
        let doc = format!(
            r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="9070"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9070" w:type="dxa"/></w:tcPr><w:p><w:pPr><w:spacing w:line="274" w:lineRule="atLeast"/><w:jc w:val="left"/><w:textAlignment w:val="baseline"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{family}" w:eastAsia="{family}" w:hAnsi="{family}"/></w:rPr><w:t>AAAA</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:line="274" w:lineRule="atLeast"/><w:jc w:val="left"/><w:textAlignment w:val="baseline"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{family}" w:eastAsia="{family}" w:hAnsi="{family}"/></w:rPr><w:t>BBBB</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="567" w:right="1701" w:bottom="567" w:left="1701"/><w:docGrid w:type="lines" w:linePitch="360"/></w:sectPr></w:body></w:document>"#
        );
        z.write_all(doc.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    buf
}

/// A package whose table cell holds a paragraph of spaces and a word
/// in `family`: Word balances the spaces of a run on the eastAsia
/// face's average character width, so a line of them keeps the family's
/// width and does not wrap.
fn docx_with_balanced_spaces(family: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("[Content_Types].xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>"#,
        )
        .unwrap();
        z.start_file("_rels/.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdM" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/_rels/document.xml.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rIdC" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/styles.xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="21"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults></w:styles>"#,
        )
        .unwrap();
        z.start_file("word/settings.xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:compat><w:balanceSingleByteDoubleByteWidth/><w:useFELayout/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#,
        )
        .unwrap();
        z.start_file("word/fontTable.xml", opt).unwrap();
        z.write_all(
            format!(
                r#"<?xml version="1.0"?><w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="{family}"><w:altName w:val="MS Gothic"/><w:charset w:val="80"/><w:family w:val="modern"/><w:pitch w:val="fixed"/></w:font></w:fonts>"#
            )
            .as_bytes(),
        )
        .unwrap();
        z.start_file("word/document.xml", opt).unwrap();
        let spaces = " ".repeat(60);
        let doc = format!(
            r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="9070"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9070" w:type="dxa"/></w:tcPr><w:p><w:r><w:rPr><w:rFonts w:ascii="{family}" w:eastAsia="{family}" w:hAnsi="{family}"/></w:rPr><w:t xml:space="preserve">{spaces}WORD</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="567" w:right="1701" w:bottom="567" w:left="1701"/></w:sectPr></w:body></w:document>"#
        );
        z.write_all(doc.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    buf
}

/// The baselines the page carries, top to bottom.
fn painted_baselines(docx: &[u8]) -> Vec<f32> {
    let mut out = super::with_pages(docx, |_fonts, pages| {
        let mut out: Vec<f32> = Vec::new();
        for page in pages {
            for op in &page.ops {
                if let super::pdf::Op::Text { y, .. } = op {
                    out.push(*y);
                }
            }
        }
        out
    })
    .expect("the package converts");
    out.sort_by(|a, b| b.partial_cmp(a).unwrap());
    out.dedup();
    out
}

/// The step between the cell's two lines.
fn cell_step(docx: &[u8]) -> f32 {
    let baselines = painted_baselines(docx);
    assert_eq!(baselines.len(), 2, "the cell's two lines: {baselines:?}");
    baselines[0] - baselines[1]
}

/// The family Word spells with full-width Latin, whose line the engine
/// knows: 1.3 times its hhea box (one em), so 13.65pt at 10.5pt.
const FAMILY: &str = "ＭＳ ゴシック";

/// Word lays an `atLeast` line of an East Asian family on the document
/// grid: the line is under the grid, so it takes one grid line (18pt),
/// where a line over the grid takes two (36pt).
#[test]
fn an_at_least_line_in_an_east_asian_family_steps_one_grid_line() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            FAMILY,
            false,
            false,
            fixture_font("NotoSansJP-Regular-subset.ttf"),
        )
        .expect("register");
        let docx = docx_with_at_least_cell(FAMILY);
        let step = cell_step(&docx);
        assert!(
            (step - 18.0).abs() < 0.5,
            "the cell's lines step Word's 18pt grid line, not {step} pt"
        );
        crate::registered::clear_registered_fonts();
    });
}

/// The stand-in program is laid out with the family's metrics, not
/// with its own: MS Gothic's average character width is half an em (it
/// is monospaced), where Noto Sans JP's own is 0.9819 em. Word balances
/// the spaces of a run on it, so a line of them keeps the family's width
/// and does not wrap.
#[test]
fn a_registered_stand_in_balances_its_spaces_on_the_familys_average() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            FAMILY,
            false,
            false,
            fixture_font("NotoSansJP-Regular-subset.ttf"),
        )
        .expect("register");
        let docx = docx_with_balanced_spaces(FAMILY);
        super::with_pages(&docx, |fonts, _pages| {
            let face = fonts.resolve(FAMILY, false, false);
            let average = fonts.get(face).avg_char_width;
            assert!(
                (average - 0.5).abs() < 0.001,
                "the stand-in balances on the family's average: {average} em"
            );
        })
        .expect("the package converts");
        let lines = painted_baselines(&docx);
        assert_eq!(
            lines.len(),
            1,
            "the line of spaces and its word stay on one line: {lines:?}"
        );
        crate::registered::clear_registered_fonts();
    });
}

/// The stand-in program is laid out with the family's line, not with its
/// own: MS Gothic's line is 1.3 times its hhea box (one em), so 13.65pt
/// at 10.5pt, where Noto Sans JP's own East Asian line is 1.8824 em.
#[test]
fn a_registered_stand_in_measures_with_the_familys_own_line() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            FAMILY,
            false,
            false,
            fixture_font("NotoSansJP-Regular-subset.ttf"),
        )
        .expect("register");
        let docx = docx_with_at_least_cell(FAMILY);
        super::with_pages(&docx, |fonts, _pages| {
            let face = fonts.resolve(FAMILY, false, false);
            let line = fonts.get(face).single_line_pt(10.5);
            assert!(
                (line - 13.65).abs() < 0.05,
                "the stand-in measures on the family's line: {line} pt"
            );
        })
        .expect("the package converts");
        crate::registered::clear_registered_fonts();
    });
}
