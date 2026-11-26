// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Probing a redline: its parts, one of its stories as a DOM, and what the
//! document reads once every revision is accepted or rejected.
//!
//! [`redline`] compares two packages, [`part`] and [`parse`] open a story of
//! the result, [`text`] reads a node, and [`body_blocks`], [`signs`] and
//! [`sides`] list the body's blocks and which side each takes. [`resolved`]
//! runs a package through the accept and the reject the `jubarte` CLI runs,
//! and [`reading`] is a document as Word reads it, block by block, so that a
//! resolved redline can be compared with the document it should read as
//! ([`views`], [`assert_resolves`]): text alone does not show a paragraph, a
//! row or a table out of place.

use std::io::{Cursor, Read};

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::{
    accept_revisions, compare_documents_with_settings, reject_revisions,
};
use jubarte::namespaces::W;
use jubarte::xmllinq::{Dom, NodeId, XName};

/// The redline of `original` against `revised` in `mode`.
pub fn redline(original: &[u8], revised: &[u8], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(original, revised, &WmlComparerSettings::new(mode))
        .expect("the compare succeeds")
}

/// One XML part of a package, as text.
pub fn part(docx: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(docx.to_vec())).unwrap();
    let mut text = String::new();
    zip.by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// `xml` parsed, with its root element.
pub fn parse(xml: &str) -> (Dom, NodeId) {
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(xml);
    let root = dom.root(document).expect("a root element");
    (dom, root)
}

/// The `w:t` and `w:delText` under `node`, in order.
pub fn text(dom: &Dom, node: NodeId) -> String {
    let mut out = String::new();
    for n in dom.descendants(node, None) {
        if dom.name_is(n, &W::t()) || dom.name_is(n, &W::del_text()) {
            out.push_str(&dom.value(n));
        }
    }
    out
}

/// The `w:t` under `node`, in order.
fn live_text(dom: &Dom, node: NodeId) -> String {
    dom.descendants(node, Some(&W::t()))
        .into_iter()
        .map(|t| dom.value(t))
        .collect()
}

/// The body blocks of a package's main story, in order. A block is a `w:p`
/// or a `w:tbl` directly under `w:body`.
pub fn body_blocks(docx: &[u8]) -> (Dom, Vec<NodeId>) {
    let (dom, root) = parse(&part(docx, "word/document.xml"));
    let body = dom.element(root, &W::body()).expect("a body");
    let blocks = dom
        .elements(body, None)
        .into_iter()
        .filter(|&b| dom.name_is(b, &W::p()) || dom.name_is(b, &W::tbl()))
        .collect();
    (dom, blocks)
}

/// One sign per body block: `+` holds insertions only, `-` deletions only,
/// `*` both, `.` neither. Every `w:ins` and `w:del` under the block counts,
/// a deleted paragraph mark or a deleted row included.
pub fn signs(docx: &[u8]) -> String {
    let (dom, blocks) = body_blocks(docx);
    blocks
        .iter()
        .map(|&b| {
            let has = |name: &XName| !dom.descendants_and_self(b, Some(name)).is_empty();
            match (has(&W::ins()), has(&W::del())) {
                (true, false) => '+',
                (false, true) => '-',
                (true, true) => '*',
                (false, false) => '.',
            }
        })
        .collect()
}

/// Which side each body block takes in the order: `Some(true)` inserted,
/// `Some(false)` deleted, `None` neither. A paragraph stands on its mark,
/// whatever deleted or inserted text it holds: a paragraph whose mark is
/// inserted is an inserted paragraph. A table, and a paragraph without a
/// mark of one kind, go by the revisions under them.
pub fn sides(docx: &[u8]) -> Vec<Option<bool>> {
    let (dom, blocks) = body_blocks(docx);
    blocks
        .iter()
        .map(|&b| {
            let mark = dom
                .element(b, &W::p_pr())
                .and_then(|ppr| dom.element(ppr, &W::r_pr()))
                .and_then(
                    |rpr| match (dom.element(rpr, &W::ins()), dom.element(rpr, &W::del())) {
                        (Some(_), None) => Some(true),
                        (None, Some(_)) => Some(false),
                        _ => None,
                    },
                );
            mark.or_else(|| {
                let has = |name: &XName| !dom.descendants_and_self(b, Some(name)).is_empty();
                match (has(&W::ins()), has(&W::del())) {
                    (true, false) => Some(true),
                    (false, true) => Some(false),
                    _ => None,
                }
            })
        })
        .collect()
}

/// `docx` with every revision accepted, and with every one rejected: the
/// packages `jubarte accept` and `jubarte reject` write.
pub fn resolved(docx: &[u8]) -> (Vec<u8>, Vec<u8>) {
    (
        accept_revisions(docx).expect("accepting the revisions succeeds"),
        reject_revisions(docx).expect("rejecting the revisions succeeds"),
    )
}

/// One block of a document's body.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    /// A paragraph: its text.
    Paragraph(String),
    /// A table: its rows, each row its cells, each cell its paragraphs' texts.
    Table(Vec<Vec<Vec<String>>>),
}

/// The body of `docx` as Word reads it, block by block: [`Block::Paragraph`]
/// and [`Block::Table`] in order. A story that ends on a table shows a
/// final empty pilcrow after it whether or not the file writes that
/// paragraph, so a last empty paragraph after a last table is not read.
pub fn reading(docx: &[u8]) -> Vec<Block> {
    let (dom, root) = parse(&part(docx, "word/document.xml"));
    let body = dom.element(root, &W::body()).expect("a body");
    let mut out: Vec<Block> = Vec::new();
    for block in dom.elements(body, None) {
        if dom.name_is(block, &W::p()) {
            out.push(Block::Paragraph(live_text(&dom, block)));
        } else if dom.name_is(block, &W::tbl()) {
            out.push(Block::Table(table_rows(&dom, block)));
        }
    }
    let ends_on_table = out.len() >= 2
        && matches!(out.last(), Some(Block::Paragraph(text)) if text.is_empty())
        && matches!(out.get(out.len() - 2), Some(Block::Table(_)));
    if ends_on_table {
        out.pop();
    }
    out
}

/// The table's rows, each its cells, each cell its paragraphs' texts.
fn table_rows(dom: &Dom, table: NodeId) -> Vec<Vec<Vec<String>>> {
    dom.elements(table, Some(&W::tr()))
        .into_iter()
        .map(|row| {
            dom.elements(row, Some(&W::tc()))
                .into_iter()
                .map(|cell| {
                    dom.elements(cell, Some(&W::p()))
                        .into_iter()
                        .map(|p| live_text(dom, p))
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// What `docx` reads with every revision accepted, and with every one
/// rejected: the resolved packages, each as [`reading`] shows it.
pub fn views(docx: &[u8]) -> (Vec<Block>, Vec<Block>) {
    let (accepted, rejected) = resolved(docx);
    (reading(&accepted), reading(&rejected))
}

/// Fail unless Accept All reads the redline `docx` as the `revised` document
/// and Reject All as the `original`, paragraph for paragraph and table for
/// table ([`reading`]) of the **body only** (word/document.xml). Headers,
/// footers, footnotes, endnotes, comments and other stories are not
/// compared.
#[track_caller]
pub fn assert_resolves(docx: &[u8], original: &[u8], revised: &[u8], label: &str) {
    let (accepted, rejected) = views(docx);
    assert_eq!(accepted, reading(revised), "{label}: Accept All");
    assert_eq!(rejected, reading(original), "{label}: Reject All");
}
