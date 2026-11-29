// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! jandira-tech/jubarte#2552 (CodeRabbit): under `--mode word-windows` a
//! row that gains a cell in the middle marks its extra cell by position.
//! Rejecting a `w:tc` with `w:cellIns` drops the cell and its text, so the
//! mark must never sit on a cell that holds text the original keeps. It
//! does not: the meshed row pairs its cells by position too, as Windows
//! Word does, so the marked cell holds inserted text alone and the cells
//! before it carry their own deletions. Reject All gives the original row
//! back and Accept All the revision's.

use std::io::{Cursor, Read};

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::{
    accept_revisions, compare_documents_with_settings, reject_revisions,
};

use jubarte::namespaces::W;
use jubarte::xmllinq::{Dom, NodeId};

use crate::common::docx;

/// A one-row table of `cells`, each a cell holding one paragraph.
fn row(cells: &[&str]) -> String {
    let tcs: String = cells
        .iter()
        .map(|text| {
            format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr>{}</w:tc>"#,
                docx::para(text)
            )
        })
        .collect();
    let grid: String = cells.iter().map(|_| r#"<w:gridCol w:w="1500"/>"#).collect();
    format!(
        r#"{}<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{tcs}</w:tr></w:tbl>{}"#,
        docx::para("Before the table."),
        docx::para("After the table."),
    )
}

/// `word/document.xml` of a package.
fn document_xml(package: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(package.to_vec())).unwrap();
    let mut text = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Each `w:tc` of the document, as (its live text, its deleted text, whether
/// it carries `w:cellIns`, whether any of its live text is outside a `w:ins`).
fn cells(xml: &str) -> Vec<(String, String, bool, bool)> {
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(xml);
    let root = dom.root(document).expect("a root element");
    let inserted = |dom: &Dom, node: NodeId| {
        let mut at = dom.parent(node);
        while let Some(up) = at {
            if dom.name_is(up, &W::ins()) {
                return true;
            }
            at = dom.parent(up);
        }
        false
    };
    dom.descendants(root, Some(&W::tc()))
        .into_iter()
        .map(|cell| {
            let mut live = String::new();
            let mut deleted = String::new();
            let mut uninserted = false;
            for n in dom.descendants(cell, None) {
                if dom.name_is(n, &W::t()) {
                    live.push_str(&dom.value(n));
                    uninserted |= !inserted(&dom, n);
                } else if dom.name_is(n, &W::del_text()) {
                    deleted.push_str(&dom.value(n));
                }
            }
            let cell_ins = !dom.descendants(cell, Some(&W::cell_ins())).is_empty();
            (live, deleted, cell_ins, uninserted)
        })
        .collect()
}

/// The live text of each cell of the document.
fn texts(package: &[u8]) -> Vec<String> {
    cells(&document_xml(package))
        .into_iter()
        .map(|(live, ..)| live)
        .collect()
}

#[test]
fn a_cell_inserted_mid_row_marks_only_inserted_text_and_both_resolutions_hold() {
    let original = docx::docx(&row(&["PT", "B", "C"]));
    let revised = docx::docx(&row(&["PT", "X", "B", "C"]));
    let compared = compare_documents_with_settings(
        &original,
        &revised,
        &WmlComparerSettings::new(CompareMode::WordWindows),
    )
    .expect("the compare succeeds");

    let marked = cells(&document_xml(&compared));
    for (live, deleted, cell_ins, uninserted) in &marked {
        if *cell_ins {
            assert!(
                deleted.is_empty() && !uninserted,
                "a w:cellIns cell holds text the original keeps ({live:?}, deleted {deleted:?}): {marked:?}"
            );
        }
    }
    assert_eq!(
        marked.iter().filter(|(.., cell_ins, _)| *cell_ins).count(),
        1,
        "one cell carries w:cellIns: {marked:?}"
    );

    let rejected = reject_revisions(&compared).expect("Reject All succeeds");
    assert_eq!(
        texts(&rejected),
        ["PT", "B", "C"],
        "Reject All restores the original row"
    );
    let accepted = accept_revisions(&compared).expect("Accept All succeeds");
    assert_eq!(
        texts(&accepted),
        ["PT", "X", "B", "C"],
        "Accept All gives the revision's row"
    );
}

/// An extra empty cell is a tracked change both listings report: the
/// revision list (`get_revisions`, a port of PowerTools'
/// `WmlComparer.GetRevisions`, which reads atoms) through the cell's
/// inserted paragraph mark, and the changes listing as a cell insertion
/// (Sourcery on jandira-tech/jubarte#2552).
#[test]
fn an_extra_empty_cell_is_listed_by_both_listings() {
    let original = docx::docx(&row(&["A", "B"]));
    let revised = docx::docx(&row(&["A", "B", ""]));
    let settings = WmlComparerSettings::new(CompareMode::WordWindows);
    let compared = compare_documents_with_settings(&original, &revised, &settings)
        .expect("the compare succeeds");
    let revisions = jubarte::document_comparer::get_revisions(&compared, &settings)
        .expect("the revision list reads the redline");
    assert!(!revisions.is_empty(), "the revision list is empty");
    let changes =
        jubarte::changes::list_logical_changes(&compared).expect("the changes listing reads it");
    assert!(
        changes
            .iter()
            .any(|c| c.kind == jubarte::changes::ChangeKind::Insertion && c.target == "table_cell"),
        "no cell insertion is listed: {:?}",
        changes
            .iter()
            .map(|c| (c.kind, c.target))
            .collect::<Vec<_>>()
    );
}
