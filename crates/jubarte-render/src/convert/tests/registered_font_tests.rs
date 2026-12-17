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
    let _registry = crate::registered::test_lock();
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
    let _registry = crate::registered::test_lock();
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
    let _registry = crate::registered::test_lock();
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
    let _registry = crate::registered::test_lock();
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

#[test]
fn a_registered_face_replaces_the_embedded_stand_in_of_a_catalogue_family() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        // The pack's Noto face, cut down, standing in for Cambria.
        let program = fixture_font("NotoSansJP-Regular-subset.ttf");
        crate::registered::register_font("Cambria", false, false, program).expect("register");
        // The slot is loaded once for the process, so the test injects a
        // catalogue of its own.
        font::with_slot_loader(font::load_slot, || {
            let docx = docx_with_family("Cambria");
            let out =
                super::docx_to_pdf_report(&docx, super::PdfOptions::default()).expect("convert");
            let pdf = String::from_utf8_lossy(&out.pdf);
            assert!(
                pdf.contains("NotoSansJP"),
                "the PDF embeds the registered program, not the embedded stand-in"
            );
            let row = out
                .font_report
                .iter()
                .find(|e| e.requested == "Cambria")
                .unwrap_or_else(|| panic!("Cambria is in the report: {:?}", out.font_report));
            assert!(
                row.physical.contains("NotoSansJP"),
                "the report names the registered program: {row:?}"
            );
        });
        crate::registered::clear_registered_fonts();
    });
}

/// Whether a conversion of a Cambria run embeds the registered Noto
/// program.
fn cambria_draws_noto() -> bool {
    let docx = docx_with_family("Cambria");
    let out = super::docx_to_pdf_report(&docx, super::PdfOptions::default()).expect("convert");
    String::from_utf8_lossy(&out.pdf).contains("NotoSansJP")
}

#[test]
fn a_cleared_registry_gives_a_catalogue_slot_back_to_its_own_source() {
    let _registry = crate::registered::test_lock();
    // Review of #441: the catalogue kept the registered program for the
    // process, so a conversion after clear_registered_fonts still drew it.
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        font::with_slot_loader(font::load_slot, || {
            let program = fixture_font("NotoSansJP-Regular-subset.ttf");
            crate::registered::register_font("Cambria", false, false, program).expect("register");
            assert!(cambria_draws_noto(), "the registered program draws Cambria");
            crate::registered::clear_registered_fonts();
            assert!(
                !cambria_draws_noto(),
                "after the registry is cleared Cambria is drawn as before"
            );
        });
    });
}

#[test]
fn a_face_registered_after_the_slot_settled_takes_the_slot() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        font::with_slot_loader(font::load_slot, || {
            let _ = cambria_draws_noto();
            let program = fixture_font("NotoSansJP-Regular-subset.ttf");
            crate::registered::register_font("Cambria", false, false, program).expect("register");
            assert!(
                cambria_draws_noto(),
                "a face registered after a conversion answers the next one"
            );
        });
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn a_registered_program_in_a_catalogue_slot_is_reported_registered() {
    let _registry = crate::registered::test_lock();
    // Review of #441: a registered program the catalogue slot holds was
    // reported `open_fallback`, the catalogue's own step.
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        font::with_slot_loader(font::load_slot, || {
            let program = fixture_font("NotoSansJP-Regular-subset.ttf");
            crate::registered::register_font("Cambria", false, false, program).expect("register");
            let fonts = Fonts::new();
            let table = super::font_table::FontTable::default();
            let (face, entry) = fonts.classify_in("Cambria", false, false, &table);
            assert!(matches!(face, FaceRef::Catalogue(_)), "{face:?}");
            assert!(entry.physical.contains("NotoSansJP"), "{entry:?}");
            assert_eq!(entry.step, FontStep::Registered, "{entry:?}");
            crate::registered::clear_registered_fonts();
            let (_, entry) = fonts.classify_in("Cambria", false, false, &table);
            assert_ne!(entry.step, FontStep::Registered, "{entry:?}");
        });
    });
}

#[test]
fn a_registered_catalogue_family_is_measured_with_the_familys_own_advances() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        // Liberation Serif is no twin of Cambria: its A is wider than
        // Cambria's, so the two measures tell each other apart.
        crate::registered::register_font(
            "Cambria",
            false,
            false,
            liberation("LiberationSerif-Regular.ttf"),
        )
        .expect("register");
        let face = font::registered_program(FaceId::CambriaRegular)
            .expect("the registered Cambria fills the slot");
        let table =
            super::font_widths::advances("Cambria", false, false).expect("Cambria's advances");
        let advance = table
            .iter()
            .find(|(code, _)| *code == u16::from(b'A'))
            .map(|(_, advance)| *advance)
            .expect("Cambria's A");
        let expected = f32::from(advance) * 11.0 / 1000.0;
        let width = face.width_pt("A", 11.0);
        assert!(
            (width - expected).abs() < 0.05,
            "the run measures on Cambria's advances: {width} pt, expected {expected} pt"
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn a_registered_face_fills_a_catalogue_slot_when_no_file_exists() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "Cambria",
            false,
            false,
            liberation("LiberationSerif-Regular.ttf"),
        )
        .expect("register");
        // Without a file of its own the registered face answers.
        assert!(font::registered_program(FaceId::CambriaRegular).is_some());
        crate::registered::clear_registered_fonts();
    });
}

/// #441 review (CodeRabbit): the disk keeps priority. A machine whose
/// folders hold Cambria keeps the slot from the registered face; the same
/// registration fills it where no file does.
#[test]
fn a_file_on_this_machine_keeps_a_catalogue_slot_from_a_registered_face() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "Cambria",
            false,
            false,
            liberation("LiberationSerif-Regular.ttf"),
        )
        .expect("register");
        let asked = std::cell::RefCell::new(Vec::new());
        let on_disk = |family: &str| {
            asked.borrow_mut().push(family.to_string());
            true
        };
        assert!(
            font::registered_program_in(FaceId::CambriaRegular, &on_disk).is_none(),
            "a file on this machine keeps the slot"
        );
        assert_eq!(
            asked.borrow().as_slice(),
            ["Cambria"],
            "the disk is asked for the family"
        );
        assert!(
            font::registered_program_in(FaceId::CambriaRegular, &|_| false)
                .is_some_and(|face| face.is_registered()),
            "with no file the registered face takes the slot"
        );
        crate::registered::clear_registered_fonts();
    });
}
/// The pack's manifest: every file it names is one the lock builds,
/// and every family has one entry per style.
///
/// The pack's font programs are a build output, so this test does not
/// read them: it reads the lock that says what the build writes. That
/// a file of the pack is a font program is the build's own test
/// (`jubarte-wasm/jubarte-fonts/test_build_fonts.py`), which runs where
/// the pack is built.
#[test]
fn the_pack_manifest_names_fonts_that_exist_and_are_unique() {
    let dir = format!(
        "{}/../../jubarte-wasm/jubarte-fonts",
        env!("CARGO_MANIFEST_DIR")
    );
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{dir}/manifest.json")).expect("the manifest"),
    )
    .expect("the manifest is JSON");
    let fonts = manifest["fonts"]
        .as_array()
        .expect("the manifest lists fonts");
    assert!(!fonts.is_empty(), "the manifest lists fonts");
    let lock: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{dir}/fonts.lock.json")).expect("the lock"),
    )
    .expect("the lock is JSON");
    let outputs: std::collections::HashSet<&str> = lock["outputs"]
        .as_array()
        .expect("the lock lists outputs")
        .iter()
        .filter_map(|entry| entry["file"].as_str())
        .collect();
    assert!(!outputs.is_empty(), "the lock lists outputs");
    let mut seen = std::collections::HashSet::new();
    for entry in fonts {
        let family = entry["family"].as_str().expect("a family name");
        let bold = entry["bold"].as_bool().expect("a bold flag");
        let italic = entry["italic"].as_bool().expect("an italic flag");
        let file = entry["file"].as_str().expect("a file name");
        assert!(
            seen.insert((family.to_lowercase(), bold, italic)),
            "the family {family} has one entry per style"
        );
        assert!(
            outputs.contains(file),
            "the manifest names {file}, which the lock does not build"
        );
    }
}

/// A registered program that stands in for another family takes that
/// family's line, not its own (#436): Word lays MS Mincho out with MS
/// Mincho's line, and a Noto Serif JP in its place has Noto's own.
#[test]
fn a_registered_stand_in_for_ms_mincho_measures_with_ms_mincho_s_line() {
    let _registry = crate::registered::test_lock();
    font::with_scope(font::FontScope::HERMETIC, || {
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "MS Mincho",
            false,
            false,
            fixture_font("NotoSerifJP-Regular-subset.ttf"),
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
        // Word gives an East Asian face a line 1.3 times its hhea box: MS
        // Mincho's box is one em, so its line is 1.3 em. Noto Serif JP's own
        // hhea line is 1.437 em, and it is the program's, not the family's.
        let line = face.single_line_pt(11.0);
        assert!(
            (line - 14.3).abs() < 0.05,
            "the registered face measures on MS Mincho's line: {line} pt"
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn bytes_that_are_not_a_font_are_refused() {
    let _registry = crate::registered::test_lock();
    crate::registered::clear_registered_fonts();
    let err = crate::registered::register_font("Lato", false, false, vec![0, 1, 2, 3])
        .expect_err("garbage is not a font");
    assert!(err.contains("font"), "{err}");
    assert_eq!(crate::registered::registered_font_count(), 0);
}

#[test]
fn a_cff_program_is_refused_at_registration() {
    // Review of #441: a CFF-outlined program parses, but a conversion
    // drops it (PDF FontFile2 carries TrueType outlines only), so the
    // family fell back without a word. The caller hears it instead.
    let _registry = crate::registered::test_lock();
    crate::registered::clear_registered_fonts();
    let cff = include_bytes!("../../../../../tests/fixtures/fonts/STIXTwoMath.otf").to_vec();
    assert!(
        ttf_parser::Face::parse(&cff, 0).is_ok(),
        "the CFF program parses"
    );
    let err = crate::registered::register_font("STIX Two Math", false, false, cff)
        .expect_err("a CFF program is refused");
    assert!(err.contains("TrueType"), "{err}");
    assert_eq!(crate::registered::registered_font_count(), 0);
}

#[test]
fn the_registry_counts_and_clears_its_faces() {
    let _registry = crate::registered::test_lock();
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
