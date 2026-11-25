// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! #152 — `--mode word-windows` marks the cell a mid-row insertion or
//! deletion added or removed, not the row's tail: the inserted cell stays
//! its own `w:tc` carrying `w:cellIns` with its text as `w:ins` runs, the
//! deleted one `w:cellDel` with its text as `w:del` runs, and the
//! surviving cells keep their own text unmarked. A trailing insertion
//! keeps marking the trailing cell (#2548), `--mode word` writes no cell
//! mark, and accept and reject give each side its row back, on packages
//! `jubarte validate` reports clean.

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::{
    accept_revisions, compare_documents_with_settings, reject_revisions,
};
use jubarte::namespaces::W;
use jubarte::opc::PartFs;
use jubarte::xmllinq::Dom;

use crate::common::docx::{self, esc};

/// The long sentence rows need to share so the rows pair.
const PAIRING_TEXT: &str = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";

fn cell(width: u32, text: &str) -> String {
    format!(
        r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/></w:tcPr><w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p></w:tc>"#,
        esc(text)
    )
}

/// A one-row table, each text in a column of its own, as the repro documents
/// of the issue split their widths.
fn row(texts: &[&str]) -> String {
    let total = 8640u32;
    let width = total / texts.len() as u32;
    let cells: String = texts.iter().map(|t| cell(width, t)).collect();
    let grid: String = (0..texts.len())
        .map(|_| format!(r#"<w:gridCol w:w="{width}"/>"#))
        .collect();
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="{total}" w:type="dxa"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{cells}</w:tr></w:tbl>"#
    )
}

/// The first table's first row's cells, each with its cell marks, its `w:t`
/// text and its `w:delText` text.
#[derive(Debug, PartialEq)]
struct CellView {
    marks: Vec<String>,
    text: String,
    deleted_text: String,
}

fn cells(docx: &[u8]) -> Vec<CellView> {
    let pkg = PartFs::open(docx).unwrap();
    let mut dom = Dom::new();
    let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
    let root = dom.root(doc).unwrap();
    let tbl = dom.descendants(root, Some(&W::tbl()))[0];
    let row = dom
        .elements(tbl, Some(&W::tr()))
        .into_iter()
        .next()
        .unwrap();
    dom.elements(row, Some(&W::tc()))
        .into_iter()
        .map(|tc| {
            let marks = dom
                .element(tc, &W::tc_pr())
                .map(|pr| dom.elements(pr, None))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|c| dom.name(c).map(|n| n.local_name().to_string()))
                .filter(|n| ["cellIns", "cellDel", "cellMerge"].contains(&n.as_str()))
                .collect();
            let text = dom
                .descendants(tc, Some(&W::t()))
                .into_iter()
                .map(|t| dom.value(t))
                .collect();
            let deleted_text = dom
                .descendants(tc, Some(&W::del_text()))
                .into_iter()
                .map(|t| dom.value(t))
                .collect();
            CellView {
                marks,
                text,
                deleted_text,
            }
        })
        .collect()
}

/// Every run of the first row's `i`-th cell sits under `wrapper`.
fn runs_all_wrapped(docx: &[u8], i: usize, wrapper: &jubarte::xmllinq::XName) -> bool {
    let pkg = PartFs::open(docx).unwrap();
    let mut dom = Dom::new();
    let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
    let root = dom.root(doc).unwrap();
    let tbl = dom.descendants(root, Some(&W::tbl()))[0];
    let row = dom
        .elements(tbl, Some(&W::tr()))
        .into_iter()
        .next()
        .unwrap();
    let tc = dom.elements(row, Some(&W::tc()))[i];
    let runs = dom.descendants(tc, Some(&W::r()));
    !runs.is_empty()
        && runs
            .into_iter()
            .all(|r| dom.parent(r).is_some_and(|p| dom.name_is(p, wrapper)))
}

fn redline(original: &[&str], revised: &[&str], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(
        &docx::docx(&row(original)),
        &docx::docx(&row(revised)),
        &WmlComparerSettings::new(mode)
            .with_author("Legal")
            .with_date("2026-01-02T03:04:05Z"),
    )
    .expect("the compare succeeds")
}

fn no_cell_marks(docx: &[u8]) -> bool {
    cells(docx).iter().all(|c| c.marks.is_empty())
}

/// #152 — the middle-insertion pair of the issue: only the inserted cell
/// carries `w:cellIns`, holds its own text wholly inserted, and the
/// unchanged tail cell keeps its own text unmarked.
#[test]
fn a_cell_inserted_mid_row_carries_the_cellins_not_the_tail() {
    let out = redline(
        &[PAIRING_TEXT, "Second cell tail."],
        &[
            PAIRING_TEXT,
            "Inserted middle cell here.",
            "Second cell tail.",
        ],
        CompareMode::WordWindows,
    );
    let views = cells(&out);
    assert_eq!(views.len(), 3, "the larger cell count: {views:?}");
    assert_eq!(
        views[0],
        CellView {
            marks: vec![],
            text: PAIRING_TEXT.to_string(),
            deleted_text: String::new()
        },
        "the first cell keeps its own text unmarked"
    );
    assert_eq!(
        views[1],
        CellView {
            marks: vec!["cellIns".to_string()],
            text: "Inserted middle cell here.".to_string(),
            deleted_text: String::new()
        },
        "the inserted cell carries cellIns with its own text"
    );
    assert_eq!(
        views[2],
        CellView {
            marks: vec![],
            text: "Second cell tail.".to_string(),
            deleted_text: String::new()
        },
        "the unchanged tail cell keeps its own text unmarked"
    );
    assert!(
        runs_all_wrapped(&out, 1, &W::ins()),
        "the inserted cell's runs are all inserted"
    );
    crate::common::validity::assert_word_valid_package(&out);
}

/// #152 — the middle-deletion pair of the issue: the deleted cell carries
/// `w:cellDel` and holds its own text as `w:del` runs; the surviving cells
/// keep their own text unmarked, with no folding of the deleted text into
/// a neighbour.
#[test]
fn a_cell_deleted_mid_row_carries_the_celldel_and_its_own_text() {
    let out = redline(
        &[
            PAIRING_TEXT,
            "Doomed middle cell here.",
            "Second cell tail.",
        ],
        &[PAIRING_TEXT, "Second cell tail."],
        CompareMode::WordWindows,
    );
    let views = cells(&out);
    assert_eq!(views.len(), 3, "the larger cell count: {views:?}");
    assert_eq!(
        views[0],
        CellView {
            marks: vec![],
            text: PAIRING_TEXT.to_string(),
            deleted_text: String::new()
        },
        "the first cell keeps its own text unmarked"
    );
    assert_eq!(
        views[1],
        CellView {
            marks: vec!["cellDel".to_string()],
            text: String::new(),
            deleted_text: "Doomed middle cell here.".to_string()
        },
        "the deleted cell carries cellDel with its own text deleted"
    );
    assert_eq!(
        views[2],
        CellView {
            marks: vec![],
            text: "Second cell tail.".to_string(),
            deleted_text: String::new()
        },
        "the surviving tail cell keeps its own text unmarked"
    );
    assert!(
        runs_all_wrapped(&out, 1, &W::del()),
        "the deleted cell's runs are all deleted"
    );
    crate::common::validity::assert_word_valid_package(&out);
}

/// #2548 stays: a trailing insertion still marks the trailing cell.
#[test]
fn a_trailing_inserted_cell_still_carries_the_cellins() {
    let out = redline(
        &[PAIRING_TEXT, "Second cell"],
        &[PAIRING_TEXT, "Second cell", "Third cell"],
        CompareMode::WordWindows,
    );
    let views = cells(&out);
    assert_eq!(views.len(), 3, "the larger cell count: {views:?}");
    assert_eq!(views[0].marks, Vec::<String>::new());
    assert_eq!(views[1].marks, Vec::<String>::new());
    assert_eq!(views[2].marks, vec!["cellIns".to_string()]);
    crate::common::validity::assert_word_valid_package(&out);
}

/// Mac Word 16 writes no cell mark (#1817): `--mode word` keeps none on the
/// middle pairs.
#[test]
fn word_mode_writes_no_cell_mark_on_mid_row_pairs() {
    for (original, revised) in [
        (
            &[PAIRING_TEXT, "Second cell tail."][..],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ][..],
        ),
        (
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ][..],
            &[PAIRING_TEXT, "Second cell tail."][..],
        ),
    ] {
        let out = redline(original, revised, CompareMode::Word);
        assert!(no_cell_marks(&out), "--mode word writes no cellIns/cellDel");
    }
}

/// #152 — with the marks, accept and reject give each side its own row
/// back, on packages the validator reports clean.
#[test]
fn mid_row_cell_marks_reconcile_on_accept_and_reject() {
    for (original, revised) in [
        (
            &[PAIRING_TEXT, "Second cell tail."][..],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ][..],
        ),
        (
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ][..],
            &[PAIRING_TEXT, "Second cell tail."][..],
        ),
        (
            &[PAIRING_TEXT, "Second cell"][..],
            &[PAIRING_TEXT, "Second cell", "Third cell"][..],
        ),
    ] {
        let out = redline(original, revised, CompareMode::WordWindows);
        crate::common::validity::assert_word_valid_package(&out);
        let accepted = accept_revisions(&out).unwrap();
        let rejected = reject_revisions(&out).unwrap();
        crate::common::validity::assert_word_valid_package(&accepted);
        crate::common::validity::assert_word_valid_package(&rejected);
        let texts = |docx: &[u8]| {
            cells(docx)
                .into_iter()
                .map(|c| format!("{}{}", c.text, c.deleted_text))
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(&accepted),
            texts(&docx::docx(&row(revised))),
            "accept"
        );
        assert_eq!(
            texts(&rejected),
            texts(&docx::docx(&row(original))),
            "reject"
        );
        assert_eq!(cells(&accepted).len(), revised.len(), "accepted cell count");
        assert_eq!(
            cells(&rejected).len(),
            original.len(),
            "rejected cell count"
        );
        for bytes in [&accepted, &rejected] {
            assert!(no_cell_marks(bytes), "no cell mark survives resolution");
        }
    }
}
