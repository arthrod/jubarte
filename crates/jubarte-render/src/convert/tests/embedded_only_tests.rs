// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Layout with the embedded faces and none from the machine: the npm
//! package's font supply (`jubarte-wasm` in Node and in a browser), whatever
//! this build embeds and whatever this machine has installed. A rule that
//! reads the machine's fonts lays the same document out differently there.

use super::*;

/// The package's font supply for the scope of `f`: every catalogue slot is
/// its embedded face, and no folder of the machine is read.
fn embedded_fonts_only<T>(f: impl FnOnce() -> T) -> T {
    font::with_scope(font::FontScope::HERMETIC, || {
        font::with_slot_loader(|id| Some(Face::bundled(id)), f)
    })
}

/// A package of `parts` (name, XML), the minimum a conversion opens.
fn package(parts: &[(&str, &str)]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut buf = Vec::new();
    {
        let mut z = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opt = zip::write::SimpleFileOptions::default();
        for (name, xml) in parts {
            z.start_file(*name, opt).unwrap();
            z.write_all(xml.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    buf
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// The document typesetting packages carry: Calibri 11 pt by default, a
/// Normal style in `family` at `half_points`, single spaced, no space after.
fn normal_style_docx(body: &str, family: &str, half_points: u16) -> Vec<u8> {
    package(&[
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        ),
        (
            "word/document.xml",
            &format!(
                r#"<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/styles.xml",
            &format!(
                r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/><w:sz w:val="{half_points}"/><w:szCs w:val="{half_points}"/></w:rPr></w:style></w:styles>"#
            ),
        ),
    ])
}

/// The distinct baselines of a document's first page that carry ink, top
/// first (an empty paragraph paints its strut's space, which is none).
fn first_page_baselines(docx: &[u8]) -> Vec<f32> {
    with_layout(docx, |_, pages, _| {
        let mut ys: Vec<f32> = Vec::new();
        for op in &pages[0].ops {
            if let Op::Text { y, text, .. } = op
                && !text.trim().is_empty()
                && ys.iter().all(|seen| (seen - y).abs() > 0.05)
            {
                ys.push(*y);
            }
        }
        ys.sort_by(|a, b| b.total_cmp(a));
        ys
    })
    .expect("the document lays out")
}

#[test]
fn an_empty_paragraph_is_its_own_fonts_line_with_the_embedded_faces_alone() {
    // #345, panel member 9: Word gives a bare <w:p/> in Times New Roman 10 pt
    // an 11.51 pt line. The strut run that sizes it must not depend on the
    // machine having the font: the package embeds Liberation Serif, which
    // has the same line (2355/2048 em).
    let body = "<w:p><w:r><w:t>First line</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Second line</w:t></w:r></w:p>";
    let docx = normal_style_docx(body, "Times New Roman", 20);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 2, "two text lines: {ys:?}");
    let gap = ys[0] - ys[1];
    assert!(
        (gap - 23.0).abs() < 0.02,
        "a text line and an empty line of Times New Roman 10 pt are 23.00 pt; got {gap} (ys {ys:?})"
    );
}

/// Three text lines with a bare `<w:p/>` between the second and the third.
const BARE_PARAGRAPH_BODY: &str = "<w:p><w:r><w:t>First line</w:t></w:r></w:p><w:p><w:r><w:t>Second line</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Fourth line</w:t></w:r></w:p>";

/// The text pitch, and what the bare paragraph adds to it: measured from
/// three text lines around one (Times New Roman 10 pt gives (11.50, 11.50)).
fn text_pitch_and_empty_line(docx: &[u8]) -> (f32, f32) {
    let ys = embedded_fonts_only(|| first_page_baselines(docx));
    assert_eq!(ys.len(), 3, "three text lines: {ys:?}");
    let pitch = ys[0] - ys[1];
    (pitch, (ys[1] - ys[2]) - pitch)
}

#[test]
fn a_bare_paragraph_takes_its_styles_line_small_or_not() {
    // The mark sets no size; the Normal style's does. Arial 8 pt is a 9.20 pt
    // line (2355/2048 em) and a bare paragraph in it is one too: 18.40 pt from
    // one text line to the next, not the 13.20 of Calibri's 11 pt line.
    let docx = normal_style_docx(BARE_PARAGRAPH_BODY, "Arial", 16);
    let (pitch, empty) = text_pitch_and_empty_line(&docx);
    assert!(
        (pitch - 9.20).abs() < 0.02 && (empty - 9.20).abs() < 0.02,
        "an Arial 8 pt text line and an empty one are 9.20 pt each; got pitch {pitch}, empty line {empty}"
    );
}

#[test]
fn a_bare_paragraph_measures_as_a_text_line_of_its_family() {
    // Cambria, Verdana and Aptos have slots of their own whose embedded
    // program is another family's; Cambria and Verdana measure their
    // family's line (#348), and all three lay their text in it. An empty
    // paragraph measures as a text line of its family, so it keeps its
    // place against them: Word gives a bare Inter paragraph the Cambria it
    // draws the text in (#345: 12.72 on panel member 14's first page), never
    // the 11 pt Calibri line, which opened panel member 21's first page
    // 11pt from Word's where the mark's line is 1.3pt.
    for (family, line) in [("Cambria", 12.90), ("Verdana", 13.37), ("Aptos", 13.43)] {
        let docx = normal_style_docx(BARE_PARAGRAPH_BODY, family, 22);
        let (pitch, empty) = text_pitch_and_empty_line(&docx);
        assert!(
            (pitch - line).abs() < 0.02 && (empty - pitch).abs() < 0.02,
            "{family} 11 pt: an empty line is a text line's {line}; got pitch {pitch}, empty line {empty}"
        );
    }
}

/// A document of `half_points` in `family` with three paragraphs of Word's
/// default list: `bullet` in Symbol, a tab, the item's text; hanging 18 pt,
/// no space after.
fn symbol_bulleted_docx(bullet: char, family: &str, half_points: u16, items: [&str; 3]) -> Vec<u8> {
    bulleted_docx(
        bullet,
        "Symbol",
        "numbering.xml",
        family,
        half_points,
        items,
    )
}

/// [`symbol_bulleted_docx`] with the bullet in `bullet_font` and the
/// numbering part at `word/{numbering_part}`.
fn bulleted_docx(
    bullet: char,
    bullet_font: &str,
    numbering_part: &str,
    family: &str,
    half_points: u16,
    items: [&str; 3],
) -> Vec<u8> {
    let item = |text: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    package(&[
        (
            "[Content_Types].xml",
            &format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/{numbering_part}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            &format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="{numbering_part}"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            &format!(
                r#"<w:document xmlns:w="{W}"><w:body>{}{}{}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
                item(items[0]),
                item(items[1]),
                item(items[2])
            ),
        ),
        (
            "word/styles.xml",
            &format!(
                r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/><w:sz w:val="{half_points}"/><w:szCs w:val="{half_points}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style></w:styles>"#
            ),
        ),
        (
            &format!("word/{numbering_part}"),
            &format!(
                r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="{bullet}"/><w:lvlJc w:val="left"/><w:pPr><w:tabs><w:tab w:val="num" w:pos="720"/></w:tabs><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="{bullet_font}" w:hAnsi="{bullet_font}" w:cs="{bullet_font}" w:hint="default"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
            ),
        ),
    ])
}

#[test]
fn a_renamed_numbering_part_still_stands_in_its_marker_font() {
    // PR #357 review: the list loader follows the numbering relationship,
    // so the font pass reads the same part. A Segoe Print bullet (its
    // stand-in's first line 12.70 down at 10 pt) lifts an Arial 10 pt line
    // whatever the part is called.
    let pitches = |part: &str| {
        let docx = bulleted_docx(
            'o',
            "Segoe Print",
            part,
            "Arial",
            20,
            ["One", "Two", "Three"],
        );
        let ys = embedded_fonts_only(|| first_page_baselines(&docx));
        assert_eq!(ys.len(), 3, "three lines with ink in {part}: {ys:?}");
        ys.windows(2).map(|w| w[0] - w[1]).collect::<Vec<_>>()
    };
    let usual = pitches("numbering.xml");
    let renamed = pitches("list-numbering.xml");
    assert!(
        usual.iter().all(|p| *p > 14.0),
        "a Segoe Print bullet lifts the line: {usual:?}"
    );
    for (a, b) in usual.iter().zip(&renamed) {
        assert!((a - b).abs() < 0.01, "{usual:?} vs renamed {renamed:?}");
    }
}

#[test]
fn a_face_named_only_in_numbering_is_found_before_a_stand_in_is_made() {
    // PR #357 review: installed-face discovery sees the numbering part's
    // fonts, so a Segoe Print the machine has (here a registered face,
    // which answers where an installed one would, #436) paints the bullet;
    // no stand-in on a catalogue slot takes its place. The family keeps
    // Segoe Print's line either way, as Word lays it.
    let _registry = crate::registered::test_lock();
    crate::registered::clear_registered_fonts();
    let program = std::fs::read(format!(
        "{}/assets/fonts/LiberationSans-Regular.ttf",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the repository's Liberation Sans");
    crate::registered::register_font("Segoe Print", false, false, program).expect("register");
    let docx = bulleted_docx(
        'o',
        "Segoe Print",
        "numbering.xml",
        "Arial",
        20,
        ["One", "Two", "Three"],
    );
    let report = embedded_fonts_only(|| {
        super::docx_to_pdf_report(&docx, super::PdfOptions::default())
            .expect("convert")
            .font_report
    });
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    crate::registered::clear_registered_fonts();
    let row = report
        .iter()
        .find(|e| e.requested == "Segoe Print")
        .unwrap_or_else(|| panic!("Segoe Print is in the report: {report:?}"));
    assert_eq!(row.step, FontStep::Registered, "{row:?}");
    assert!(row.physical.contains("LiberationSans"), "{row:?}");
    assert_eq!(ys.len(), 3, "three lines with ink: {ys:?}");
    assert!(
        ys.windows(2).all(|w| w[0] - w[1] > 14.0),
        "the bullet keeps Segoe Print's line: {ys:?}"
    );
}

#[test]
fn a_symbol_bulleted_line_keeps_symbols_part_above_the_baseline() {
    // #346, panel member 10: Word's bullets are U+F0B7 in Symbol, whose
    // hhea line is 1.2251 em. Over Arial 10 pt text a bullet line is 12.17:
    // Symbol's part above the baseline (12.25 less its 2.20) over Arial's
    // 2.12 below, which is what the native binary lays with Word's
    // Symbol.ttf. The slot's embedded stand-in is Liberation Sans (1.1499
    // em), which gave 11.50.
    let docx = symbol_bulleted_docx(
        '\u{F0B7}',
        "Arial",
        20,
        ["First item", "Second item", "Third item"],
    );
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 3, "three lines with ink: {ys:?}");
    for (a, b) in ys.windows(2).map(|w| (w[0], w[1])) {
        let pitch = a - b;
        assert!(
            (pitch - 12.17).abs() < 0.02,
            "a Symbol-bulleted line of Arial 10 pt is 12.17 pt; got {pitch} (ys {ys:?})"
        );
    }
}

#[test]
fn the_symbol_slot_measures_symbols_line_and_paints_its_stand_ins_glyphs() {
    // Word's Symbol.ttf 5.00i (DFonts): hhea 2059 / -450 / 0, typographic
    // descender -442, Windows ascent and descent 2059 / 450, in 2048.
    let symbol = Face::bundled(FaceId::Symbol);
    let sans = Face::bundled(FaceId::SansRegular);
    let (line, below, above) = (
        symbol.single_line_pt(10.0),
        symbol.line_descent_pt(10.0),
        symbol.ascent_pt(10.0),
    );
    assert!(
        (line - 12.25).abs() < 0.005
            && (below - 2.20).abs() < 0.005
            && (above - 10.05).abs() < 0.005,
        "Symbol's line at 10 pt is 12.25, 2.20 of it below the baseline, its first line 10.05 down; got {line}, {below}, {above}"
    );
    assert!(
        std::ptr::eq(symbol.bytes(), sans.bytes()),
        "the slot still paints Liberation Sans's program"
    );
}

#[test]
fn stand_in_slots_measure_their_familys_line_and_paint_their_program() {
    // #348. Word's own files: Verdana 5.02, Cambria 6.90, Book Antiqua 2.35,
    // Consolas 5.32 (DFonts), Georgia 5.00x-4 (macOS). Each slot's line at
    // 10 pt, the part of it below the baseline, and the first line's
    // ascent: the arithmetic of `Face::from_bytes` on that file. The
    // program stays the stand-in's named in the last column.
    for (id, line, below, above, stand_in) in [
        (
            FaceId::VerdanaRegular,
            12.15,
            2.10,
            10.05,
            FaceId::SansRegular,
        ),
        (
            FaceId::VerdanaBoldItalic,
            12.15,
            2.10,
            10.05,
            FaceId::SansBoldItalic,
        ),
        (
            FaceId::CambriaRegular,
            11.72,
            2.22,
            9.50,
            FaceId::SerifRegular,
        ),
        (
            FaceId::CambriaBoldItalic,
            11.72,
            2.22,
            9.50,
            FaceId::SerifBoldItalic,
        ),
        // A Windows box taller than the line does not push the text down.
        (
            FaceId::BookAntiquaRegular,
            12.06,
            2.82,
            9.23,
            FaceId::SerifRegular,
        ),
        (
            FaceId::BookAntiquaBold,
            12.06,
            2.82,
            9.40,
            FaceId::SerifBold,
        ),
        (
            FaceId::BookAntiquaItalic,
            12.06,
            2.82,
            9.26,
            FaceId::SerifItalic,
        ),
        (
            FaceId::BookAntiquaBoldItalic,
            12.06,
            2.82,
            // Windows box 1888 + 575, 6 units short of the line: 1894 down.
            9.25,
            FaceId::SerifBoldItalic,
        ),
        (
            FaceId::ConsolasRegular,
            11.71,
            2.57,
            9.20,
            FaceId::MonoRegular,
        ),
        (
            FaceId::GeorgiaItalic,
            11.36,
            2.19,
            9.17,
            FaceId::SerifItalic,
        ),
    ] {
        let face = Face::bundled(id);
        let (l, b, a) = (
            face.single_line_pt(10.0),
            face.line_descent_pt(10.0),
            face.ascent_pt(10.0),
        );
        assert!(
            (l - line).abs() < 0.006 && (b - below).abs() < 0.006 && (above - a).abs() < 0.006,
            "{id:?} at 10 pt: line {line}, {below} below the baseline, first line {above} down; got {l}, {b}, {a}"
        );
        assert!(
            std::ptr::eq(face.bytes(), Face::bundled(stand_in).bytes()),
            "{id:?} still paints {stand_in:?}'s program"
        );
    }
}

#[test]
fn text_in_a_stand_in_family_keeps_its_familys_pitch() {
    // Panel member 18 is Verdana, member 11 Book Antiqua 14: the native
    // binary, reading Word's files, stays within 0.15 pt of Word on both;
    // the package stepped Liberation Sans's and Liberation Serif's lines.
    for (family, half_points, pitch) in [("Verdana", 22, 13.37), ("Book Antiqua", 28, 16.88)] {
        let docx = normal_style_docx(BARE_PARAGRAPH_BODY, family, half_points);
        let (got, empty) = text_pitch_and_empty_line(&docx);
        assert!(
            (got - pitch).abs() < 0.02 && (empty - pitch).abs() < 0.02,
            "{family} {} pt steps {pitch}; got {got}, empty line {empty}",
            half_points / 2
        );
    }
}

#[test]
fn a_slot_filled_from_the_hosts_open_substitute_measures_the_slots_familys_line() {
    // A slim build embeds no program and reads the machine's: where the
    // machine has only the open substitute (Liberation Sans for Symbol),
    // that program fills the slot, and it measures Symbol's line as the
    // embedded one does. The family's own file keeps its own tables.
    let sans = Face::bundled(FaceId::SansRegular).bytes().to_vec();
    let substitute = |family: &str| {
        if family == "Liberation Sans" {
            vec![((false, false), sans.clone())]
        } else {
            Vec::new()
        }
    };
    let face = font::host_program_with(FaceId::Symbol, &substitute).expect("Liberation Sans");
    let line = face.single_line_pt(10.0);
    assert!(
        (line - 12.25).abs() < 0.005,
        "Symbol's line at 10 pt is 12.25; got {line}"
    );
    let own = |family: &str| {
        if family == "Symbol" {
            vec![((false, false), sans.clone())]
        } else {
            Vec::new()
        }
    };
    let face = font::host_program_with(FaceId::Symbol, &own).expect("the family's own file");
    let line = face.single_line_pt(10.0);
    assert!(
        (line - 11.50).abs() < 0.005,
        "a file of the family's own keeps its tables (Liberation Sans's here): 11.50; got {line}"
    );
    // Every slot of #348 measures its family's line from the open
    // substitute too, not Symbol's alone (PR #353 review).
    for (id, want) in [
        (FaceId::VerdanaRegular, 12.153),
        (FaceId::CambriaRegular, 11.724),
        (FaceId::BookAntiquaRegular, 12.056),
        (FaceId::ConsolasRegular, 11.709),
        (FaceId::GeorgiaRegular, 11.362),
    ] {
        let substitute = |family: &str| {
            if family == id.logical_family() {
                Vec::new()
            } else {
                vec![((false, false), sans.clone())]
            }
        };
        let line = font::host_program_with(id, &substitute)
            .expect("the open substitute")
            .single_line_pt(10.0);
        assert!(
            (line - want).abs() < 0.005,
            "{id:?}'s line at 10 pt from the open substitute is {want}; got {line}"
        );
    }
    // The substitute's program measures the family's advances too (#362):
    // "m m" is 1.182 of its width in Arial in Verdana, whose slot it fills.
    let arial = Face::bundled(FaceId::SansRegular).width_pt("m m", 100.0);
    let face =
        font::host_program_with(FaceId::VerdanaRegular, &substitute).expect("Liberation Sans");
    let ratio = face.width_pt("m m", 100.0) / arial;
    assert!(
        (ratio - 1.182).abs() < 0.01,
        "\"m m\" in a Verdana slot filled from the open substitute is 1.182 of its width in Arial; got {ratio:.3}"
    );
    let own = |family: &str| {
        if family == "Verdana" {
            vec![((false, false), sans.clone())]
        } else {
            Vec::new()
        }
    };
    let face =
        font::host_program_with(FaceId::VerdanaRegular, &own).expect("the family's own file");
    let ratio = face.width_pt("m m", 100.0) / arial;
    assert!(
        (ratio - 1.0).abs() < 0.01,
        "a file of the family's own keeps its widths (Liberation Sans's here): 1.000; got {ratio:.3}"
    );
}

#[test]
fn the_carlito_slots_keep_calibris_split_of_its_line() {
    // #354. Carlito's hhea is 1536 / -512 / 452 where Calibri's (and Calibri
    // Light's) is 1950 / -550 / 0: one line of 2500 units, split another
    // way. Word keeps 3.22 of a Calibri 12 line below the baseline.
    for id in [
        FaceId::CarlitoRegular,
        FaceId::CarlitoBold,
        FaceId::CarlitoItalic,
        FaceId::CarlitoBoldItalic,
        FaceId::CalibriLightRegular,
        FaceId::CalibriLightItalic,
    ] {
        let face = Face::bundled(id);
        let (line, below, above) = (
            face.single_line_pt(12.0),
            face.line_descent_pt(12.0),
            face.ascent_pt(12.0),
        );
        assert!(
            (line - 14.65).abs() < 0.006
                && (below - 3.22).abs() < 0.006
                && (above - 11.43).abs() < 0.006,
            "{id:?} at 12 pt: line 14.65, 3.22 of it below the baseline, first line 11.43 down; got {line}, {below}, {above}"
        );
    }
}

#[test]
fn the_aptos_slots_keep_aptos_split_of_its_line() {
    // Aptos 2.01 sets USE_TYPO_METRICS: 1923 / -577 / 0, and its first line's
    // ascent is the line less its descent. Aptos Display's hhea is the same
    // (24 Word PDFs of the convert set embed it: #358), so its slots take
    // Aptos's tables too, where they kept Carlito's split (3.00 / 11.42).
    for id in [
        FaceId::AptosRegular,
        FaceId::AptosBold,
        FaceId::AptosItalic,
        FaceId::AptosBoldItalic,
        FaceId::AptosDisplayRegular,
        FaceId::AptosDisplayBold,
        FaceId::AptosDisplayItalic,
        FaceId::AptosDisplayBoldItalic,
    ] {
        let face = Face::bundled(id);
        let (line, below, above) = (
            face.single_line_pt(12.0),
            face.line_descent_pt(12.0),
            face.ascent_pt(12.0),
        );
        assert!(
            (line - 14.65).abs() < 0.006
                && (below - 3.38).abs() < 0.006
                && (above - 11.27).abs() < 0.006,
            "{id:?} at 12 pt: line 14.65, 3.38 of it below the baseline, first line 11.27 down; got {line}, {below}, {above}"
        );
    }
}

#[test]
fn a_symbol_bulleted_line_of_aptos_display_keeps_aptos_part_below_the_baseline() {
    // #358: as for Calibri (#354). The wrapped line under a Symbol bullet
    // is 14.64 pt below it in Aptos 12 (577 of 2500 units below the
    // baseline); with Carlito's split it stood 14.42 under. A bullet line
    // is Symbol's part above the baseline (2059 units) over Aptos's below
    // (577): 15.45.
    let docx = symbol_bulleted_docx(
        '\u{F0B7}',
        "Aptos Display",
        24,
        [
            "City amends its Animal Regulation and Control bylaw so that cats are kept under certain conditions",
            "City receives an award",
            "Free kits",
        ],
    );
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(
        ys.len(),
        4,
        "a bullet line, its wrapped line, two bullets: {ys:?}"
    );
    let (wrapped, next) = (ys[0] - ys[1], ys[1] - ys[2]);
    assert!(
        (wrapped - 14.64).abs() < 0.02 && (next - 15.45).abs() < 0.02,
        "the wrapped line is 14.64 under its bullet and the next bullet 15.28 under that; got {wrapped} and {next} (ys {ys:?})"
    );
}

#[test]
fn a_symbol_bulleted_line_of_calibri_keeps_calibris_part_below_the_baseline() {
    // #354, panel member 38's first page: a bullet line stands 15.28 over
    // the bullet before it and its wrapped line 14.64 under it in Word (the
    // native binary lays the same; Word's grid rounds the first to 15.36).
    // With Carlito's split the wrapped line stood 14.42 under.
    let docx = symbol_bulleted_docx(
        '\u{F0B7}',
        "Calibri",
        24,
        [
            "City amends its Animal Regulation and Control bylaw so that cats are kept under certain conditions",
            "City receives an award",
            "Free kits",
        ],
    );
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(
        ys.len(),
        4,
        "a bullet line, its wrapped line, two bullets: {ys:?}"
    );
    let (wrapped, next) = (ys[0] - ys[1], ys[1] - ys[2]);
    assert!(
        (wrapped - 14.64).abs() < 0.02 && (next - 15.28).abs() < 0.02,
        "the wrapped line is 14.64 under its bullet and the next bullet 15.45 under that; got {wrapped} and {next} (ys {ys:?})"
    );
}

#[test]
fn a_family_on_anothers_slot_keeps_its_own_line() {
    // #348, #356. These families have no slot of their own: Palatino lands
    // on Book Antiqua's (Word draws it in macOS Palatino, 1.1001 em, where
    // Book Antiqua's is 1.2056), Trebuchet MS, Tahoma and Arial Narrow on
    // Arial's (1.1499 em), Century Gothic, Segoe UI and Poppins on Cambria's
    // (1.1724 em), Helvetica on Arial's where Word gives it 1.2 em. Word
    // lays each in its own line: its PDFs step Palatino 12.00 / 12.24 at
    // 11 pt, Segoe UI 13.20 / 13.44 at 10 pt, Poppins 16.32 / 16.56 at 11.
    for (family, line) in [
        ("Palatino", 12.10),
        ("Trebuchet MS", 12.77),
        ("Tahoma", 13.28),
        ("Arial Narrow", 12.62),
        ("Century Gothic", 13.49),
        ("Segoe UI", 14.63),
        ("Poppins", 16.50),
        ("Helvetica", 13.20),
    ] {
        let docx = normal_style_docx(BARE_PARAGRAPH_BODY, family, 22);
        let (pitch, empty) = text_pitch_and_empty_line(&docx);
        assert!(
            (pitch - line).abs() < 0.02 && (empty - line).abs() < 0.02,
            "{family} 11 pt steps {line}; got {pitch}, empty line {empty}"
        );
    }
}

#[test]
fn a_symbol_named_family_keeps_its_own_line_on_symbols_slot() {
    // PR #351 review: every family with "symbol" in its name lands on
    // Symbol's slot, and Bookshelf Symbol 7 took Symbol's 1.2251 em line.
    // Word's file (DFonts, 256 units: 220 / -36 / 0) is 1.0 em, and Word's
    // PDF steps it 11.04 / 11.04 / 10.80 at 11 pt where it steps Symbol
    // 13.44 / 13.68 / 13.44. Wingdings keeps its 1.1099 em (#356).
    for (family, line) in [
        ("Bookshelf Symbol 7", 11.0),
        ("Symbol", 13.48),
        ("Wingdings", 12.21),
    ] {
        let docx = normal_style_docx(BARE_PARAGRAPH_BODY, family, 22);
        let (pitch, empty) = text_pitch_and_empty_line(&docx);
        assert!(
            (pitch - line).abs() < 0.02 && (empty - line).abs() < 0.02,
            "{family} 11 pt steps {line}; got {pitch}, empty line {empty}"
        );
    }
}

#[test]
fn a_stand_ins_bold_and_italic_take_their_own_files_line() {
    // PR #357 review: one row covered every style of a family, and Helvetica
    // Neue's differ (macOS HelveticaNeue.ttc: regular 952 / -213 / 28,
    // italic 957 / -213 / 28, bold and bold italic 975 / -217 / 29), 0.33 pt
    // a line at 12 pt.
    for (props, line) in [
        ("", 14.32),
        ("<w:i/>", 14.38),
        ("<w:b/>", 14.65),
        ("<w:b/><w:i/>", 14.65),
    ] {
        let para =
            |text: &str| format!("<w:p><w:r><w:rPr>{props}</w:rPr><w:t>{text}</w:t></w:r></w:p>");
        let body = format!("{}{}{}", para("First"), para("Second"), para("Third"));
        let docx = normal_style_docx(&body, "Helvetica Neue", 24);
        let ys = embedded_fonts_only(|| first_page_baselines(&docx));
        assert_eq!(ys.len(), 3, "three text lines: {ys:?}");
        let pitch = ys[0] - ys[1];
        assert!(
            (pitch - line).abs() < 0.02 && (ys[1] - ys[2] - line).abs() < 0.02,
            "Helvetica Neue {props:?} at 12 pt steps {line}; got {ys:?}"
        );
    }
}

#[test]
fn a_stand_in_face_paints_the_slots_program_and_is_reported_as_one() {
    use super::font_table::parse_font_table_xml;
    // The stand-in is the program of the slot the family resolves to, with
    // the family's tables; the font report says the family was substituted.
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        font::add_stand_in_faces(&mut fonts, &table, ["Palatino", "Tahoma", "Calibri"]);
        let palatino = fonts.classify_in("Palatino", false, false, &table);
        let tahoma = fonts.classify_in("Tahoma", true, false, &table);
        let calibri = fonts.classify_in("Calibri", false, false, &table);
        let palatino_program = std::ptr::eq(
            fonts.get(palatino.0).bytes(),
            Face::bundled(FaceId::BookAntiquaRegular).bytes(),
        );
        let tahoma_program = std::ptr::eq(
            fonts.get(tahoma.0).bytes(),
            Face::bundled(FaceId::SansBold).bytes(),
        );
        let line = fonts.get(palatino.0).single_line_pt(11.0);
        (
            palatino_program,
            tahoma_program,
            line,
            palatino.1,
            tahoma.1,
            calibri.1.step,
            fonts,
        )
    };
    let (palatino_program, tahoma_program, line, palatino, tahoma, calibri, _fonts) =
        embedded_fonts_only(run);
    assert!(
        palatino_program,
        "Palatino paints the Book Antiqua slot's program"
    );
    assert!(
        tahoma_program,
        "bold Tahoma paints Arial's slot's bold program"
    );
    assert!(
        (line - 12.10).abs() < 0.01,
        "Palatino's line at 11 pt is 12.10; got {line}"
    );
    assert_eq!(palatino.step, FontStep::OpenFallback);
    assert!(palatino.substituted(), "{palatino:?}");
    assert!(!palatino.synthetic, "{palatino:?}");
    assert_eq!(tahoma.step, FontStep::OpenFallback);
    assert!(tahoma.substituted(), "{tahoma:?}");
    assert!(
        !tahoma.synthetic,
        "bold Tahoma is the slot's bold: {tahoma:?}"
    );
    // A family the catalogue paints is not given a stand-in.
    assert_eq!(calibri, FontStep::OpenFallback);
}

/// `BARE_PARAGRAPH_BODY` in runs of `family` at 11 pt, with a `word/fontTable.xml`
/// whose entry for the family names `alt` as its `w:altName`.
fn alt_name_docx(family: &str, alt: &str) -> Vec<u8> {
    alt_chain_docx(family, &[(family, alt)])
}

/// [`alt_name_docx`] with a font table of several entries, each a
/// (name, altName) pair.
fn alt_chain_docx(family: &str, entries: &[(&str, &str)]) -> Vec<u8> {
    let rpr = format!(
        r#"<w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:cs="{family}"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>"#
    );
    let body = format!(
        r#"<w:p><w:r>{rpr}<w:t>First line</w:t></w:r></w:p><w:p><w:r>{rpr}<w:t>Second line</w:t></w:r></w:p><w:p><w:pPr>{rpr}</w:pPr></w:p><w:p><w:r>{rpr}<w:t>Fourth line</w:t></w:r></w:p>"#
    );
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/></Relationships>"#;
    let styles = format!(
        r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style></w:styles>"#
    );
    let document = format!(
        r#"<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let fonts: String = entries
        .iter()
        .map(|(name, alt)| {
            format!(r#"<w:font w:name="{name}"><w:altName w:val="{alt}"/></w:font>"#)
        })
        .collect();
    let font_table = format!(r#"<w:fonts xmlns:w="{W}">{fonts}</w:fonts>"#);
    package(&[
        ("[Content_Types].xml", types),
        ("_rels/.rels", rels),
        ("word/_rels/document.xml.rels", doc_rels),
        ("word/document.xml", &document),
        ("word/styles.xml", &styles),
        ("word/fontTable.xml", &font_table),
    ])
}

#[test]
fn a_family_known_by_its_alt_name_lays_that_familys_line() {
    // Word follows `w:altName`: a document that asks for "Myriad Pro", whose
    // entry names Segoe UI, is set in Segoe UI and in its line (Word's PDFs
    // step Segoe UI 13.20 / 13.44 at 10 pt). The package resolved the name
    // to Segoe UI's slot and measured that slot's own line (Cambria's,
    // 12.90 at 11 pt).
    let docx = alt_name_docx("Myriad Pro", "Segoe UI");
    let (pitch, empty) = text_pitch_and_empty_line(&docx);
    assert!(
        (pitch - 14.63).abs() < 0.02 && (empty - 14.63).abs() < 0.02,
        "Myriad Pro (altName Segoe UI) 11 pt steps 14.63; got {pitch}, empty line {empty}"
    );
}

#[test]
fn an_alt_name_chain_lays_the_first_family_word_has() {
    // PR #357 review asked for the line of the chain's last family. Word
    // stops at the first family in the chain that it has: a document that
    // asks for "Ghost", whose entry names Segoe UI, is set in Segoe UI on
    // Word's machine, whatever Segoe UI's own entry names. Open Sans only
    // paints Segoe UI's glyphs here; the line stays Segoe UI's 14.63.
    let docx = alt_chain_docx("Ghost", &[("Ghost", "Segoe UI"), ("Segoe UI", "Open Sans")]);
    let (pitch, empty) = text_pitch_and_empty_line(&docx);
    assert!(
        (pitch - 14.63).abs() < 0.02 && (empty - 14.63).abs() < 0.02,
        "Ghost (altName Segoe UI, altName Open Sans) 11 pt steps Segoe UI's 14.63; got {pitch}, empty line {empty}"
    );
}

#[test]
fn an_alt_name_chain_ends_at_a_family_the_catalogue_paints() {
    use super::font_table::parse_font_table_xml;
    // Review of #357: Ghost names Arial, whose entry names Segoe UI. The
    // catalogue paints Arial (as Word has it), so the chain ends there, as
    // `resolve_walk` does: Ghost lays Arial's line, not Segoe UI's.
    let table = parse_font_table_xml(
        r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="Ghost"><w:altName w:val="Arial"/></w:font><w:font w:name="Arial"><w:altName w:val="Segoe UI"/></w:font></w:fonts>"#,
    );
    let mut fonts = Fonts::new();
    font::add_stand_in_faces(&mut fonts, &table, ["Ghost"]);
    let ghost = fonts.classify_in("Ghost", false, false, &table);
    let arial = fonts.classify_in("Arial", false, false, &table);
    let ghost_line = fonts.get(ghost.0).single_line_pt(11.0);
    let arial_line = fonts.get(arial.0).single_line_pt(11.0);
    assert!(
        (ghost_line - arial_line).abs() < 0.01,
        "Ghost lays Arial's line {arial_line}, not Segoe UI's; got {ghost_line}"
    );
}

#[test]
fn a_stand_in_on_a_slot_of_one_style_is_synthetic_and_an_italic_one_is_the_slots_italic() {
    use super::font_table::parse_font_table_xml;
    // "Segoe UI Symbol" bold resolves to the Symbol slot, which has a
    // regular program alone: its stand-in is that program, marked synthetic
    // as the slot itself is, and measured in Segoe UI's line. Lato bold
    // italic is Cambria's slot's bold italic program, in Lato's line.
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        font::add_stand_in_faces(&mut fonts, &table, ["Segoe UI Symbol", "Lato"]);
        let symbol = fonts.classify_in("Segoe UI Symbol", true, false, &table);
        let lato = fonts.classify_in("Lato", true, true, &table);
        let symbol_program = std::ptr::eq(
            fonts.get(symbol.0).bytes(),
            Face::bundled(FaceId::Symbol).bytes(),
        );
        let symbol_line = fonts.get(symbol.0).single_line_pt(11.0);
        let lato_program = std::ptr::eq(
            fonts.get(lato.0).bytes(),
            Face::bundled(FaceId::CambriaBoldItalic).bytes(),
        );
        let lato_line = fonts.get(lato.0).single_line_pt(11.0);
        (
            symbol_program,
            symbol_line,
            symbol.1.synthetic,
            symbol.1.substituted(),
            lato_program,
            lato_line,
            lato.1.synthetic,
            fonts,
        )
    };
    let (
        symbol_program,
        symbol_line,
        symbol_synthetic,
        symbol_substituted,
        lato_program,
        lato_line,
        lato_synthetic,
        _fonts,
    ) = embedded_fonts_only(run);
    assert!(
        symbol_program,
        "Segoe UI Symbol is the Symbol slot's program"
    );
    assert!(
        (symbol_line - 14.63).abs() < 0.02,
        "Segoe UI Symbol's line at 11 pt is Segoe UI's, 14.63; got {symbol_line}"
    );
    assert!(symbol_synthetic, "bold on a regular-only slot is synthetic");
    assert!(symbol_substituted);
    assert!(
        lato_program,
        "Lato bold italic is Cambria's slot's bold italic"
    );
    assert!(
        (lato_line - 13.20).abs() < 0.02,
        "Lato's line at 11 pt is 13.20; got {lato_line}"
    );
    assert!(!lato_synthetic);
}

#[test]
fn a_family_with_an_embedded_copy_gets_no_stand_in() {
    use super::font_table::parse_font_table_xml;
    // A document's embedded copy wins over the stand-in, as over an
    // installed face.
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        fonts.insert_embedded("Palatino", false, false, FaceId::SerifItalic.bytes());
        font::add_stand_in_faces(&mut fonts, &table, ["Palatino"]);
        let palatino = fonts.classify_in("Palatino", false, false, &table);
        let own = std::ptr::eq(fonts.get(palatino.0).bytes(), FaceId::SerifItalic.bytes());
        (own, palatino.1.step == FontStep::Embedded, fonts)
    };
    let (own, embedded_step, _fonts) = embedded_fonts_only(run);
    assert!(own, "the embedded Palatino is the one painted");
    assert!(embedded_step, "and the report says so");
}

#[test]
fn a_bold_only_embedded_copy_gets_no_stand_in_either() {
    use super::font_table::parse_font_table_xml;
    // PR #357 review: the stand-in guard asks `embedded_index` for the
    // regular face, and that lookup falls back to any embedded style. A
    // document that embeds Palatino Bold alone keeps its bold for bold runs.
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        fonts.insert_embedded("Palatino", true, false, FaceId::SerifItalic.bytes());
        font::add_stand_in_faces(&mut fonts, &table, ["Palatino"]);
        let bold = fonts.classify_in("Palatino", true, false, &table);
        let own = std::ptr::eq(fonts.get(bold.0).bytes(), FaceId::SerifItalic.bytes());
        (own, bold.1.step == FontStep::Embedded, fonts)
    };
    let (own, embedded_step, _fonts) = embedded_fonts_only(run);
    assert!(own, "the embedded Palatino Bold paints the bold run");
    assert!(embedded_step, "and the report says so");
}

#[test]
fn a_quoted_font_list_does_not_replace_an_embedded_face() {
    use super::font_table::parse_font_table_xml;
    // `'Tahoma', Arial`: Word does not unquote the first token, so it names
    // no Tahoma, and the document's embedded Tahoma stays (PR #357 review).
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        fonts.insert_embedded("Tahoma", false, false, FaceId::SerifItalic.bytes());
        font::add_stand_in_faces(&mut fonts, &table, ["'Tahoma', Arial", "\"Tahoma\", Arial"]);
        let tahoma = fonts.classify_in("Tahoma", false, false, &table);
        let own = std::ptr::eq(fonts.get(tahoma.0).bytes(), FaceId::SerifItalic.bytes());
        (own, tahoma.1.step == FontStep::Embedded, fonts)
    };
    let (own, embedded_step, _fonts) = embedded_fonts_only(run);
    assert!(own, "the embedded Tahoma is the one painted");
    assert!(embedded_step, "and the report says so");
}

#[test]
fn a_stand_in_does_not_hide_the_altname_endpoint_of_a_later_family() {
    use super::font_table::parse_font_table_xml;
    // "Myriad Pro", whose entry names Segoe UI, takes Segoe UI's line
    // whichever of the two the document names first (PR #357 review): an
    // earlier stand-in is not a face of the family's own.
    let line = |names: [&'static str; 2]| {
        move || {
            let table = parse_font_table_xml(
                r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="Myriad Pro"><w:altName w:val="Segoe UI"/><w:family w:val="swiss"/></w:font></w:fonts>"#,
            );
            let mut fonts = Fonts::new();
            font::add_stand_in_faces(&mut fonts, &table, names);
            let myriad = fonts.classify_in("Myriad Pro", false, false, &table);
            let segoe = fonts.classify_in("Segoe UI", false, false, &table);
            (
                fonts.get(myriad.0).single_line_pt(11.0),
                fonts.get(segoe.0).single_line_pt(11.0),
                fonts,
            )
        }
    };
    let (after, segoe, _fonts) = embedded_fonts_only(line(["Segoe UI", "Myriad Pro"]));
    let (before, _, _fonts) = embedded_fonts_only(line(["Myriad Pro", "Segoe UI"]));
    assert!(
        (after - segoe).abs() < 0.01 && (before - segoe).abs() < 0.01,
        "Myriad Pro steps Segoe UI's {segoe} in either order; got {after} and {before}"
    );
}

/// A document whose body is one table cell of 5000 twips holding `cell`,
/// in `family` at `half_points`, single spaced, no space after, with
/// `numbering` as its `word/numbering.xml`.
fn cell_docx(cell: &str, family: &str, half_points: u16, numbering: &str) -> Vec<u8> {
    package(&[
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#,
        ),
        (
            "word/document.xml",
            &format!(
                r#"<w:document xmlns:w="{W}"><w:body><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr>{cell}</w:tc></w:tr></w:tbl></w:body></w:document>"#
            ),
        ),
        (
            "word/styles.xml",
            &format!(
                r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:eastAsia="{family}" w:cs="{family}"/><w:sz w:val="{half_points}"/><w:szCs w:val="{half_points}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style></w:styles>"#
            ),
        ),
        ("word/numbering.xml", numbering),
    ])
}

const NO_NUMBERING: &str =
    r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;

#[test]
fn a_bulleted_first_line_of_a_cell_seats_its_text_like_the_body_does() {
    // #359, clean__bf47cf269f: three cells of Wingdings-bulleted Calibri 10
    // lists. Wingdings' part above the baseline (0.899 em) is shorter than
    // Calibri's (0.952 em), and Word seats the line on the text's: in its
    // PDF a bulleted first line steps to its wrapped line by Calibri's
    // 12.21. The cell seated the line on its first run's, the bullet's, and
    // stepped 12.74; the same list on the page body stepped 12.21.
    let numbering = format!(
        r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="Ø"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings" w:hint="default"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let text = "At Greenhead and Henshaw we believe that high quality PE lessons are vital to help develop pupils fundamental skills and build their confidence as well as teachers confidence to deliver PE within a safe environment and apply them within a range of sports and activities.";
    let cell = format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    );
    let docx = cell_docx(&cell, "Calibri", 20, &numbering);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert!(
        ys.len() >= 3,
        "a bulleted paragraph of three lines in the cell: {ys:?}"
    );
    let (first, second) = (ys[0] - ys[1], ys[1] - ys[2]);
    assert!(
        (first - 12.21).abs() < 0.02 && (second - 12.21).abs() < 0.02,
        "a Wingdings-bulleted line of Calibri 10 pt in a cell is 12.21 pt; got {first} then {second} (ys {ys:?})"
    );
}

#[test]
fn the_runs_order_on_a_cell_line_does_not_move_its_baseline() {
    // #359: a cell line was seated on its first largest run's ascent. Times
    // New Roman's is 0.891 em and Calibri's 0.952 em, so "Times then Calibri"
    // sat its text 0.61 pt higher than "Calibri then Times". Word seats a
    // line on the tallest ascent among its runs, as the body does.
    let line = |first: &str, second: &str| {
        let run = |family: &str, words: &str| {
            let fonts = if family.is_empty() {
                String::new()
            } else {
                format!(r#"<w:rFonts w:ascii="{family}" w:hAnsi="{family}"/>"#)
            };
            format!(r#"<w:r><w:rPr>{fonts}<w:sz w:val="20"/></w:rPr><w:t>{words}</w:t></w:r>"#)
        };
        let first = run(first, "First words here");
        let second = run(second, " and the next ones");
        format!(
            r#"<w:p>{first}{second}</w:p><w:p><w:r><w:sz w:val="20"/><w:t>Second line</w:t></w:r></w:p>"#
        )
    };
    let times = "Times New Roman";
    let calibri = "Calibri";
    let baselines = |cell: &str| {
        let docx = cell_docx(cell, calibri, 20, NO_NUMBERING);
        embedded_fonts_only(|| first_page_baselines(&docx))
    };
    let times_first = baselines(&line(times, ""));
    let calibri_first = baselines(&line("", times));
    assert_eq!(times_first.len(), 2, "{times_first:?}");
    assert_eq!(calibri_first.len(), 2, "{calibri_first:?}");
    for (a, b) in times_first.iter().zip(&calibri_first) {
        assert!(
            (a - b).abs() < 0.01,
            "the same two runs on a cell line sit on one baseline whichever comes first; got {times_first:?} and {calibri_first:?}"
        );
    }
}

#[test]
fn a_family_is_measured_in_its_own_advances() {
    // #362. Word measures a run with the font it names. The package paints
    // Arial Narrow with Arial's program, 1.35 times as wide in prose, and
    // the Verdana slot with Arial's program too, where Verdana is the
    // wider. Word's own PDFs give Arial Narrow's "m" as 0.683 em and its
    // space as 0.228, Verdana's as 0.973 and 0.352 (Arial's: 0.833, 0.278),
    // so "m m" is 0.820 of Arial's in Arial Narrow and 1.182 of it in
    // Verdana.
    use super::font_table::parse_font_table_xml;
    let run = || {
        let table = parse_font_table_xml(
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
        );
        let mut fonts = Fonts::new();
        font::add_stand_in_faces(&mut fonts, &table, ["Arial Narrow"]);
        let narrow = fonts
            .get(fonts.classify_in("Arial Narrow", false, false, &table).0)
            .width_pt("m m", 100.0);
        let verdana = fonts
            .get(FaceRef::Catalogue(FaceId::VerdanaRegular))
            .width_pt("m m", 100.0);
        let arial = Face::bundled(FaceId::SansRegular).width_pt("m m", 100.0);
        (narrow / arial, verdana / arial, fonts)
    };
    let (narrow, verdana, _fonts) = embedded_fonts_only(run);
    assert!(
        (narrow - 0.820).abs() < 0.01,
        "\"m m\" in Arial Narrow is 0.820 of its width in Arial; got {narrow:.3}"
    );
    assert!(
        (verdana - 1.182).abs() < 0.01,
        "\"m m\" in Verdana is 1.182 of its width in Arial; got {verdana:.3}"
    );
}

#[test]
fn a_space_the_export_declares_no_width_for_is_the_familys_own() {
    // #362. Word's macOS export declares no width for Cambria's space and
    // draws it as no glyph, so the table had none, and the slot stepped its
    // program's 250 where Word's lines step 219: panel member 13 wrapped one
    // line more on two pages and lost 13 points. The space is read off
    // Word's lines.
    let run = || {
        let fonts = Fonts::new();
        let cambria = fonts.get(FaceRef::Catalogue(FaceId::CambriaRegular));
        let serif = Face::bundled(FaceId::SerifRegular);
        (
            cambria.width_pt("a a", 100.0) - cambria.width_pt("aa", 100.0),
            serif.width_pt("a a", 100.0) - serif.width_pt("aa", 100.0),
        )
    };
    let (cambria, serif) = embedded_fonts_only(run);
    assert!(
        (serif - 25.0).abs() < 0.05,
        "Liberation Serif's space is 0.250 em; got {serif:.2}"
    );
    assert!(
        (cambria - 21.9).abs() < 0.05,
        "Cambria's space is 0.219 em in Word's PDFs; got {cambria:.2}"
    );
}

/// A paragraph of three lines split by `w:br`, its second ending in a run
/// in Segoe UI Emoji: as the cells of clean__689964b1d8 are, where the run
/// is a "🔗". The package's programs have no "🔗", and the body then sizes
/// the line in the fallback face, as it would without the emoji; so the
/// test's run is a "♥", which Segoe UI Emoji and the package's stand-in
/// both have: the face that sizes the line is the family's own, as it is
/// on a machine that has the font, in the body and in a cell.
fn emoji_lines_paragraph() -> String {
    String::from(
        r#"<w:p><w:r><w:t>New special containers</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>Nine products are special containers.</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Segoe UI Emoji" w:hAnsi="Segoe UI Emoji" w:cs="Segoe UI Emoji"/></w:rPr><w:t>♥</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>DND list additions</w:t></w:r></w:p>"#,
    )
}

#[test]
fn an_emoji_run_sizes_no_cell_line() {
    // #363, clean__689964b1d8: a cell paragraph of Aptos 12, its lines split
    // by w:br, some ending in a "🔗" run in Segoe UI Emoji. Word's PDF steps
    // every line by Aptos's single line, 14.64, and seats an emoji line
    // where it seats the others, although the SegoeUIEmoji program it embeds
    // says 2210 / -514 / 0: 12.95 above the baseline and a 15.96 line. With
    // #359 the cell seated the emoji line on the emoji's part above the
    // baseline and stepped 16.33 to it.
    let docx = cell_docx(&emoji_lines_paragraph(), "Aptos", 24, NO_NUMBERING);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 3, "three lines in the cell: {ys:?}");
    let (first, second) = (ys[0] - ys[1], ys[1] - ys[2]);
    assert!(
        (first - 14.65).abs() < 0.02 && (second - 14.65).abs() < 0.02,
        "a line of Aptos 12 pt that ends in an emoji in Segoe UI Emoji steps 14.65 in a cell, as a plain line; got {first} then {second} (ys {ys:?})"
    );
}

#[test]
fn a_larger_emoji_run_sizes_no_cell_paragraph() {
    // PR #367 review: the paragraph's own box took the largest run's size,
    // the emoji's 20 pt, in the text's face; a one-line paragraph ending in
    // a large emoji grew its row past the line Word steps (#363). The
    // second row starts where the first one's height ends.
    let body = r#"<w:p><w:r><w:t>Nine products are special containers.</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Segoe UI Emoji" w:hAnsi="Segoe UI Emoji" w:cs="Segoe UI Emoji"/><w:sz w:val="40"/></w:rPr><w:t>♥</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>DND list additions</w:t></w:r></w:p>"#;
    let docx = cell_docx(body, "Aptos", 24, NO_NUMBERING);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 2, "one line in each row: {ys:?}");
    let step = ys[0] - ys[1];
    assert!(
        (step - 14.65).abs() < 0.02,
        "a one-line Aptos 12 paragraph ending in a 20 pt emoji steps 14.65; got {step} (ys {ys:?})"
    );
}

#[test]
fn an_emoji_run_sizes_no_line_of_the_body() {
    // #363: the same paragraph on the page body. Since #356 gave "Segoe UI
    // Emoji" Segoe UI's tables, the body's tallest-face rule made the emoji
    // line taller than Word's too.
    let docx = normal_style_docx(&emoji_lines_paragraph(), "Aptos", 24);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 3, "three lines on the body: {ys:?}");
    let (first, second) = (ys[0] - ys[1], ys[1] - ys[2]);
    assert!(
        (first - 14.65).abs() < 0.02 && (second - 14.65).abs() < 0.02,
        "a line of Aptos 12 pt that ends in an emoji in Segoe UI Emoji steps 14.65 on the body, as a plain line; got {first} then {second} (ys {ys:?})"
    );
}

#[test]
fn a_symbol_the_embedded_face_lacks_paints_in_the_sans_fallback() {
    // fixtures_500 7166fa4199 p8: a bold "\u{2610}" in an Aptos run. The
    // embedded Aptos has no ballot box, so the npm package painted it from
    // the Sans face; #382's cascade kept text no script fallback takes in
    // its own face, and the ballot box came out as Aptos's .notdef box.
    let body = "<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>\u{2610}</w:t></w:r></w:p>";
    let docx = normal_style_docx(body, "Aptos", 22);
    let pdf = embedded_fonts_only(|| docx_to_pdf(&docx)).expect("ballot box converts");
    let hay = String::from_utf8_lossy(&pdf).into_owned();
    let names: Vec<&str> = hay
        .split("/BaseFont /")
        .skip(1)
        .filter_map(|s| s.split(|c: char| c.is_whitespace() || c == '/').next())
        .collect();
    assert!(
        !names.iter().any(|n| n.ends_with("Aptos-Bold")),
        "the ballot box is not painted as Aptos's .notdef; fonts={names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("Sans-Bold")),
        "the bold Sans fallback paints the ballot box; fonts={names:?}"
    );
}

/// The BaseFont names a PDF embeds.
fn base_fonts(pdf: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(pdf)
        .split("/BaseFont /")
        .skip(1)
        .filter_map(|s| s.split(|c: char| c.is_whitespace() || c == '/').next())
        .map(str::to_string)
        .collect()
}

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

#[test]
fn an_equation_without_cambria_math_paints_in_the_embedded_math_face() {
    // #387: the npm package has no Cambria Math. Its equations were set in
    // a serif stand-in with no MATH table: nothing stretched and the n-ary
    // union of d6bd58bac2 painted nothing. Jubarte Math (STIX Two Math)
    // stands in.
    let body = format!(
        r#"<w:p><m:oMathPara xmlns:m="{M}"><m:oMath><m:r><m:t>a+b</m:t></m:r></m:oMath></m:oMathPara></w:p>"#
    );
    let docx = normal_style_docx(&body, "Calibri", 22);
    let pdf = embedded_fonts_only(|| docx_to_pdf(&docx)).expect("equation converts");
    let names = base_fonts(&pdf);
    assert!(
        names.iter().any(|n| n.contains("JubarteMath")),
        "the equation paints in the embedded Jubarte Math; fonts={names:?}"
    );
}

#[test]
fn the_nary_union_is_painted_in_the_embedded_math_face() {
    // #389 review: that Jubarte Math is embedded does not say which face
    // set the n-ary union. Its /ToUnicode CMap maps a glyph to U+22C3 only
    // when the page painted ⋃ in that face.
    let body = format!(
        r#"<w:p><m:oMathPara xmlns:m="{M}"><m:oMath><m:nary><m:naryPr><m:chr m:val="&#x22C3;"/></m:naryPr><m:sub><m:r><m:t>i</m:t></m:r></m:sub><m:sup/><m:e><m:r><m:t>A</m:t></m:r></m:e></m:nary></m:oMath></m:oMathPara></w:p>"#
    );
    let docx = normal_style_docx(&body, "Calibri", 22);
    let options = PdfOptions {
        compress: false,
        ..PdfOptions::default()
    };
    let pdf = embedded_fonts_only(|| docx_to_pdf_with(&docx, options)).expect("union converts");
    let text = String::from_utf8_lossy(&pdf);
    let cmap_of = |font: &str| -> Option<String> {
        let at = text.find(&format!("/Subtype /Type0 /BaseFont /{font} "))?;
        let rest = &text[at..];
        let refs = rest[rest.find("/ToUnicode ")? + "/ToUnicode ".len()..]
            .split(' ')
            .next()?
            .to_string();
        let obj = text.find(&format!("\n{refs} 0 obj\n"))?;
        let body = &text[obj..];
        Some(body[..body.find("endstream")?].to_string())
    };
    let math = base_fonts(&pdf)
        .into_iter()
        .find(|n| n.contains("JubarteMath"))
        .expect("the union's face is embedded");
    let cmap = cmap_of(&math).expect("Jubarte Math carries a /ToUnicode CMap");
    assert!(
        cmap.contains("> <22C3>"),
        "the n-ary union is a glyph of Jubarte Math; cmap={cmap}"
    );
    for other in base_fonts(&pdf).iter().filter(|n| **n != math) {
        let other_cmap = cmap_of(other).unwrap_or_default();
        assert!(
            !other_cmap.contains("> <22C3>"),
            "no other face paints the union: {other}"
        );
    }
}

#[test]
fn the_math_stand_in_has_a_math_table_and_the_nary_union() {
    // The face an equation resolves for Cambria Math, when the machine
    // has none, lays out on its own MATH constants and draws U+22C3.
    embedded_fonts_only(|| {
        let mut embedded = font::EmbeddedFonts::new();
        font::add_math_fallback(&mut embedded);
        let fonts = Fonts::for_document(&embedded);
        let face = fonts.get(fonts.resolve("Cambria Math", false, false));
        assert_ne!(face.glyph('\u{22C3}'), 0, "the n-ary union has a glyph");
        assert!(
            math_font::MathFont::from_bytes(face.bytes()).is_some(),
            "the stand-in carries a MATH table"
        );
    });
}

#[test]
fn a_machines_cambria_math_is_not_replaced_by_the_stand_in() {
    // A usable face: TrueType outlines and a MATH table.
    let mut embedded = font::EmbeddedFonts::new();
    let own: std::sync::Arc<[u8]> =
        std::sync::Arc::from(&include_bytes!("../../../assets/fonts/JubarteMath-Regular.ttf")[..]);
    embedded.insert(("cambria math".to_string(), false, false), own.clone());
    font::add_math_fallback(&mut embedded);
    assert_eq!(embedded.len(), 1);
    assert!(std::sync::Arc::ptr_eq(
        &embedded[&("cambria math".to_string(), false, false)],
        &own
    ));
}

/// A "Cambria Math" the writer cannot embed (CFF outlines) or that has no
/// MATH table would leave the equation in the Cambria slot's stand-in: the
/// stand-in replaces it.
#[test]
fn an_unusable_cambria_math_gives_way_to_the_stand_in() {
    let stand_in: &[u8] = include_bytes!("../../../assets/fonts/JubarteMath-Regular.ttf");
    let cff: &[u8] = include_bytes!("../../../../../tests/fixtures/fonts/STIXTwoMath.otf");
    let no_math: &[u8] = include_bytes!("../../../assets/fonts/Carlito-Regular.ttf");
    for (what, bytes) in [("CFF", cff), ("no MATH table", no_math)] {
        let mut embedded = font::EmbeddedFonts::new();
        embedded.insert(
            ("cambria math".to_string(), false, false),
            std::sync::Arc::from(bytes),
        );
        embedded.insert(
            ("cambria math".to_string(), true, false),
            std::sync::Arc::from(bytes),
        );
        font::add_math_fallback(&mut embedded);
        assert_eq!(embedded.len(), 1, "{what}: {:?}", embedded.keys());
        assert_eq!(
            &embedded[&("cambria math".to_string(), false, false)][..],
            stand_in,
            "{what}: the unusable face was kept"
        );
    }
}

/// A family with one usable face and one unusable one: the unusable one
/// goes, the usable one stays, and the regular slot the equation paints in
/// is served (a usable bold beside a CFF regular left the regular to the
/// Cambria slot's stand-in, which has no MATH table).
#[test]
fn a_mixed_cambria_math_keeps_its_usable_face_and_serves_the_regular() {
    let stand_in: &[u8] = include_bytes!("../../../assets/fonts/JubarteMath-Regular.ttf");
    let cff: &[u8] = include_bytes!("../../../../../tests/fixtures/fonts/STIXTwoMath.otf");
    let mut embedded = font::EmbeddedFonts::new();
    embedded.insert(
        ("cambria math".to_string(), false, false),
        std::sync::Arc::from(cff),
    );
    embedded.insert(
        ("cambria math".to_string(), true, false),
        std::sync::Arc::from(stand_in),
    );
    font::add_math_fallback(&mut embedded);
    assert_eq!(embedded.len(), 2, "{:?}", embedded.keys());
    assert_eq!(
        &embedded[&("cambria math".to_string(), true, false)][..],
        stand_in,
        "the usable bold stays"
    );
    assert_eq!(
        &embedded[&("cambria math".to_string(), false, false)][..],
        stand_in,
        "the CFF regular gives way to the stand-in"
    );
}

#[test]
fn a_cell_line_whose_smaller_run_has_the_taller_ascent_keeps_its_text() {
    // PR #364 review: the baseline drops by the tallest inked ascent (Segoe
    // Print's, 1.2476 em at 9.5 pt) where the line's box was the largest
    // run's (Times New Roman 10 pt); with no margin under it the line fell
    // below the row's floor and was not painted.
    let cell = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="20"/></w:rPr><w:t>A</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Segoe Print" w:hAnsi="Segoe Print"/><w:sz w:val="19"/></w:rPr><w:t>B</w:t></w:r></w:p>"#;
    let docx = cell_docx(cell, "Times New Roman", 20, NO_NUMBERING);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 1, "the cell keeps its line: {ys:?}");
}

#[test]
fn a_cell_line_of_script_its_face_lacks_steps_as_the_body_line_does() {
    // PR #364 review: a cell line measured its runs in the face they ask
    // for, where the body measures them in the face that paints them
    // (`Layout::line_face_metrics`, `ink_pieces`): Chinese, Thai,
    // Devanagari or Hebrew text in a face without those glyphs falls down
    // the script cascade. A cell steps that line as the body does.
    for text in ["中文字", "ภาษาไทย", "हिन्दी", "עברית"] {
        let paras =
            format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p><w:p><w:r><w:t>x</w:t></w:r></w:p>");
        let pitch = |docx: Vec<u8>| {
            let ys = embedded_fonts_only(|| first_page_baselines(&docx));
            assert_eq!(ys.len(), 2, "{text}: two lines: {ys:?}");
            ys[0] - ys[1]
        };
        let body = pitch(normal_style_docx(&paras, "Courier New", 24));
        let cell = pitch(cell_docx(&paras, "Courier New", 24, NO_NUMBERING));
        assert!(
            (body - cell).abs() < 0.02,
            "{text}: the cell steps {cell}, the body {body}"
        );
    }
}

#[test]
fn the_tallest_cell_face_does_not_depend_on_the_runs_order() {
    // PR #364 review: a tolerance compare is not transitive. Three faces
    // whose lines lie 0.0008 pt apart tie pairwise with their neighbours
    // but not end to end, and a fold over them picked a different face as
    // the runs were reordered.
    let faces = [(12.0, 9.0), (12.0008, 8.0), (12.0016, 7.0)];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let picks: Vec<usize> = orders
        .iter()
        .map(|order| {
            order
                .iter()
                .copied()
                .reduce(|a, b| {
                    if cell_measure::line_outranks(faces[b], faces[a]) {
                        b
                    } else {
                        a
                    }
                })
                .unwrap()
        })
        .collect();
    assert!(
        picks.iter().all(|&p| p == picks[0]),
        "one face whatever the order: {picks:?}"
    );
}
