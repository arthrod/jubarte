// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! #174 — behind a block both documents keep, a replaced tail still reads
//! as the revised document on Accept All and as the original on Reject All,
//! empty paragraphs included.
//!
//! Base is a kept block (a paragraph, a simple or complex field, a table)
//! followed by three deleted paragraphs. Next keeps that block where it
//! stands in a body of about fifty inserted paragraphs, two tables and a
//! numbered heading, and closes on an empty paragraph. Straight out of the
//! comparer every probe below round-trips exactly. The Word-shape passes
//! then broke the invariant six ways:
//!
//! - the revision's closing empty paragraph was dropped (`strip_trailing_empty_pure_ins`),
//!   in every probe;
//! - the deleted title was folded into the numbered heading across the kept
//!   block (`fold_midstream_demo_title_into_numbered_heading…`), so Reject
//!   All put it before the kept field and the kept paragraph;
//! - inserted blocks moved across a deleted paragraph whose mark Accept All
//!   keeps (`reorder_replaced_blocks`, `merge_replaced_paragraphs_in`), which
//!   moved next's empty paragraphs with them;
//! - an insertion was peeled out of a paragraph whose mark is kept
//!   (`peel_trailing_ins_from_mix_into_following_pure_del`), which split the
//!   numbered heading across two paragraphs.
//!
//! The probes are the adversarial review of #172's (`results-head-normalized.json`).

use std::io::{Cursor, Read};

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::compare_documents_with_settings;
use jubarte::namespaces::W;
use jubarte::revision_processor::{accept_revisions_document, reject_revisions_document};
use jubarte::xmllinq::{Dom, NodeId};

use crate::common::docx::{self, para};

/// Base's tail: a short heading, then two longer paragraphs.
const TAIL: [&str; 3] = [
    "Heading 4 Right Italic Demo",
    "Heading 4 style with right alignment and italic formatting.",
    "This creates unique stylized subheadings for document sections.",
];

/// Next's opening paragraphs, around its two tables; the sixth is its first
/// numbered heading.
const OPENING: [&str; 8] = [
    "eigenpal/docx-editor",
    "Project Charter & Contributor Agreement",
    "",
    "An open-source WYSIWYG .docx editor for React.",
    "",
    "1. What this is",
    "Most editors serialise to HTML and back.",
    "",
];

/// Where the kept block stands in next's body: after its first numbered
/// heading in the text, field, complex-field and `table-8` probes, and
/// after `Contributor guideline paragraph number 17` in `table-20`.
const EIGHTH: usize = 8;
const TWENTIETH: usize = 20;

/// A small table.
fn table() -> String {
    let rows = [["Step", "Task"], ["1", "Sign NDA"], ["2", "Setup laptop"]];
    let rows: String = rows
        .iter()
        .map(|row| {
            let cells: String = row
                .iter()
                .map(|cell| format!("<w:tc>{}</w:tc>", para(cell)))
                .collect();
            format!("<w:tr>{cells}</w:tr>")
        })
        .collect();
    format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid/>{rows}</w:tbl>"
    )
}

/// A paragraph the field result reads from, once the field is updated.
const FIELD_RESULT: &str = "November 25, 2026";

/// A simple field: one `w:fldSimple`.
fn field() -> String {
    format!(
        "<w:p><w:fldSimple w:instr=\" DATE \"><w:r><w:t>{FIELD_RESULT}</w:t></w:r></w:fldSimple></w:p>"
    )
}

/// A complex field: `fldChar` begin, instruction, separator, result, end.
fn complex_field() -> String {
    format!(
        "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText> DATE </w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>\
         <w:r><w:t>{FIELD_RESULT}</w:t></w:r>\
         <w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>"
    )
}

/// Next: its title, the opening around the two tables, more paragraphs, a
/// closing empty paragraph, and `kept` inserted at `at`.
fn next(kept: &str, at: usize) -> Vec<u8> {
    let mut blocks: Vec<String> = vec![para("file_146.docx")];
    blocks.extend(OPENING[..4].iter().map(|line| para(line)));
    blocks.push(table());
    blocks.extend(OPENING[4..].iter().map(|line| para(line)));
    blocks.push(table());
    blocks.extend((9..44).map(|i| {
        para(&format!(
            "Contributor guideline paragraph number {i} of the charter."
        ))
    }));
    blocks.push(para(""));
    blocks.insert(at, kept.to_string());
    docx::docx(&blocks.concat())
}

/// Base: the kept block, then the tail.
fn original(kept: &str) -> Vec<u8> {
    let tail: String = TAIL.iter().map(|line| para(line)).collect();
    docx::docx(&format!("{kept}{tail}"))
}

/// The redline of `original` against `revised` in `mode`.
fn redline(original: &[u8], revised: &[u8], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(original, revised, &WmlComparerSettings::new(mode))
        .expect("the compare succeeds")
}

/// One XML part of a package.
fn part(docx: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(docx.to_vec())).unwrap();
    let mut text = String::new();
    zip.by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// `xml` parsed, with its root element.
fn parse(xml: &str) -> (Dom, NodeId) {
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(xml);
    let root = dom.root(document).expect("a root element");
    (dom, root)
}

/// The `w:t` and `w:delText` under `node`, in order.
fn text(dom: &Dom, node: NodeId) -> String {
    dom.descendants(node, None)
        .into_iter()
        .filter(|&n| dom.name_is(n, &W::t()) || dom.name_is(n, &W::del_text()))
        .map(|n| dom.value(n))
        .collect()
}

/// The text of each body paragraph and table cell paragraph under `root`,
/// in order, empty paragraphs included.
fn texts(dom: &Dom, root: NodeId) -> Vec<String> {
    let body = dom.element(root, &W::body()).expect("a body");
    dom.elements(body, None)
        .into_iter()
        .filter(|&b| dom.name_is(b, &W::p()) || dom.name_is(b, &W::tbl()))
        .flat_map(|b| {
            if dom.name_is(b, &W::tbl()) {
                dom.descendants(b, Some(&W::p()))
            } else {
                vec![b]
            }
        })
        .map(|p| text(dom, p))
        .collect()
}

/// A source's paragraph texts as [`texts`] reads them.
fn source(docx: &[u8]) -> Vec<String> {
    let (dom, root) = parse(&part(docx, "word/document.xml"));
    texts(&dom, root)
}

/// Accepting the redline reads `revised`, rejecting it `original`, down to
/// the empty paragraphs, and the package is Word-valid.
fn assert_round_trip(original: &[u8], revised: &[u8], mode: CompareMode) {
    let (expected_rejected, expected_accepted) = (source(original), source(revised));
    assert!(
        expected_accepted.last().is_some_and(String::is_empty),
        "the revision closes on an empty paragraph"
    );
    let out = redline(original, revised, mode);
    crate::common::validity::assert_word_valid_package(&out);
    let (mut dom, root) = parse(&part(&out, "word/document.xml"));
    let accepted = accept_revisions_document(&mut dom, root);
    assert_eq!(
        texts(&dom, accepted),
        expected_accepted,
        "{mode:?}: Accept All"
    );
    let (mut dom, root) = parse(&part(&out, "word/document.xml"));
    let rejected = reject_revisions_document(&mut dom, root);
    assert_eq!(
        texts(&dom, rejected),
        expected_rejected,
        "{mode:?}: Reject All"
    );
}

/// `field-8`, `word-windows`: Reject All put the deleted title before the
/// retained field, and Accept All lost the revision's closing paragraph.
#[test]
fn m174_word_windows_keeps_the_deleted_title_after_a_simple_field() {
    let kept = field();
    assert_round_trip(
        &original(&kept),
        &next(&kept, EIGHTH),
        CompareMode::WordWindows,
    );
}

/// `complex-field-8`, `word-windows`: the same, behind a complex field.
#[test]
fn m174_word_windows_keeps_the_deleted_title_after_a_complex_field() {
    let kept = complex_field();
    assert_round_trip(
        &original(&kept),
        &next(&kept, EIGHTH),
        CompareMode::WordWindows,
    );
}

/// `text-8`, `word-windows`: the same, behind a kept paragraph.
#[test]
fn m174_word_windows_keeps_the_deleted_title_after_a_kept_paragraph() {
    let kept = para("UNCHANGED ANCHOR");
    assert_round_trip(
        &original(&kept),
        &next(&kept, EIGHTH),
        CompareMode::WordWindows,
    );
}

/// `table-20`, `word`: Accept All moved next's empty paragraphs around the
/// first numbered heading and lost two paragraphs.
#[test]
fn m174_word_keeps_nexts_empty_paragraphs_around_the_numbered_heading() {
    let kept = table();
    assert_round_trip(&original(&kept), &next(&kept, TWENTIETH), CompareMode::Word);
}

/// `table-20`, `word-windows`: the same in Windows Word's order, one empty
/// paragraph displaced and the closing one lost.
#[test]
fn m174_word_windows_keeps_nexts_empty_paragraphs_around_the_numbered_heading() {
    let kept = table();
    assert_round_trip(
        &original(&kept),
        &next(&kept, TWENTIETH),
        CompareMode::WordWindows,
    );
}

/// `table-8`, `word-windows`: Accept All split the numbered heading across
/// two paragraphs ahead of next's second table.
#[test]
fn m174_word_windows_keeps_the_numbered_heading_whole() {
    let kept = table();
    assert_round_trip(
        &original(&kept),
        &next(&kept, EIGHTH),
        CompareMode::WordWindows,
    );
}

/// A paired final mark is not an independent empty original paragraph.
/// The corpus sweep caught an over-broad crossing guard on this shape.
#[test]
fn m174_word_windows_preserves_the_paired_nonempty_story_close() {
    let original = docx::docx(
        &(0..6)
            .map(|i| para(&format!("Original clause {i} about apples.")))
            .collect::<String>(),
    );
    let revised = docx::docx(
        &(0..20)
            .map(|i| para(&format!("Revised obligation {i} concerning zebras.")))
            .collect::<String>(),
    );
    let out = redline(&original, &revised, CompareMode::WordWindows);
    crate::common::validity::assert_word_valid_package(&out);
    let (mut dom, root) = parse(&part(&out, "word/document.xml"));
    let accepted = accept_revisions_document(&mut dom, root);
    assert_eq!(texts(&dom, accepted), source(&revised));
    let (mut dom, root) = parse(&part(&out, "word/document.xml"));
    let rejected = reject_revisions_document(&mut dom, root);
    assert_eq!(texts(&dom, rejected), source(&original));
}
