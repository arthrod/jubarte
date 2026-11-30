// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! #310: a redline carries what Word writes into every package it saves,
//! whatever its inputs left out.
//!
//! Both Words' redlines of a pair whose stylesheet defines only `Normal` and
//! a paragraph style (Mac Word 16 through `word_redline.py`, Windows Word
//! 2024 through the Word endpoint, 2026-11-29) add the three other implied
//! defaults right after `Normal` (`DefaultParagraphFont`, `TableNormal`,
//! `NoList`), each Word's own definition. Both stamp a
//! `w14:paraId` and a `w14:textId` on every `w:p` and `w:tr` of the body.
//! Word opens the inputs without them, so neither shape is Word-fatal; the
//! redline still carries them, as Word's does, and docx-validate passes it.

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::compare_documents_with_settings;
use jubarte::namespaces::{MC, W, W14};
use jubarte::xmllinq::Dom;

use crate::common::docx::{self, Part, W_NS};

const STYLES_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const STYLES_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";

const IMPLIED: [(&str, &str, &str); 3] = [
    (
        "character",
        "DefaultParagraphFont",
        "Default Paragraph Font",
    ),
    ("table", "TableNormal", "Normal Table"),
    ("numbering", "NoList", "No List"),
];

fn table(value: &str) -> String {
    let cell = |text: &str| {
        format!(
            r#"<w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#
        )
    };
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl><w:p/>"#,
        cell("Item"),
        cell(value)
    )
}

/// Normal and Clause alone, as the inputs of #307/#310 carry them; `extra`
/// is spliced in after Normal.
fn styles(extra: &str) -> String {
    format!(
        r#"<w:styles xmlns:w="{W_NS}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{extra}<w:style w:type="paragraph" w:styleId="Clause"><w:name w:val="Clause"/><w:basedOn w:val="Normal"/></w:style></w:styles>"#
    )
}

fn package(styles_xml: &str, value: &str, first_paragraph: &str) -> Vec<u8> {
    let body = format!(
        r#"{first_paragraph}<w:p><w:pPr><w:pStyle w:val="Clause"/></w:pPr><w:r><w:t xml:space="preserve">The fee is {value} dollars.</w:t></w:r></w:p>{}"#,
        table(value)
    );
    docx::docx_with(
        &body,
        &[Part {
            name: "word/styles.xml",
            content_type: STYLES_CT,
            rel_type: STYLES_REL,
            xml: styles_xml,
        }],
    )
}

fn pair(styles_xml: &str, first_paragraph: &str) -> (Vec<u8>, Vec<u8>) {
    (
        package(styles_xml, "ten", first_paragraph),
        package(styles_xml, "twenty", first_paragraph),
    )
}

fn redline(original: &[u8], revised: &[u8], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(original, revised, &WmlComparerSettings::new(mode))
        .expect("the compare succeeds")
}

fn part(docx: &[u8], name: &str) -> String {
    docx::part_string(docx, name).unwrap_or_else(|| panic!("{name} is in the package"))
}

/// The styles in document order: (type, id, w:default, name).
fn style_list(docx: &[u8]) -> Vec<(String, String, Option<String>, Option<String>)> {
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(&part(docx, "word/styles.xml"));
    let root = dom.root(document).expect("w:styles");
    dom.elements(root, Some(&W::name("style")))
        .into_iter()
        .map(|s| {
            let get = |a: &str| dom.attribute(s, &W::name(a)).map(str::to_string);
            let name = dom
                .element(s, &W::name("name"))
                .and_then(|n| dom.attribute(n, &W::val()).map(str::to_string));
            (
                get("type").unwrap_or_default(),
                get("styleId").unwrap_or_default(),
                get("default"),
                name,
            )
        })
        .collect()
}

const MODES: [CompareMode; 2] = [CompareMode::Word, CompareMode::WordWindows];

#[test]
fn the_redline_carries_the_implied_default_styles_after_normal() {
    let (original, revised) = pair(&styles(""), "");
    for mode in MODES {
        let out = redline(&original, &revised, mode);
        let ids: Vec<String> = style_list(&out).into_iter().map(|s| s.1).collect();
        let at = |id: &str| ids.iter().position(|s| s == id);
        let normal = at("Normal").expect("Normal");
        for (k, (kind, id, name)) in IMPLIED.iter().enumerate() {
            assert_eq!(
                at(id),
                Some(normal + 1 + k),
                "{mode:?}: {id} right after Normal, in Word's order: {ids:?}"
            );
            let style = style_list(&out).into_iter().find(|s| &s.1 == id).unwrap();
            assert_eq!(
                (style.0.as_str(), style.2.as_deref(), style.3.as_deref()),
                (*kind, Some("1"), Some(*name)),
                "{mode:?}: {id} is Word's own definition"
            );
        }
        crate::common::validity::assert_word_valid_package(&out);
    }
}

#[test]
fn a_stylesheet_that_defines_them_keeps_its_own() {
    // A custom default table style stands in for TableNormal: Word adds no
    // second default of a type the stylesheet already has.
    let own = r#"<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="table" w:default="1" w:styleId="Grid"><w:name w:val="Grid"/></w:style>"#;
    let (original, revised) = pair(&styles(own), "");
    for mode in MODES {
        let out = redline(&original, &revised, mode);
        let list = style_list(&out);
        let count = |id: &str| list.iter().filter(|s| s.1 == id).count();
        assert_eq!(
            count("DefaultParagraphFont"),
            1,
            "{mode:?}: one DefaultParagraphFont"
        );
        let styles_xml = part(&out, "word/styles.xml");
        let own_dpf = styles_xml
            .split("<w:style ")
            .find(|s| s.contains("w:styleId=\"DefaultParagraphFont\""))
            .unwrap_or_default();
        assert!(
            own_dpf.contains("<w:b"),
            "{mode:?}: its own w:rPr kept: {own_dpf}"
        );
        assert_eq!(
            count("TableNormal"),
            0,
            "{mode:?}: no second default table style"
        );
        assert_eq!(
            count("NoList"),
            1,
            "{mode:?}: NoList is still missing, so it is added"
        );
    }
}

#[test]
fn every_body_paragraph_and_row_gets_a_word_para_id_and_text_id() {
    // The first paragraph already holds one: it is kept, and no stamp repeats it.
    let kept = r#"<w:p xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" w14:paraId="1A2B3C4D" w14:textId="77777777"><w:r><w:t>Stable paragraph.</w:t></w:r></w:p>"#;
    let (original, revised) = pair(&styles(""), kept);
    for mode in MODES {
        let out = redline(&original, &revised, mode);
        let mut dom = Dom::new();
        let document = dom.parse_xdocument(&part(&out, "word/document.xml"));
        let root = dom.root(document).expect("w:document");
        let mut ids = Vec::new();
        for name in [W::p(), W::name("tr")] {
            for node in dom.descendants(root, Some(&name)) {
                let para = dom
                    .attribute(node, &W14::name("paraId"))
                    .unwrap_or_else(|| panic!("{mode:?}: a {name:?} without w14:paraId"));
                let value = u32::from_str_radix(para, 16).expect("eight hex digits");
                assert!(
                    para.len() == 8 && value < 0x8000_0000,
                    "{mode:?}: {para} within Word's bound"
                );
                assert!(
                    dom.attribute(node, &W14::name("textId")).is_some(),
                    "{mode:?}: {para} has a w14:textId"
                );
                ids.push(para.to_ascii_uppercase());
            }
        }
        assert!(
            ids.contains(&"1A2B3C4D".to_string()),
            "{mode:?}: the source's paraId is kept: {ids:?}"
        );
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            ids.len(),
            "{mode:?}: paraIds are unique: {ids:?}"
        );
        let ignorable = dom
            .attribute(root, &MC::name("Ignorable"))
            .unwrap_or_default();
        assert!(
            ignorable.split_whitespace().any(|p| p == "w14"),
            "{mode:?}: mc:Ignorable names w14: {ignorable}"
        );
        crate::common::validity::assert_word_valid_package(&out);
        // Deterministic: the same pair stamps the same ids.
        assert_eq!(
            part(&redline(&original, &revised, mode), "word/document.xml"),
            part(&out, "word/document.xml"),
            "{mode:?}: the stamps are deterministic"
        );
    }
}
