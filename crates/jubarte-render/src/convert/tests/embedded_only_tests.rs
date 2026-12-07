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

#[test]
fn an_empty_paragraph_with_a_small_mark_keeps_that_marks_line() {
    // The mark's size is the line's, small or not: a 6 pt mark is a 6.90 pt
    // line (2355/2048 em at 6 pt), not Calibri's 11 pt one.
    let body = "<w:p><w:r><w:t>Above</w:t></w:r></w:p><w:p><w:pPr><w:rPr><w:sz w:val=\"12\"/><w:szCs w:val=\"12\"/></w:rPr></w:pPr></w:p><w:p><w:r><w:t>Below</w:t></w:r></w:p>";
    let docx = normal_style_docx(body, "Times New Roman", 20);
    let ys = embedded_fonts_only(|| first_page_baselines(&docx));
    assert_eq!(ys.len(), 2, "two text lines: {ys:?}");
    let gap = ys[0] - ys[1];
    assert!(
        (gap - 18.40).abs() < 0.02,
        "an 11.50 pt text line and a 6.90 pt empty one are 18.40 pt; got {gap} (ys {ys:?})"
    );
}
