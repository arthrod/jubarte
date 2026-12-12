// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A runtime font source (#436): a program a caller registers under the
//! Word family name it stands in for. The renderer consults it where it
//! consults an installed face, and the font report says where the face
//! came from.

use super::*;
use std::io::{Cursor, Write};

/// The program the tests register: the repository's own Liberation faces.
fn liberation(file: &str) -> Vec<u8> {
    let path = format!("{}/assets/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("the repository's {file}: {e}"))
}

/// A package with one run in `family`.
fn docx_with_family(family: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("[Content_Types].xml", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        )
        .unwrap();
        z.start_file("_rels/.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdM" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/document.xml", opt).unwrap();
        let doc = format!(
            r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}"/></w:rPr><w:t>HELLO</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#
        );
        z.write_all(doc.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    buf
}

/// The report row of `family` in a conversion of a one-run package.
fn report_row(docx: &[u8], family: &str) -> FontReportEntry {
    let out = super::docx_to_pdf_report(docx, super::PdfOptions::default()).expect("convert");
    out.font_report
        .iter()
        .find(|e| e.requested == family)
        .unwrap_or_else(|| panic!("{family} is in the report: {:?}", out.font_report))
        .clone()
}

#[test]
fn a_registered_face_answers_for_a_family_no_file_has() {
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "Lato",
            false,
            false,
            liberation("LiberationSans-Regular.ttf"),
        )
        .expect("register");
        let docx = docx_with_family("Lato");
        let row = report_row(&docx, "Lato");
        assert_eq!(row.step, FontStep::Registered, "{row:?}");
        assert!(
            row.physical.contains("LiberationSans"),
            "the physical face is the registered program: {row:?}"
        );
        let out = super::docx_to_pdf_report(&docx, super::PdfOptions::default()).expect("convert");
        let pdf = String::from_utf8_lossy(&out.pdf);
        assert!(
            pdf.contains("/LiberationSans"),
            "the PDF embeds the registered program"
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn without_a_registered_face_the_family_is_drawn_as_it_was() {
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        let docx = docx_with_family("Lato");
        let row = report_row(&docx, "Lato");
        assert_ne!(row.step, FontStep::Registered, "{row:?}");
        let out = super::docx_to_pdf_report(&docx, super::PdfOptions::default()).expect("convert");
        let pdf = String::from_utf8_lossy(&out.pdf);
        assert!(
            !pdf.contains("/LiberationSans"),
            "the PDF holds no registered program"
        );
    });
}

#[test]
fn a_registered_face_is_the_east_asian_fallback_when_no_file_has_one() {
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "MS Mincho",
            false,
            false,
            liberation("LiberationMono-Regular.ttf"),
        )
        .expect("register");
        let mut embedded = font::EmbeddedFonts::new();
        font::add_cjk_fallbacks(&mut embedded);
        let fonts = Fonts::for_document(Box::leak(Box::new(embedded)));
        let fallback = fonts
            .cjk_glyph_fallback(false, Some("Calibri"))
            .expect("the East Asian fallback");
        let face = fonts.get(fallback);
        assert!(
            face.pdf_name().contains("LiberationMono"),
            "the registered MS Mincho answers the East Asian fallback: {}",
            face.pdf_name()
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn a_registered_face_measures_with_the_advances_of_the_family_it_stands_in_for() {
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "MS Mincho",
            false,
            false,
            liberation("LiberationSans-Regular.ttf"),
        )
        .expect("register");
        let mut embedded = font::EmbeddedFonts::new();
        let table = super::font_table::FontTable::default();
        font::add_installed_faces(
            &mut embedded,
            &table,
            &["MS Mincho".to_string()],
            &["MS Mincho".to_string()],
            false,
        );
        let fonts = Fonts::for_document(Box::leak(Box::new(embedded)));
        let face = fonts.get(fonts.resolve("MS Mincho", false, false));
        // MS Mincho sets an A half an em wide (font_widths' own-family
        // advances); Liberation Sans sets it wider.
        let width = face.width_pt("A", 11.0);
        assert!(
            (width - 5.5).abs() < 0.1,
            "the registered face measures on the family's own advances: {width} pt"
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn bytes_that_are_not_a_font_are_refused() {
    crate::registered::clear_registered_fonts();
    let err = crate::registered::register_font("Lato", false, false, vec![0, 1, 2, 3])
        .expect_err("garbage is not a font");
    assert!(err.contains("font"), "{err}");
    assert_eq!(crate::registered::registered_font_count(), 0);
}

#[test]
fn the_registry_counts_and_clears_its_faces() {
    crate::registered::clear_registered_fonts();
    crate::registered::register_font(
        "Lato",
        false,
        false,
        liberation("LiberationSans-Regular.ttf"),
    )
    .expect("register");
    crate::registered::register_font("Lato", true, false, liberation("LiberationSans-Bold.ttf"))
        .expect("register");
    assert_eq!(crate::registered::registered_font_count(), 2);
    crate::registered::clear_registered_fonts();
    assert_eq!(crate::registered::registered_font_count(), 0);
}
