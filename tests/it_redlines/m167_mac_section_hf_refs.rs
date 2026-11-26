// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! #167 — where `--mode word` (Mac Word 16) puts a redline's header and
//! footer references when the documents have several sections.
//!
//! Read a redline's sections by what ends them: a break only the revision
//! has (an inserted paragraph mark), one only the original has (a deleted
//! paragraph mark), and the body's own `w:sectPr`. Mac Word writes the
//! revision's own references on the section its break ends, the original's
//! own references on the section the original's break ends, and both last
//! stories on the last section, minus a story the section before it already
//! shows. The first section always carries a default header and a default
//! footer. So a revision with one section puts those two on the first
//! section, and a last section that inherits the original's story shows it
//! there once, merged; its first-page stories fill no slot the first section
//! sets and stay on the last section.
//!
//! The shapes are those of the census pairs behind the fix (Mac Word 16's
//! own redlines): p13, p14, p10, p12, p20, p40, the Word probe hs1, and two
//! pairs of the 600-pair release sample (`multi_section × potpourritest`,
//! `docx_lots_of_comments`). `--mode word-windows` keeps its own placement
//! on each.

use std::io::{Cursor, Write};

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::compare_documents_with_settings;
use jubarte::namespaces::{R, W};
use jubarte::opc::{PartFs, Relationships};
use jubarte::xmllinq::{Dom, NodeId};

use crate::common::docx::{self, R_NS, W_NS};
use crate::common::validity::assert_word_valid_package;

const OD_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The header and footer a section's `w:sectPr` references of its own, by
/// `w:type`: `None` is a slot the section leaves to the one before it.
#[derive(Clone, Copy, Default)]
struct Stories {
    header: Option<&'static str>,
    footer: Option<&'static str>,
    first_header: Option<&'static str>,
    first_footer: Option<&'static str>,
}

const NONE: Stories = Stories {
    header: None,
    footer: None,
    first_header: None,
    first_footer: None,
};

/// An ordinary paragraph: no section break.
const PLAIN: Option<Stories> = None;
/// A paragraph whose mark closes a section that references no story.
const BREAK: Option<Stories> = Some(NONE);

fn header(text: &'static str) -> Stories {
    Stories {
        header: Some(text),
        ..NONE
    }
}

fn footer(text: &'static str) -> Stories {
    Stories {
        footer: Some(text),
        ..NONE
    }
}

fn both(header_text: &'static str, footer_text: &'static str) -> Option<Stories> {
    Some(Stories {
        header: Some(header_text),
        footer: Some(footer_text),
        ..NONE
    })
}

/// A section with a default and a first-page header and footer.
fn first_pages(header_text: &'static str, footer_text: &'static str) -> Stories {
    Stories {
        header: Some(header_text),
        footer: Some(footer_text),
        first_header: Some("First page head"),
        first_footer: Some("First page foot"),
    }
}

/// A story's part: whether it is a header, its text and its part name.
type StoryPart = (bool, &'static str, String);

/// The `w:headerReference`/`w:footerReference` of `ty` (`default`, `first`)
/// to a story's part, which is created on first use. A part's index `i` is
/// relationship `rId{tag}{i}`.
fn reference(
    parts: &mut Vec<StoryPart>,
    tag: &str,
    is_header: bool,
    ty: &str,
    text: &'static str,
) -> String {
    let at = match parts.iter().position(|p| p.0 == is_header && p.1 == text) {
        Some(at) => at,
        None => {
            let ordinal = parts.iter().filter(|p| p.0 == is_header).count() + 1;
            let kind = if is_header { "header" } else { "footer" };
            parts.push((is_header, text, format!("word/{kind}{ordinal}.xml")));
            parts.len() - 1
        }
    };
    let kind = if is_header { "header" } else { "footer" };
    format!("<w:{kind}Reference w:type=\"{ty}\" r:id=\"rId{tag}{at}\"/>")
}

/// A `w:sectPr` that references `stories` of its own.
fn sect(parts: &mut Vec<StoryPart>, tag: &str, stories: Stories) -> String {
    let mut refs = String::new();
    for (is_header, ty, text) in [
        (true, "default", stories.header),
        (true, "first", stories.first_header),
        (false, "default", stories.footer),
        (false, "first", stories.first_footer),
    ] {
        if let Some(text) = text {
            refs.push_str(&reference(parts, tag, is_header, ty, text));
        }
    }
    format!(
        "<w:sectPr>{refs}         <w:pgSz w:w=\"12240\" w:h=\"15840\"/>         <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"          w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>"
    )
}

/// A document with one paragraph per `body` entry, in order. `PLAIN` is an
/// ordinary paragraph; a `Stories` closes a section on that paragraph (the
/// paragraph's `w:sectPr` references those stories). `last` are the stories
/// the body's own section references. Every distinct story is its own part.
/// `tag` tells the original's relationships (`O`) from the revision's
/// (`R`), as two documents saved apart would.
fn document(tag: &str, body: &[(&str, Option<Stories>)], last: Stories) -> Vec<u8> {
    let mut parts: Vec<StoryPart> = Vec::new();
    let mut body_xml = String::new();
    for (text, stories) in body {
        match stories {
            None => body_xml.push_str(&docx::para(text)),
            Some(stories) => {
                let run = if text.is_empty() {
                    String::new()
                } else {
                    format!(
                        r#"<w:r><w:t xml:space="preserve">{}</w:t></w:r>"#,
                        docx::esc(text)
                    )
                };
                body_xml.push_str(&format!(
                    "<w:p><w:pPr>{}</w:pPr>{run}</w:p>",
                    sect(&mut parts, tag, *stories)
                ));
            }
        }
    }
    let final_sect = sect(&mut parts, tag, last);
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\"><w:body>{body_xml}{final_sect}</w:body></w:document>"
    );
    let mut overrides = String::from(
        "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>",
    );
    let mut relationships = String::new();
    let mut files: Vec<(&str, String)> = Vec::new();
    // Two documents saved apart never share rsids: the story parts of the
    // original and of the revision differ in bytes even when they read alike.
    let rsid = if tag == "O" { "1A2B3C4D" } else { "5E6F7A8B" };
    for (i, (is_header, text, name)) in parts.iter().enumerate() {
        let kind = if *is_header { "header" } else { "footer" };
        overrides.push_str(&format!(
            "<Override PartName=\"/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>"
        ));
        relationships.push_str(&format!(
            "<Relationship Id=\"rId{tag}{i}\" Type=\"{OD_REL}/{kind}\" Target=\"{}\"/>",
            name.trim_start_matches("word/"),
        ));
        let element = if *is_header { "hdr" } else { "ftr" };
        files.push((
            name.as_str(),
            format!(
                "<w:{element} xmlns:w=\"{W_NS}\"><w:p w:rsidR=\"{rsid}\" w:rsidRDefault=\"{rsid}\"><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:{element}>",
                docx::esc(text)
            ),
        ));
    }
    let content_types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>"
    );
    let package_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{OD_REL}/officeDocument\" Target=\"word/document.xml\"/>\
         </Relationships>"
    );
    let document_rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut put = |name: &str, data: &str| {
        zip.start_file(name, options).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    };
    put("[Content_Types].xml", &content_types);
    put("_rels/.rels", &package_rels);
    put("word/document.xml", &document);
    put("word/_rels/document.xml.rels", &document_rels);
    for (name, xml) in &files {
        put(name, xml);
    }
    zip.finish().unwrap().into_inner()
}

fn redline(original: &[u8], revised: &[u8], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(original, revised, &WmlComparerSettings::new(mode))
        .expect("the compare succeeds")
}

/// What ends a redline's section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// A paragraph mark the redline deletes: a break only the original has.
    Deleted,
    /// A paragraph mark the redline inserts: a break only the revision has.
    Inserted,
    /// A break both documents have.
    Kept,
    /// The body's own `w:sectPr`.
    Final,
}

/// A header/footer story with its revision marks, in document order: what
/// the redline inserts is wrapped in `{+…+}`, what it deletes in `[-…-]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Story(String);

/// `marked` without the text inside every `open…close` range, and without
/// the markers around the text that stays.
fn view(marked: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut rest = marked;
    while let Some(at) = rest.find(open) {
        out.push_str(&rest[..at]);
        rest = &rest[at + open.len()..];
        rest = match rest.find(close) {
            Some(end) => &rest[end + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out.replace("{+", "")
        .replace("+}", "")
        .replace("[-", "")
        .replace("-]", "")
}

impl Story {
    /// What shows once every revision is accepted.
    fn final_view(&self) -> String {
        view(&self.0, "[-", "-]")
    }

    /// What shows once every revision is rejected.
    fn original_view(&self) -> String {
        view(&self.0, "{+", "+}")
    }

    fn inserts(&self) -> bool {
        self.0.contains("{+")
    }

    fn deletes(&self) -> bool {
        self.0.contains("[-")
    }
}

impl std::fmt::Display for Story {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

struct Reference {
    kind: &'static str,
    ty: String,
    /// The story's part in the package.
    part: String,
    story: Story,
}

struct Section {
    end: End,
    refs: Vec<Reference>,
}

impl Section {
    /// The section's references, headers first and default slots before
    /// first-page ones, as `header=default(text) footer=first(text)`, each
    /// with its story's final view.
    fn shown(&self) -> String {
        let mut refs: Vec<&Reference> = self.refs.iter().collect();
        refs.sort_by_key(|r| (r.kind == "footer", r.ty != "default", r.ty.clone()));
        refs.iter()
            .map(|r| format!("{}={}({})", r.kind, r.ty, r.story.final_view()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn reference(&self, kind: &str) -> Option<&Reference> {
        self.refs.iter().find(|r| r.kind == kind)
    }
}

#[derive(Clone, Copy)]
enum Mark {
    None,
    Inserted,
    Deleted,
}

/// The story's text in document order, with its revision marks.
fn text_walk(dom: &Dom, node: NodeId, mark: Mark, out: &mut String) {
    for child in dom.elements(node, None) {
        let Some(name) = dom.name(child) else {
            continue;
        };
        let mark = if name == W::ins() {
            Mark::Inserted
        } else if name == W::del() {
            Mark::Deleted
        } else {
            mark
        };
        if name == W::t() || name == W::del_text() {
            let text = dom.value(child);
            match mark {
                Mark::Inserted => out.push_str(&format!("{{+{text}+}}")),
                Mark::Deleted => out.push_str(&format!("[-{text}-]")),
                Mark::None => out.push_str(&text),
            }
        } else {
            text_walk(dom, child, mark, out);
        }
    }
}

/// The part a `w:headerReference`/`w:footerReference` of the main document
/// `main` resolves to.
fn referenced_part(
    pkg: &PartFs,
    main: &str,
    rels: &Relationships,
    reference: NodeId,
    dom: &Dom,
) -> String {
    let id = dom
        .attribute(reference, &R::id())
        .expect("a relationship id");
    let target = rels
        .items
        .iter()
        .find(|r| r.id == id)
        .map(|r| r.target.as_str())
        .unwrap_or_else(|| panic!("reference {id} resolves"));
    pkg.resolve_rel_target(main, target)
}

/// The story of the part `part`.
fn story(pkg: &PartFs, part: &str) -> Story {
    let xml = pkg
        .part_string(part)
        .unwrap_or_else(|| panic!("story part {part} is in the package"));
    let mut story_dom = Dom::new();
    let document = story_dom.parse_xdocument(&xml);
    let root = story_dom
        .root(document)
        .unwrap_or_else(|| panic!("{part} has a root element"));
    let mut marked = String::new();
    text_walk(&story_dom, root, Mark::None, &mut marked);
    Story(marked)
}

fn references(
    pkg: &PartFs,
    main: &str,
    rels: &Relationships,
    dom: &Dom,
    sect: NodeId,
) -> Vec<Reference> {
    let mut out = Vec::new();
    for reference in dom.elements(sect, None) {
        let Some(name) = dom.name(reference) else {
            continue;
        };
        let kind = if name == W::header_reference() {
            "header"
        } else if name == W::footer_reference() {
            "footer"
        } else {
            continue;
        };
        let part = referenced_part(pkg, main, rels, reference, dom);
        out.push(Reference {
            kind,
            ty: dom
                .attribute(reference, &W::type_())
                .unwrap_or("default")
                .to_string(),
            story: story(pkg, &part),
            part,
        });
    }
    out
}

/// The redline's sections in order, each with what ends it and the stories
/// its references resolve to.
fn sections(docx: &[u8]) -> Vec<Section> {
    let pkg = PartFs::open(docx).expect("the package opens");
    let main = pkg
        .main_document_part()
        .unwrap_or_else(|| "word/document.xml".to_string());
    let xml = pkg.part_string(&main).expect("the main document");
    let rels = pkg.read_rels_for(&main).expect("the main document's rels");
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(&xml);
    let root = dom.root(document).expect("a root element");
    let body = dom
        .element(root, &W::body())
        .expect("the main document has a body");
    let mut out = Vec::new();
    for paragraph in dom.elements(body, Some(&W::p())) {
        let Some(ppr) = dom.element(paragraph, &W::p_pr()) else {
            continue;
        };
        let Some(sect) = dom.element(ppr, &W::sect_pr()) else {
            continue;
        };
        let end = match dom.element(ppr, &W::r_pr()) {
            Some(rpr) if dom.element(rpr, &W::del()).is_some() => End::Deleted,
            Some(rpr) if dom.element(rpr, &W::ins()).is_some() => End::Inserted,
            _ => End::Kept,
        };
        out.push(Section {
            end,
            refs: references(&pkg, &main, rels, &dom, sect),
        });
    }
    if let Some(sect) = dom.element(body, &W::sect_pr()) {
        out.push(Section {
            end: End::Final,
            refs: references(&pkg, &main, rels, &dom, sect),
        });
    }
    out
}

/// The redline's sections, one per line: `[del]`, `[ins]`, `[kept]` or
/// `[end]`, then the stories its references show once accepted.
fn outline(docx: &[u8]) -> String {
    sections(docx)
        .iter()
        .map(|s| {
            let end = match s.end {
                End::Deleted => "del",
                End::Inserted => "ins",
                End::Kept => "kept",
                End::Final => "end",
            };
            format!("[{end}] {}", s.shown())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// p13: two sections without header or footer against one section with both.
fn p13() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[("Alpha one.", PLAIN), ("", BREAK), ("Alpha two.", PLAIN)],
        NONE,
    );
    let revised = document(
        "R",
        &[("Alpha one.", PLAIN), ("Alpha two.", PLAIN)],
        Stories {
            header: Some("Next head"),
            footer: Some("Next foot"),
            ..NONE
        },
    );
    (original, revised)
}

#[test]
fn m167_mac_writes_a_one_section_revisions_stories_on_the_first_section() {
    let (original, revised) = p13();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    assert_eq!(got[0].end, End::Deleted, "{}", outline(&out));
    assert_eq!(
        got[0].shown(),
        "header=default(Next head) footer=default(Next foot)",
        "the first section carries the revision's stories"
    );
    for (kind, text) in [("header", "Next head"), ("footer", "Next foot")] {
        let story = &got[0]
            .reference(kind)
            .expect("the story is referenced")
            .story;
        assert_eq!(story.final_view(), text, "{kind}: {story}");
        assert_eq!(story.original_view(), "", "{kind} is inserted: {story}");
        assert!(story.inserts(), "{kind} is marked inserted: {story}");
    }
    assert!(
        got[1].refs.is_empty(),
        "the last section inherits them:\n{}",
        outline(&out)
    );
    assert_word_valid_package(&out);
}

#[test]
fn m167_mac_accept_and_reject_keep_their_documents() {
    let (original, revised) = p13();
    let out = redline(&original, &revised, CompareMode::Word);
    let accepted = jubarte::document_comparer::accept_revisions(&out).expect("accept");
    let got = sections(&accepted);
    assert_eq!(
        got.len(),
        1,
        "one section once accepted:\n{}",
        outline(&accepted)
    );
    assert_eq!(
        got[0].shown(),
        "header=default(Next head) footer=default(Next foot)",
        "the accepted document is the revision"
    );
    let rejected = jubarte::document_comparer::reject_revisions(&out).expect("reject");
    let got = sections(&rejected);
    assert_eq!(got.len(), 2, "two sections once rejected");
    for section in &got {
        for r in &section.refs {
            assert_eq!(
                r.story.final_view(),
                "",
                "the rejected document shows no header or footer:\n{}",
                outline(&rejected)
            );
        }
    }
}

// p14: two sections, the first with a footer, against one section with one.
fn p14() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(footer("Base foot"))),
            ("Alpha two.", PLAIN),
        ],
        NONE,
    );
    let revised = document(
        "R",
        &[("Alpha one.", PLAIN), ("Alpha two.", PLAIN)],
        footer("Next foot"),
    );
    (original, revised)
}

#[test]
fn m167_mac_leaves_the_last_section_linked_when_the_first_shows_the_merged_story() {
    let (original, revised) = p14();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    assert_eq!(got[0].end, End::Deleted, "{}", outline(&out));
    let first = &got[0]
        .reference("footer")
        .expect("the first section keeps the original's footer, merged")
        .story;
    assert_eq!(first.final_view(), "Next foot", "{first}");
    assert_eq!(first.original_view(), "Base foot", "{first}");
    assert!(
        first.deletes() && first.inserts(),
        "the footer is the original's story merged with the revision's: {first}"
    );
    assert!(
        got[1].refs.is_empty(),
        "the last section shows that same story and inherits it:\n{}",
        outline(&out)
    );
    assert_word_valid_package(&out);
}

// p10: one section with a header against two, the first with both stories.
fn p10() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[("Alpha one.", PLAIN), ("Alpha two.", PLAIN)],
        header("Base head"),
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("", both("Next head", "Next foot")),
            ("Alpha two.", PLAIN),
        ],
        NONE,
    );
    (original, revised)
}

#[test]
fn m167_mac_keeps_the_originals_last_section_story_beside_an_inserted_break() {
    let (original, revised) = p10();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    assert_eq!(got[0].end, End::Inserted, "{}", outline(&out));
    assert_eq!(
        got[0].shown(),
        "header=default(Next head) footer=default(Next foot)",
        "the inserted break carries the revision's stories"
    );
    assert_eq!(got[1].end, End::Final, "{}", outline(&out));
    let last = &got[1]
        .reference("header")
        .expect("the last section keeps the original's header")
        .story;
    assert_eq!(last.original_view(), "Base head", "{last}");
    assert_eq!(
        last.final_view(),
        "Next head",
        "merged with the story the revision's last section shows: {last}"
    );
    assert_word_valid_package(&out);
}

// p20: three sections, each with its own header, against one without.
#[test]
fn m167_mac_keeps_each_original_sections_story_including_the_last() {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(header("First head"))),
            ("Alpha two.", PLAIN),
            ("", Some(header("Second head"))),
            ("Alpha three.", PLAIN),
        ],
        header("Third head"),
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("Alpha two.", PLAIN),
            ("Alpha three.", PLAIN),
        ],
        NONE,
    );
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 3, "{}", outline(&out));
    let ends: Vec<End> = got.iter().map(|s| s.end).collect();
    assert_eq!(ends, vec![End::Deleted, End::Deleted, End::Final]);
    for (section, text) in got.iter().zip(["First head", "Second head", "Third head"]) {
        let story = &section
            .reference("header")
            .unwrap_or_else(|| panic!("each section keeps its own header:\n{}", outline(&out)))
            .story;
        assert_eq!(story.original_view(), text, "{story}");
        assert_eq!(
            story.final_view(),
            "",
            "the revision has no header: {text} is deleted"
        );
    }
    assert_word_valid_package(&out);
}

// p40: the revision's last section references the footer of an earlier
// section of its own.
fn p40() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("Alpha two.", PLAIN),
            ("Alpha three.", PLAIN),
        ],
        NONE,
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("", BREAK),
            ("Alpha two.", PLAIN),
            ("", Some(footer("Page foot"))),
            ("Alpha three.", PLAIN),
        ],
        footer("Page foot"),
    );
    (original, revised)
}

#[test]
fn m167_mac_keeps_the_revisions_last_section_reference_to_an_earlier_story() {
    let (original, revised) = p40();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 3, "{}", outline(&out));
    assert_eq!(got[1].end, End::Inserted, "{}", outline(&out));
    let earlier = got[1].reference("footer").expect("the revision's break");
    assert_eq!(earlier.story.final_view(), "Page foot");
    assert_eq!(got[2].end, End::Final, "{}", outline(&out));
    let last = got[2]
        .reference("footer")
        .expect("the revision's last section keeps its own reference");
    assert_eq!(last.story.final_view(), "Page foot", "{}", last.story);
    assert_eq!(
        last.part, earlier.part,
        "it is the revision's one story, referenced twice"
    );
    assert_word_valid_package(&out);
}

// The control pair `multi_section × potpourritest` of the 600-pair sample:
// three sections with a footer on the first, against one section with a
// default and a first-page header and footer.
fn first_page_stories() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(footer("Base foot"))),
            ("Alpha two.", PLAIN),
            ("", BREAK),
            ("Alpha three.", PLAIN),
        ],
        NONE,
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("Alpha two.", PLAIN),
            ("Alpha three.", PLAIN),
        ],
        first_pages("Next head", "Next foot"),
    );
    (original, revised)
}

#[test]
fn m167_mac_keeps_a_one_section_revisions_first_page_stories_on_the_last_section() {
    let (original, revised) = first_page_stories();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 3, "{}", outline(&out));
    assert_eq!(got[0].end, End::Deleted, "{}", outline(&out));
    assert_eq!(
        got[0].shown(),
        "header=default(Next head) footer=default(Next foot)",
        "the first section takes the default header and footer"
    );
    assert_eq!(got[1].shown(), "", "{}", outline(&out));
    assert_eq!(got[2].end, End::Final, "{}", outline(&out));
    assert_eq!(
        got[2].shown(),
        "header=first(First page head) footer=first(First page foot)",
        "the first-page stories fill no slot the first section sets: they \
         stay on the last section"
    );
    assert_word_valid_package(&out);
}

// The control pairs `docx_lots_of_comments` of the 600-pair sample: the same
// story on a break both documents have, and none on the last section.
fn kept() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(header("Same head"))),
            ("Alpha two.", PLAIN),
        ],
        NONE,
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(header("Same head"))),
            ("Alpha two, changed.", PLAIN),
        ],
        NONE,
    );
    (original, revised)
}

#[test]
fn m167_mac_last_section_inherits_an_unchanged_story_an_earlier_section_shows() {
    let (original, revised) = kept();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    assert_eq!(got[0].end, End::Kept, "{}", outline(&out));
    assert_eq!(got[0].shown(), "header=default(Same head)");
    assert!(
        got[1].refs.is_empty(),
        "the last section inherits the story the kept break shows:\n{}",
        outline(&out)
    );
    assert_word_valid_package(&out);
}

// The revision's own section carries a story that reads like the original's
// (census p12: an empty even-page header on each). It is another story, and
// the last section keeps the original's.
fn same_words() -> (Vec<u8>, Vec<u8>) {
    let original = document(
        "O",
        &[("Alpha one.", PLAIN), ("Alpha two.", PLAIN)],
        header("Same head"),
    );
    let revised = document(
        "R",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(header("Same head"))),
            ("Alpha two.", PLAIN),
        ],
        NONE,
    );
    (original, revised)
}

#[test]
fn m167_mac_keeps_the_originals_story_beside_an_inserted_break_that_reads_alike() {
    let (original, revised) = same_words();
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    assert_eq!(got[0].end, End::Inserted, "{}", outline(&out));
    assert_eq!(got[0].shown(), "header=default(Same head)");
    let last = &got[1]
        .reference("header")
        .expect("the last section keeps the original's story")
        .story;
    assert_eq!(last.final_view(), "Same head", "{}", last);
    assert_eq!(last.original_view(), "Same head", "{}", last);
    assert_word_valid_package(&out);
}

// Word probe hs1: the original's last section has a header of its own.
#[test]
fn m167_mac_keeps_a_deleted_breaks_header_unmarked_when_the_last_has_its_own() {
    let original = document(
        "O",
        &[
            ("Alpha one.", PLAIN),
            ("", Some(header("First head"))),
            ("Alpha two.", PLAIN),
        ],
        header("Second head"),
    );
    let revised = document(
        "R",
        &[("Alpha one.", PLAIN), ("Alpha two.", PLAIN)],
        header("Bravo head"),
    );
    let out = redline(&original, &revised, CompareMode::Word);
    let got = sections(&out);
    assert_eq!(got.len(), 2, "{}", outline(&out));
    let first = &got[0].reference("header").expect("one").story;
    assert_eq!(
        first.0, "First head",
        "the first section's header stays as it was"
    );
    let last = &got[1]
        .reference("header")
        .expect("the last keeps one")
        .story;
    assert_eq!(last.original_view(), "Second head", "{last}");
    assert_eq!(last.final_view(), "Bravo head", "{last}");
}

#[test]
fn m167_a_single_section_keeps_the_revised_stories_on_both_platforms() {
    let original = document("O", &[("Alpha one.", PLAIN)], NONE);
    let revised = document("R", &[("Alpha one.", PLAIN)], header("Next head"));
    for mode in [CompareMode::Word, CompareMode::WordWindows] {
        let out = redline(&original, &revised, mode);
        let got = sections(&out);
        assert_eq!(got.len(), 1, "{mode:?}: {}", outline(&out));
        assert_eq!(got[0].shown(), "header=default(Next head)", "{mode:?}");
    }
}

#[test]
fn m167_word_windows_keeps_its_own_placement() {
    for (name, pair) in [
        ("p13", p13()),
        ("p14", p14()),
        ("p10", p10()),
        ("p40", p40()),
        ("first pages", first_page_stories()),
        ("kept", kept()),
        ("same words", same_words()),
    ] {
        let (original, revised) = pair;
        let out = redline(&original, &revised, CompareMode::WordWindows);
        assert_eq!(
            outline(&out),
            windows_outline(name),
            "{name} on Windows Word"
        );
        assert_word_valid_package(&out);
    }
}

/// `--mode word-windows`'s placement, as it was before #167 moved the Mac
/// one: the revision's stories on the last section, the original's own
/// story left off the last section when an earlier one sets the slot, and
/// no copy of a story an earlier section of the revision already brought.
fn windows_outline(name: &str) -> &'static str {
    match name {
        "p13" => "[del] \n[end] header=default(Next head) footer=default(Next foot)",
        "p14" => "[del] footer=default(Next foot)\n[end] footer=default(Next foot)",
        "p10" => "[ins] header=default(Next head) footer=default(Next foot)\n[end] ",
        "p40" => "[ins] \n[ins] footer=default(Page foot)\n[end] ",
        "first pages" => {
            "[del] footer=default(Next foot)\n[del] \n[end] header=default(Next head) \
             header=first(First page head) footer=default(Next foot) \
             footer=first(First page foot)"
        }
        "kept" => "[kept] header=default(Same head)\n[end] ",
        "same words" => "[ins] header=default(Same head)\n[end] ",
        _ => unreachable!(),
    }
}
