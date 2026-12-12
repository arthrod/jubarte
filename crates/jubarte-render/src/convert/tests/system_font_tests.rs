// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-License-Identifier: Apache-2.0

//! The machine's own fonts (#439): the registry's two sources, a
//! collection's faces, the families a document asks for, and the program
//! a run is measured on.

use super::registered_font_tests::{docx_with_family, liberation, report_row};
use super::*;
use std::io::{Cursor, Write};
use std::sync::Arc;

/// A collection of the given faces: the header, the offsets, and each
/// face's own directory and tables.
///
/// The face directories of a collection hold absolute offsets, as the
/// OpenType specification says.
fn collection(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(parts.len() as u32).to_be_bytes());
    let header_len = 12 + 4 * parts.len();
    let mut offsets = Vec::new();
    let mut body = Vec::new();
    for part in parts {
        let count = usize::from(u16::from_be_bytes([part[4], part[5]]));
        let dir_len = 12 + 16 * count;
        let face_start = header_len + body.len();
        let mut dir = part[..dir_len].to_vec();
        let mut data = Vec::new();
        for index in 0..count {
            let record = 12 + 16 * index;
            let offset = u32::from_be_bytes([
                part[record + 8],
                part[record + 9],
                part[record + 10],
                part[record + 11],
            ]) as usize;
            let length = u32::from_be_bytes([
                part[record + 12],
                part[record + 13],
                part[record + 14],
                part[record + 15],
            ]) as usize;
            let at = (face_start + dir_len + data.len()) as u32;
            dir[record + 8..record + 12].copy_from_slice(&at.to_be_bytes());
            data.extend_from_slice(&part[offset..offset + length]);
            while data.len() % 4 != 0 {
                data.push(0);
            }
        }
        offsets.push(face_start as u32);
        body.extend_from_slice(&dir);
        body.extend_from_slice(&data);
    }
    for offset in offsets {
        out.extend_from_slice(&offset.to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

/// The PostScript name a program carries.
fn postscript_name(bytes: &[u8]) -> String {
    let face = ttf_parser::Face::parse(bytes, 0).expect("a program");
    face.names()
        .into_iter()
        .find(|name| {
            name.name_id == ttf_parser::name_id::POST_SCRIPT_NAME && name.to_string().is_some()
        })
        .and_then(|name| name.to_string())
        .expect("a PostScript name")
}

/// A copy of the program whose name table says `name` is its family.
fn renamed_family(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let count = usize::from(u16::from_be_bytes([out[4], out[5]]));
    let mut table = None;
    for index in 0..count {
        let record = 12 + 16 * index;
        if &out[record..record + 4] == b"name" {
            let offset = u32::from_be_bytes([
                out[record + 8],
                out[record + 9],
                out[record + 10],
                out[record + 11],
            ]) as usize;
            table = Some(offset);
            break;
        }
    }
    let offset = table.expect("the program has a name table");
    let records = usize::from(u16::from_be_bytes([out[offset + 2], out[offset + 3]]));
    let strings = usize::from(u16::from_be_bytes([out[offset + 4], out[offset + 5]]));
    let wanted: Vec<u16> = name.encode_utf16().collect();
    let mut renamed = false;
    for index in 0..records {
        let record = offset + 6 + 12 * index;
        let id = u16::from_be_bytes([out[record + 6], out[record + 7]]);
        let platform = u16::from_be_bytes([out[record], out[record + 1]]);
        if (id != 1 && id != 16) || (platform != 0 && platform != 3) {
            continue;
        }
        let length = usize::from(u16::from_be_bytes([out[record + 8], out[record + 9]]));
        let at = offset
            + strings
            + usize::from(u16::from_be_bytes([out[record + 10], out[record + 11]]));
        if length < wanted.len() * 2 {
            continue;
        }
        for (index, unit) in wanted.iter().enumerate() {
            out[at + 2 * index..at + 2 * index + 2].copy_from_slice(&unit.to_be_bytes());
        }
        out[record + 8..record + 10].copy_from_slice(&((wanted.len() * 2) as u16).to_be_bytes());
        renamed = true;
    }
    assert!(renamed, "the program's name table names a family");
    out
}

/// A package with the given parts, a header and the document's
/// relationships.
fn package(parts: &[(&str, &str)]) -> Vec<u8> {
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
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        z.start_file("word/_rels/document.xml.rels", opt).unwrap();
        z.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/></Relationships>"#,
        )
        .unwrap();
        for (name, text) in parts {
            z.start_file(*name, opt).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    buf
}

/// The families a document asks for are the ones a page can be painted
/// in: the font table's rows and their alt names, the runs, the styles
/// and the other stories.
#[test]
fn the_families_a_document_asks_for_are_listed() {
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii="Verdana" w:hAnsi="Verdana"/></w:rPr><w:t>HELLO</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#;
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:styleId="Heading1"><w:rPr><w:rFonts w:ascii="Georgia" w:hAnsi="Georgia"/><w:b/></w:rPr></w:style></w:styles>"#;
    let table = r#"<?xml version="1.0"?><w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:font w:name="Calibri"><w:altName w:val="Carlito"/><w:family w:val="swiss"/></w:font></w:fonts>"#;
    let header = r#"<?xml version="1.0"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/></w:rPr><w:t>H</w:t></w:r></w:p></w:hdr>"#;
    let docx = package(&[
        ("word/document.xml", document),
        ("word/styles.xml", styles),
        ("word/fontTable.xml", table),
        ("word/header1.xml", header),
    ]);
    let needs = super::document_font_families(&docx).expect("the families");
    let families: Vec<&str> = needs.iter().map(|need| need.family.as_str()).collect();
    for family in ["Calibri", "Carlito", "Verdana", "Georgia", "Symbol"] {
        assert!(
            families.contains(&family),
            "{family} is asked for: {families:?}"
        );
    }
    // The style the document asks in bold is asked in bold.
    let bold = needs
        .iter()
        .find(|need| need.family == "Georgia")
        .expect("Georgia");
    assert!(bold.bold && !bold.italic, "{bold:?}");
}

/// A collection holds several families: the face the index names is the
/// one the registry holds, and a program of its own.
#[test]
fn a_registered_face_of_a_collection_is_the_face_the_index_names() {
    let ttc = collection(&[
        &liberation("LiberationSans-Regular.ttf"),
        &liberation("LiberationSans-Bold.ttf"),
    ]);
    assert_eq!(ttf_parser::fonts_in_collection(&ttc), Some(2));
    crate::registered::clear_registered_fonts();
    crate::registered::register_font_at(
        "Liberation Sans",
        true,
        false,
        Arc::from(ttc.clone()),
        crate::registered::FontSource::System,
        1,
    )
    .expect("the collection's bold face");
    let faces = crate::registered::registered_faces("Liberation Sans");
    let bold = faces.iter().find(|face| face.bold).expect("the bold face");
    assert_eq!(postscript_name(&bold.bytes), "LiberationSans-Bold");
    // The PDF writer embeds one program, not a collection.
    assert!(ttf_parser::Face::parse(&bold.bytes, 0).is_ok());
    assert_ne!(bold.bytes.len(), ttc.len());
    crate::registered::clear_registered_fonts();
}

/// The pack's face answers where the engine's own program would, and the
/// machine's own face answers before the pack's, whichever order the two
/// were registered in.
#[test]
fn the_machine_s_own_face_answers_before_the_pack_s() {
    font::with_scope(font::FontScope::HERMETIC, || {
        let docx = docx_with_family("Arial");
        // The pack's face answers where the engine's own program would.
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "Arial",
            false,
            false,
            liberation("LiberationMono-Regular.ttf"),
        )
        .expect("the pack's face");
        let row = report_row(&docx, "Arial");
        assert_eq!(row.physical, "LiberationMono", "the pack's face: {row:?}");
        // The machine's own face answers before the pack's, whichever
        // order the two were registered in.
        for machine_first in [true, false] {
            crate::registered::clear_registered_fonts();
            let pack = (
                liberation("LiberationMono-Regular.ttf"),
                crate::registered::FontSource::Pack,
            );
            let machine = (
                liberation("LiberationSerif-Regular.ttf"),
                crate::registered::FontSource::System,
            );
            let (first, second) = if machine_first {
                (&machine, &pack)
            } else {
                (&pack, &machine)
            };
            crate::registered::register_font_at(
                "Arial",
                false,
                false,
                Arc::from(first.0.clone()),
                first.1,
                0,
            )
            .expect("the first face");
            crate::registered::register_font_at(
                "Arial",
                false,
                false,
                Arc::from(second.0.clone()),
                second.1,
                0,
            )
            .expect("the second face");
            let row = report_row(&docx, "Arial");
            assert_eq!(
                row.physical, "LiberationSerif",
                "the machine's own face (machine first: {machine_first}): {row:?}"
            );
        }
        crate::registered::clear_registered_fonts();
    });
}

/// The machine's own face of a family is that family's face, and so is a
/// pack's face whose program is the family: the run is measured on that
/// program, and not on the family's advances.
#[test]
fn a_machine_face_of_the_family_is_measured_on_its_own_program() {
    font::with_scope(font::FontScope::HERMETIC, || {
        let program = renamed_family(&liberation("LiberationSans-Regular.ttf"), "MS Mincho");
        let table = super::font_table::FontTable::default();
        let width_of = || {
            let mut embedded = font::EmbeddedFonts::new();
            font::add_installed_faces(
                &mut embedded,
                &table,
                &["MS Mincho".to_string()],
                &["MS Mincho".to_string()],
                false,
            );
            let fonts = Fonts::for_document(Box::leak(Box::new(embedded)));
            let face = fonts.get(fonts.resolve("MS Mincho", false, false));
            face.width_pt("A", 11.0)
        };
        // The machine's own face: the program measures the run, and MS
        // Mincho's half an em advance is not the program's.
        crate::registered::clear_registered_fonts();
        crate::registered::register_font_at(
            "MS Mincho",
            false,
            false,
            Arc::from(program.clone()),
            crate::registered::FontSource::System,
            0,
        )
        .expect("the machine's own face");
        let width = width_of();
        assert!(
            (width - 7.34).abs() < 0.15,
            "the machine's own program measures the run: {width} pt"
        );
        // The pack's face of another family stands in for the family: it
        // takes the family's advances, as Word lays the family out.
        crate::registered::clear_registered_fonts();
        crate::registered::register_font(
            "MS Mincho",
            false,
            false,
            liberation("LiberationSans-Regular.ttf"),
        )
        .expect("the pack's stand-in");
        let width = width_of();
        assert!(
            (width - 5.5).abs() < 0.1,
            "the pack's stand-in takes the family's advances: {width} pt"
        );
        // The pack's face whose program is the family (the pack's Lato for
        // Lato) is that family's face, as the machine's own is: the run is
        // measured on its program.
        crate::registered::clear_registered_fonts();
        crate::registered::register_font("MS Mincho", false, false, program.clone())
            .expect("the pack's own face of the family");
        let width = width_of();
        assert!(
            (width - 7.34).abs() < 0.15,
            "the pack's program of the family measures the run: {width} pt"
        );
        crate::registered::clear_registered_fonts();
    });
}

#[test]
fn the_policy_of_a_linux_machine_is_the_native_one() {
    let env = FontEnvironment {
        home: Some("/home/user".to_string()),
        platform: Some("linux".to_string()),
        ..FontEnvironment::default()
    };
    let policy = font_search_policy("DejaVu Sans", true, &env);
    // The roots fontconfig lists, in the native build's order.
    assert_eq!(
        policy.dir_roots,
        vec![
            std::path::PathBuf::from("/usr/share/fonts"),
            std::path::PathBuf::from("/usr/local/share/fonts"),
            std::path::PathBuf::from("/home/user/.local/share/fonts"),
            std::path::PathBuf::from("/home/user/.fonts"),
        ]
    );
    // The walk's bounds travel with the policy: the npm build walks the
    // roots as the native build walks them.
    assert_eq!(policy.dir_depth, 8);
    assert_eq!(policy.dir_limit, 4096);
}
