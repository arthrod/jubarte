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
//!
//! The review of that fix found rows it round-tripped badly. Each is a
//! probe here. A row needing both an inserted and a deleted cell keeps the
//! mesh the parent wrote: one mark type per row cannot carry both. An
//! exact text match outranks a partial one, so the new cell takes the
//! mark, and cells of one text are told apart by their properties; cells
//! alike in both leave the positional marks. A deleted cell keeps its
//! mark although a row's closing marks pair into it. A pairing that would
//! move a `gridSpan` onto another survivor keeps the positional mesh.
//! `--mode word` writes every probe's positional mesh unchanged.
//!
//! Every probe compares what Accept All and Reject All leave with the
//! input: each cell in order, an empty one kept, the grid and each span.

use jubarte::comparer::{CompareMode, WmlComparerSettings};
use jubarte::document_comparer::{
    accept_revisions, compare_documents_with_settings, reject_revisions,
};
use jubarte::namespaces::W;
use jubarte::opc::PartFs;
use jubarte::xmllinq::{Dom, NodeId, XName};

use crate::common::docx::{self, esc};
use crate::common::validity::assert_word_valid_package;

/// The long sentence rows need to share so the rows pair.
const PAIRING_TEXT: &str = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";
/// `PAIRING_TEXT` in the expected rows below.
const H: &str = PAIRING_TEXT;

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

// ─────────────── probes: cells with spans and properties ───────────────────

/// A cell of a probe row: its text (empty for a blank cell), the grid
/// columns it spans and its shading fill, which alone can tell two cells
/// of one text apart.
#[derive(Clone, Copy)]
struct Spot<'a> {
    text: &'a str,
    span: u32,
    fill: &'a str,
}

fn spot(text: &str) -> Spot<'_> {
    Spot {
        text,
        span: 1,
        fill: "",
    }
}

fn blank() -> Spot<'static> {
    spot("")
}

fn shaded(text: &'static str, fill: &'static str) -> Spot<'static> {
    Spot {
        text,
        span: 1,
        fill,
    }
}

/// A one-row table as the review's probes build theirs: a `w:gridCol` of
/// 1000 twips per column, and each cell 1000 twips wide per column it
/// spans.
fn probe_table(cells: &[Spot<'_>]) -> String {
    let columns: u32 = cells.iter().map(|c| c.span).sum();
    let grid: String = (0..columns).map(|_| r#"<w:gridCol w:w="1000"/>"#).collect();
    let cells: String = cells
        .iter()
        .map(|c| {
            let mut props = format!(r#"<w:tcW w:type="dxa" w:w="{}"/>"#, 1000 * c.span);
            if c.span != 1 {
                props.push_str(&format!(r#"<w:gridSpan w:val="{}"/>"#, c.span));
            }
            if !c.fill.is_empty() {
                props.push_str(&format!(r#"<w:shd w:val="clear" w:fill="{}"/>"#, c.fill));
            }
            let paragraph = if c.text.is_empty() {
                "<w:p/>".to_string()
            } else {
                format!(r#"<w:p><w:r><w:t>{}</w:t></w:r></w:p>"#, esc(c.text))
            };
            format!(r#"<w:tc><w:tcPr>{props}</w:tcPr>{paragraph}</w:tc>"#)
        })
        .collect();
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:type="auto" w:w="0"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{cells}</w:tr></w:tbl>"#
    )
}

// ─────────────── what a package's first table holds ────────────────────────

/// The first table's first row, each cell with its cell marks, the text of
/// its live `w:t` runs and the text of its `w:delText` runs.
#[derive(Clone, Debug, PartialEq)]
struct CellView {
    marks: Vec<String>,
    text: String,
    deleted_text: String,
}

fn view(marks: &[&str], text: &str, deleted_text: &str) -> CellView {
    CellView {
        marks: marks.iter().map(|m| m.to_string()).collect(),
        text: text.to_string(),
        deleted_text: deleted_text.to_string(),
    }
}

/// The parsed `word/document.xml` of a package and its first table's row.
fn first_row(docx: &[u8]) -> (Dom, NodeId) {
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
    (dom, row)
}

fn cells(docx: &[u8]) -> Vec<CellView> {
    let (dom, row) = first_row(docx);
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

/// The `w:fill` of each cell's live shading, first table, first row.
fn fills(docx: &[u8]) -> Vec<String> {
    let (dom, row) = first_row(docx);
    dom.elements(row, Some(&W::tc()))
        .into_iter()
        .map(|tc| {
            dom.element(tc, &W::tc_pr())
                .and_then(|pr| dom.element(pr, &W::shd()))
                .and_then(|shd| dom.attribute(shd, &W::fill()))
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// Every run of the first row's `i`-th cell sits under `wrapper`.
fn runs_all_wrapped(docx: &[u8], i: usize, wrapper: &XName) -> bool {
    let (dom, row) = first_row(docx);
    let tc = dom.elements(row, Some(&W::tc()))[i];
    let runs = dom.descendants(tc, Some(&W::r()));
    !runs.is_empty()
        && runs
            .into_iter()
            .all(|r| dom.parent(r).is_some_and(|p| dom.name_is(p, wrapper)))
}

/// The first row's `i`-th cell, its runs and its paragraph marks: none of
/// them is revised. A run's text says nothing about its wrapper: a run
/// under a new `w:ins` reads the same as an unmarked one, so the wrappers
/// are what this reads.
fn untouched(dom: &Dom, row: NodeId, i: usize) -> bool {
    let wrapper = |node: NodeId| {
        [W::ins(), W::del(), W::move_from(), W::move_to()]
            .into_iter()
            .any(|w| dom.name_is(node, &w))
    };
    // A run's wrappers, up to its cell.
    let under = |node: NodeId| {
        dom.ancestors(node, None)
            .into_iter()
            .take_while(|&a| !dom.name_is(a, &W::tc()))
            .any(wrapper)
    };
    let tc = dom.elements(row, Some(&W::tc()))[i];
    dom.descendants(tc, Some(&W::r()))
        .into_iter()
        .all(|r| !under(r))
        && dom
            .descendants(tc, Some(&W::p_pr()))
            .into_iter()
            .filter_map(|ppr| dom.element(ppr, &W::r_pr()))
            .all(|rpr| dom.elements(rpr, None).into_iter().all(|c| !wrapper(c)))
}

/// `docx` with the run holding `text` in the first row's `i`-th cell put
/// under a new `w:ins`: a revision that cell's text does not show, and
/// that only reading the wrappers can tell.
fn wrapped_survivor(docx: &[u8], i: usize, text: &str) -> Vec<u8> {
    let mut pkg = PartFs::open(docx).unwrap();
    let mut dom = Dom::new();
    let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
    let root = dom.root(doc).unwrap();
    let tbl = dom.descendants(root, Some(&W::tbl()))[0];
    let row = dom.elements(tbl, Some(&W::tr()))[0];
    let tc = dom.elements(row, Some(&W::tc()))[i];
    let run = dom
        .descendants(tc, Some(&W::r()))
        .into_iter()
        .find(|&r| {
            dom.descendants(r, Some(&W::t()))
                .iter()
                .any(|&t| dom.value(t) == text)
        })
        .unwrap_or_else(|| panic!("cell {i} has a run holding {text:?}"));
    let ins = dom.new_element(W::ins());
    dom.set_attribute_value(ins, &W::id(), Some("90"));
    dom.set_attribute_value(ins, &W::author(), Some("Legal"));
    dom.set_attribute_value(ins, &W::date(), Some("2026-01-02T03:04:05Z"));
    dom.add_before_self(run, ins);
    dom.remove(run);
    dom.add(ins, run);
    pkg.set_part(
        "word/document.xml",
        dom.serialize_document(doc).into_bytes(),
    );
    pkg.to_zip().unwrap()
}

// ─────────────── what a resolution leaves ──────────────────────────────────

/// A cell as a resolution leaves it: its live text, an empty cell's
/// included, and its `gridSpan`.
#[derive(Debug, PartialEq)]
struct Placed {
    text: String,
    span: u32,
}

fn placed(text: &str, span: u32) -> Placed {
    Placed {
        text: text.to_string(),
        span,
    }
}

/// A table as a resolution leaves it: its grid, one entry per `w:gridCol`,
/// and each row's cells in order.
#[derive(Debug, PartialEq)]
struct Table {
    grid: Vec<String>,
    rows: Vec<Vec<Placed>>,
}

/// The body's tables, an empty cell kept in its row.
fn tables(docx: &[u8]) -> Vec<Table> {
    let pkg = PartFs::open(docx).unwrap();
    let mut dom = Dom::new();
    let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
    let root = dom.root(doc).unwrap();
    let body = dom.element(root, &W::body()).unwrap();
    dom.elements(body, Some(&W::tbl()))
        .into_iter()
        .map(|tbl| {
            let grid = dom
                .element(tbl, &W::tbl_grid())
                .map(|g| {
                    dom.elements(g, Some(&W::grid_col()))
                        .into_iter()
                        .map(|c| dom.attribute(c, &W::w()).unwrap_or_default().to_string())
                        .collect()
                })
                .unwrap_or_default();
            let rows = dom
                .elements(tbl, Some(&W::tr()))
                .into_iter()
                .map(|tr| {
                    dom.elements(tr, Some(&W::tc()))
                        .into_iter()
                        .map(|tc| Placed {
                            text: dom
                                .descendants(tc, Some(&W::t()))
                                .into_iter()
                                .map(|t| dom.value(t))
                                .collect(),
                            span: dom
                                .element(tc, &W::tc_pr())
                                .and_then(|pr| dom.element(pr, &W::grid_span()))
                                .and_then(|s| dom.attribute(s, &W::val()))
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1),
                        })
                        .collect()
                })
                .collect();
            Table { grid, rows }
        })
        .collect()
}

/// What a resolution leaves of the probe row.
#[derive(Clone, Copy)]
enum Left {
    /// The input's own row, on the input's own grid.
    Input,
    /// These cells, each with its span, on a grid of so many columns: the
    /// columns a deleted cell held stay in the grid, and the cell before
    /// it takes the deleted cell's, as it does for #2548's trailing
    /// deletions.
    Cells(&'static [(&'static str, u32)], usize),
}

// ─────────────── comparing, resolving and judging ──────────────────────────

fn redline_packages(original: &[u8], revised: &[u8], mode: CompareMode) -> Vec<u8> {
    compare_documents_with_settings(
        original,
        revised,
        &WmlComparerSettings::new(mode)
            .with_author("Legal")
            .with_date("2026-01-02T03:04:05Z"),
    )
    .expect("the compare succeeds")
}

fn redline(original: &[&str], revised: &[&str], mode: CompareMode) -> Vec<u8> {
    redline_packages(
        &docx::docx(&row(original)),
        &docx::docx(&row(revised)),
        mode,
    )
}

fn no_cell_marks(docx: &[u8]) -> bool {
    cells(docx).iter().all(|c| c.marks.is_empty())
}

/// The Windows redline of `original` against `revised`, and what Accept
/// All and Reject All leave of it; each a package `jubarte validate`
/// reports clean.
fn resolved(original: &[u8], revised: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let out = redline_packages(original, revised, CompareMode::WordWindows);
    assert_word_valid_package(&out);
    let accepted = accept_revisions(&out).unwrap();
    let rejected = reject_revisions(&out).unwrap();
    assert_word_valid_package(&accepted);
    assert_word_valid_package(&rejected);
    (out, accepted, rejected)
}

/// Accept All leaves exactly the revised row's cells and Reject All
/// exactly the original's, each in order with its live text and an empty
/// cell kept: no cell a mark should have removed survives as an empty
/// column.
fn assert_membership(
    original: &[u8],
    revised: &[u8],
    accepted: &[u8],
    rejected: &[u8],
    case: &str,
) {
    let live = |bytes: &[u8]| {
        tables(bytes)[0]
            .rows
            .iter()
            .flatten()
            .map(|c| c.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        live(accepted),
        live(revised),
        "{case}: accept leaves the revised cells, empty ones included"
    );
    assert_eq!(
        live(rejected),
        live(original),
        "{case}: reject leaves the original cells, empty ones included"
    );
}

/// What `side` (accept or reject) left matches `left`, beside the input
/// it resolves to.
fn assert_left(left: Left, bytes: &[u8], input: &[u8], side: &str, case: &str) {
    match left {
        Left::Input => assert_eq!(
            tables(bytes),
            tables(input),
            "{case}: {side} gives its side's table back, grid and spans included"
        ),
        Left::Cells(cells, columns) => {
            let left = tables(bytes);
            assert_eq!(left.len(), 1, "{case}: {side} leaves one table");
            let expected: Vec<Placed> = cells.iter().map(|&(t, s)| placed(t, s)).collect();
            assert_eq!(
                left[0].rows,
                vec![expected],
                "{case}: {side} leaves these cells, empty ones included, each with its span"
            );
            assert_eq!(
                left[0].grid.len(),
                columns,
                "{case}: {side} leaves a grid of this many columns"
            );
        }
    }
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
        view(&[], PAIRING_TEXT, ""),
        "the first cell keeps its own text unmarked"
    );
    assert_eq!(
        views[1],
        view(&["cellIns"], "Inserted middle cell here.", ""),
        "the inserted cell carries cellIns with its own text"
    );
    assert_eq!(
        views[2],
        view(&[], "Second cell tail.", ""),
        "the unchanged tail cell keeps its own text unmarked"
    );
    assert!(
        runs_all_wrapped(&out, 1, &W::ins()),
        "the inserted cell's runs are all inserted"
    );
    let (dom, first) = first_row(&out);
    for i in [0, 2] {
        assert!(
            untouched(&dom, first, i),
            "no run or paragraph mark of surviving cell {i} is revised"
        );
    }
    // The check reads wrappers, not text: with the survivor's run put
    // under a new `w:ins` the cells read the same, and it fails.
    let sneaky = wrapped_survivor(&out, 2, "Second cell tail.");
    assert_eq!(cells(&sneaky), views, "the cells read the same");
    let (dom, first) = first_row(&sneaky);
    assert!(
        !untouched(&dom, first, 2),
        "the survivor's run under a new w:ins is a revision"
    );
    assert_word_valid_package(&out);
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
        view(&[], PAIRING_TEXT, ""),
        "the first cell keeps its own text unmarked"
    );
    assert_eq!(
        views[1],
        view(&["cellDel"], "", "Doomed middle cell here."),
        "the deleted cell carries cellDel with its own text deleted"
    );
    assert_eq!(
        views[2],
        view(&[], "Second cell tail.", ""),
        "the surviving tail cell keeps its own text unmarked"
    );
    assert!(
        runs_all_wrapped(&out, 1, &W::del()),
        "the deleted cell's runs are all deleted"
    );
    let (dom, first) = first_row(&out);
    for i in [0, 2] {
        assert!(
            untouched(&dom, first, i),
            "no run or paragraph mark of surviving cell {i} is revised"
        );
    }
    // The check reads wrappers, not text: with the survivor's run put
    // under a new `w:ins` the cells read the same, and it fails.
    let sneaky = wrapped_survivor(&out, 2, "Second cell tail.");
    assert_eq!(cells(&sneaky), views, "the cells read the same");
    let (dom, first) = first_row(&sneaky);
    assert!(
        !untouched(&dom, first, 2),
        "the survivor's run under a new w:ins is a revision"
    );
    assert_word_valid_package(&out);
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
    assert_eq!(views[0], view(&[], PAIRING_TEXT, ""));
    assert_eq!(views[1], view(&[], "Second cell", ""));
    assert_eq!(views[2], view(&["cellIns"], "Third cell", ""));
    assert_word_valid_package(&out);
}

/// Mac Word 16 writes no cell mark (#1817) and meshes each mid-row pair
/// positionally, cells paired in order whatever their text: the mesh the
/// parent wrote, pinned here cell by cell so a changed alignment cannot
/// hide behind a mark count of zero.
#[test]
fn word_mode_writes_no_cell_mark_on_mid_row_pairs() {
    for (original, revised, expected) in [
        (
            &[PAIRING_TEXT, "Second cell tail."][..],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ][..],
            vec![
                view(&[], PAIRING_TEXT, ""),
                view(&[], "Inserted middle cell here.", "Secondtail"),
                view(&[], "Second cell tail.", ""),
            ],
        ),
        (
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ][..],
            &[PAIRING_TEXT, "Second cell tail."][..],
            vec![
                view(&[], PAIRING_TEXT, ""),
                view(&[], "Second cell tail.", "Doomed middlehere"),
                view(&[], "", "Second cell tail."),
            ],
        ),
    ] {
        let out = redline(original, revised, CompareMode::Word);
        assert!(no_cell_marks(&out), "--mode word writes no cellIns/cellDel");
        assert_eq!(cells(&out), expected, "--mode word meshes positionally");
    }
}

// ─────────────── the probes ────────────────────────────────────────────────

/// The Windows row's cells as Mac Word 16 writes them, without the marks:
/// the row kept the positional mesh.
fn unmarked(windows: &[CellView]) -> Vec<CellView> {
    windows
        .iter()
        .map(|c| CellView {
            marks: Vec::new(),
            ..c.clone()
        })
        .collect()
}

/// One probe pair and everything the fix owes it.
struct Probe {
    name: &'static str,
    original: Vec<Spot<'static>>,
    revised: Vec<Spot<'static>>,
    /// The Windows redline's row, cell by cell.
    windows: Vec<CellView>,
    /// The cells the revision left alone in that row: no run of theirs
    /// under a revision, no revised paragraph mark.
    untouched: &'static [usize],
    /// The live fill of these cells of the Windows redline, by index.
    fills: &'static [(&'static str, usize)],
    /// What Accept All and Reject All leave of it.
    accepted: Left,
    rejected: Left,
    /// The Mac redline's row, cell by cell: the positional mesh, which is
    /// the Windows row's whenever the row keeps the positional mesh.
    mac: Vec<CellView>,
}

/// The probes: the review's shapes. A probe that needs two cells of one
/// text gives them distinct fills, since two cells alike in text and
/// properties are alike to the comparer too (those are the `twin` and
/// `blank` probes).
fn probes() -> Vec<Probe> {
    let tail = spot("Tail");
    let green = shaded("Tail", "AAEEAA");
    let pink = shaded("Tail", "EEAAAA");
    let green_blank = shaded("", "AAEEAA");
    let pink_blank = shaded("", "EEAAAA");
    let wide_green = Spot {
        text: "Tail",
        span: 2,
        fill: "AAEEAA",
    };
    let wide_pink = Spot {
        text: "Tail",
        span: 2,
        fill: "EEAAAA",
    };
    vec![
        // ── one cell goes and another comes: one mark type per row cannot
        //    carry that, so the row keeps the positional mesh ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Keep exactly", "Remove me"),
                view(&[], "Fresh two", "Keep exactly"),
            ];
            Probe {
                name: "equal",
                original: vec![spot(H), spot("Remove me"), spot("Keep exactly")],
                revised: vec![spot(H), spot("Keep exactly"), spot("Fresh two")],
                windows: w.clone(),
                untouched: &[0],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Remove me", "Keep exactly"),
                view(&[], "Keep exactly", "Fresh two"),
            ];
            Probe {
                name: "equal reversed",
                original: vec![spot(H), spot("Keep exactly"), spot("Fresh two")],
                revised: vec![spot(H), spot("Remove me"), spot("Keep exactly")],
                windows: w.clone(),
                untouched: &[0],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Keep exactly", "Remove me"),
                view(&[], "Fresh two", "Keep exactly"),
                view(&["cellIns"], "Other new", ""),
            ];
            Probe {
                name: "mixed",
                original: vec![spot(H), spot("Remove me"), spot("Keep exactly")],
                revised: vec![
                    spot(H),
                    spot("Keep exactly"),
                    spot("Fresh two"),
                    spot("Other new"),
                ],
                windows: w,
                untouched: &[0],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Keep exactly", "Remove me"),
                    view(&[], "Fresh two", "Keep exactly"),
                    view(&[], "Other new", ""),
                ],
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Remove me", "Keep exactly"),
                view(&[], "Keep exactly", "Fresh two"),
                view(&["cellDel"], "", "Other new"),
            ];
            Probe {
                name: "mixed reversed",
                original: vec![
                    spot(H),
                    spot("Keep exactly"),
                    spot("Fresh two"),
                    spot("Other new"),
                ],
                revised: vec![spot(H), spot("Remove me"), spot("Keep exactly")],
                windows: w,
                untouched: &[0],
                fills: &[],
                accepted: Left::Cells(&[(H, 1), ("Remove me", 1), ("Keep exactly", 2)], 4),
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Remove me", "Keep exactly"),
                    view(&[], "Keep exactly", "Fresh two"),
                    view(&[], "", "Other new"),
                ],
            }
        },
        // ── an exact text match outranks a partial one: the new cell takes
        //    the mark, wherever it sits ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellIns"], "Base rent adjustment", ""),
                view(&[], "Base rent", ""),
            ];
            Probe {
                name: "partial",
                original: vec![spot(H), spot("Base rent")],
                revised: vec![spot(H), spot("Base rent adjustment"), spot("Base rent")],
                windows: w.clone(),
                untouched: &[0, 2],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellIns"], "Base rent adjustment", ""),
                view(&[], "Base rent", ""),
                view(&[], "End", ""),
            ];
            Probe {
                name: "longer",
                original: vec![spot(H), spot("Base rent"), spot("End")],
                revised: vec![
                    spot(H),
                    spot("Base rent adjustment"),
                    spot("Base rent"),
                    spot("End"),
                ],
                windows: w,
                untouched: &[0, 2, 3],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Base rent adjustment", ""),
                    view(&[], "Base rent", "End"),
                    view(&[], "End", ""),
                ],
            }
        },
        // ── the cell a partial match would pair keeps no mark; the deleted
        //    cell keeps its own ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellDel"], "", "Base rent adjustment"),
                view(&[], "Base rent", ""),
            ];
            Probe {
                name: "partial reversed",
                original: vec![spot(H), spot("Base rent adjustment"), spot("Base rent")],
                revised: vec![spot(H), spot("Base rent")],
                windows: w,
                untouched: &[0, 2],
                fills: &[],
                accepted: Left::Cells(&[(H, 2), ("Base rent", 1)], 3),
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Base rent", " adjustment"),
                    view(&[], "", "Base rent"),
                ],
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellDel"], "", "Base rent adjustment"),
                view(&[], "Base rent", ""),
                view(&[], "End", ""),
            ];
            Probe {
                name: "longer reversed",
                original: vec![
                    spot(H),
                    spot("Base rent adjustment"),
                    spot("Base rent"),
                    spot("End"),
                ],
                revised: vec![spot(H), spot("Base rent"), spot("End")],
                windows: w,
                untouched: &[0, 2, 3],
                fills: &[],
                accepted: Left::Cells(&[(H, 2), ("Base rent", 1), ("End", 1)], 4),
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Base rent", " adjustment"),
                    view(&[], "End", "Base rent"),
                    view(&[], "", "End"),
                ],
            }
        },
        // ── marking the deleted middle cell would move the survivor's span
        //    onto the first cell: the row keeps the positional mesh ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Tail", "Middle"),
                view(&["cellDel"], "", "Tail"),
            ];
            Probe {
                name: "span reversed",
                original: vec![spot(H), spot("Middle"), wide_pink],
                revised: vec![spot(H), wide_green],
                windows: w.clone(),
                untouched: &[0],
                fills: &[("AAEEAA", 1), ("AAEEAA", 2)],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        // ── cells of one text that their properties tell apart ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellIns"], "Tail", ""),
                view(&[], "Tail", ""),
            ];
            Probe {
                name: "look-alike inserted",
                original: vec![spot(H), green],
                revised: vec![spot(H), pink, green],
                windows: w,
                untouched: &[0, 2],
                fills: &[("EEAAAA", 1), ("AAEEAA", 2)],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Tail", ""),
                    view(&[], "Tail", ""),
                ],
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellDel"], "", "Tail"),
                view(&[], "Tail", ""),
            ];
            Probe {
                name: "look-alike deleted",
                original: vec![spot(H), pink, green],
                revised: vec![spot(H), green],
                windows: w,
                untouched: &[0, 2],
                fills: &[("AAEEAA", 2)],
                accepted: Left::Cells(&[(H, 2), ("Tail", 1)], 3),
                rejected: Left::Input,
                mac: vec![
                    view(&[], H, ""),
                    view(&[], "Tail", ""),
                    view(&[], "", "Tail"),
                ],
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellIns"], "", ""),
                view(&[], "", ""),
            ];
            Probe {
                name: "blank look-alike inserted",
                original: vec![spot(H), green_blank],
                revised: vec![spot(H), pink_blank, green_blank],
                windows: w,
                untouched: &[0, 2],
                fills: &[("EEAAAA", 1), ("AAEEAA", 2)],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: vec![view(&[], H, ""), view(&[], "", ""), view(&[], "", "")],
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&["cellDel"], "", ""),
                view(&[], "", ""),
            ];
            Probe {
                name: "blank look-alike deleted",
                original: vec![spot(H), pink_blank, green_blank],
                revised: vec![spot(H), green_blank],
                windows: w,
                untouched: &[0, 2],
                fills: &[("AAEEAA", 2)],
                accepted: Left::Cells(&[(H, 2), ("", 1)], 3),
                rejected: Left::Input,
                mac: vec![view(&[], H, ""), view(&[], "", ""), view(&[], "", "")],
            }
        },
        // ── cells alike in text and properties: which one is new or gone
        //    is not a thing to guess, so the marks stay positional ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Tail", ""),
                view(&["cellIns"], "Tail", ""),
            ];
            Probe {
                name: "twin inserted",
                original: vec![spot(H), tail],
                revised: vec![spot(H), tail, tail],
                windows: w.clone(),
                untouched: &[0, 1],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Tail", ""),
                view(&["cellDel"], "", "Tail"),
            ];
            Probe {
                name: "twin deleted",
                original: vec![spot(H), tail, tail],
                revised: vec![spot(H), tail],
                windows: w.clone(),
                untouched: &[0, 1],
                fills: &[],
                accepted: Left::Cells(&[(H, 1), ("Tail", 2)], 3),
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "", ""),
                view(&["cellIns"], "", ""),
            ];
            Probe {
                name: "blank inserted",
                original: vec![spot(H), blank()],
                revised: vec![spot(H), blank(), blank()],
                windows: w.clone(),
                untouched: &[0, 1],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "", ""),
                view(&["cellDel"], "", ""),
            ];
            Probe {
                name: "blank deleted",
                original: vec![spot(H), blank(), blank()],
                revised: vec![spot(H), blank()],
                windows: w.clone(),
                untouched: &[0, 1],
                fills: &[],
                accepted: Left::Cells(&[(H, 1), ("", 2)], 3),
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        // ── a row's closing marks pair whatever its cells pair by: the
        //    deleted tail cell after a changed cell holds a mark the
        //    revision owns, and a blank cell's mark can sit in the cell
        //    after it. The mark follows the cell whose every atom is one
        //    side's ──
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "New text", ""),
                view(&["cellIns"], "X", ""),
            ];
            Probe {
                name: "cell filled beside an insertion",
                original: vec![spot(H), blank()],
                revised: vec![spot(H), spot("New text"), spot("X")],
                windows: w.clone(),
                untouched: &[0],
                fills: &[],
                accepted: Left::Input,
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "New text", "Old"),
                view(&["cellDel"], "", "Doomed"),
            ];
            Probe {
                name: "tail deleted beside a changed cell",
                original: vec![spot(H), spot("Old text"), spot("Doomed")],
                revised: vec![spot(H), spot("New text")],
                windows: w.clone(),
                untouched: &[0],
                fills: &[],
                accepted: Left::Cells(&[(H, 1), ("New text", 2)], 3),
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
        {
            let w = vec![
                view(&[], H, ""),
                view(&[], "Bbb", "Aaa"),
                view(&["cellDel"], "", ""),
            ];
            Probe {
                name: "blank tail deleted beside a changed cell",
                original: vec![spot(H), spot("Aaa"), blank()],
                revised: vec![spot(H), spot("Bbb")],
                windows: w.clone(),
                untouched: &[0],
                fills: &[],
                accepted: Left::Cells(&[(H, 1), ("Bbb", 2)], 3),
                rejected: Left::Input,
                mac: unmarked(&w),
            }
        },
    ]
}

/// The Windows redline of a probe is the row it owes; every cell the
/// revision left alone has no run under a revision and no revised
/// paragraph mark; accept and reject leave what it owes, with no cell mark
/// left and no cell a mark removed surviving as an empty column.
fn check(name: &'static str) {
    let probe = probes()
        .into_iter()
        .find(|probe| probe.name == name)
        .unwrap_or_else(|| panic!("no probe named {name}"));
    let a = docx::docx(&probe_table(&probe.original));
    let b = docx::docx(&probe_table(&probe.revised));
    let (out, accepted, rejected) = resolved(&a, &b);
    assert_eq!(
        cells(&out),
        probe.windows,
        "{name}: the Windows redline's row"
    );
    let (dom, first) = first_row(&out);
    for &i in probe.untouched {
        assert!(
            untouched(&dom, first, i),
            "{name}: no run or paragraph mark of surviving cell {i} is revised"
        );
    }
    let live = fills(&out);
    for &(fill, i) in probe.fills {
        assert_eq!(live[i], fill, "{name}: the live fill of cell {i}");
    }
    assert_membership(&a, &b, &accepted, &rejected, name);
    assert_left(probe.accepted, &accepted, &b, "accept", name);
    assert_left(probe.rejected, &rejected, &a, "reject", name);
    for bytes in [&accepted, &rejected] {
        assert!(
            no_cell_marks(bytes),
            "{name}: no cell mark survives resolution"
        );
    }
}

/// The review's blocker: a row needs both an inserted and a deleted cell.
/// One mark type per row cannot carry both, and the cell of the other type
/// survived resolution as an empty column. Such a row keeps the mesh the
/// parent wrote, which round-trips.
#[test]
fn a_row_that_needs_an_inserted_and_a_deleted_cell_keeps_the_positional_mesh() {
    for name in ["equal", "equal reversed", "mixed", "mixed reversed"] {
        check(name);
    }
}

/// The review's "a middle deletion can lose its only structural mark": the
/// deleted cell keeps its `w:cellDel` beside a cell sharing its words, so
/// accept leaves two cells and not an empty third. The deleted cell's
/// column joins the cell before it, as every deleted cell's does (#2548).
#[test]
fn a_deleted_cell_keeps_its_mark_beside_a_partial_match() {
    for name in ["partial reversed", "longer reversed"] {
        check(name);
    }
}

/// The review's "moving a deletion mark changes which surviving cell spans
/// two columns": Accept All gives a deleted cell's column to the cell
/// before it, so a deleted middle cell before a spanning survivor would
/// widen the wrong cell. That row keeps the positional mesh, which accepts
/// to the revised row, span for span.
#[test]
fn a_pairing_that_moves_a_span_keeps_the_positional_mesh() {
    check("span reversed");
}

/// The review's "a partial text match can beat the unchanged cell": an
/// exact text match outranks a word-set partial one, so the truly new cell
/// takes the `w:cellIns`, in the middle of the row or before an unchanged
/// tail.
#[test]
fn an_exact_text_match_outranks_a_partial_one() {
    for name in ["partial", "longer"] {
        check(name);
    }
}

/// Two cells of one text that their properties tell apart pair with their
/// own: the new cell takes the `w:cellIns`, the gone one the `w:cellDel`,
/// and the unchanged one keeps its own fill unmarked, blank cells
/// included.
#[test]
fn look_alike_cells_tell_apart_by_their_properties() {
    for name in [
        "look-alike inserted",
        "look-alike deleted",
        "blank look-alike inserted",
        "blank look-alike deleted",
    ] {
        check(name);
    }
}

/// Two cells alike in text and properties: which one is new or gone is not
/// a thing to guess, so the marks stay where the parent put them, on the
/// row's tail cells.
#[test]
fn cells_alike_in_text_and_properties_keep_the_positional_marks() {
    for name in [
        "twin inserted",
        "twin deleted",
        "blank inserted",
        "blank deleted",
    ] {
        check(name);
    }
}

/// The lost mark of the review is one of a family. A row's closing marks
/// pair whatever its cells pair by, so a deleted tail cell after a changed
/// cell holds a mark the revision owns, and it lost its `cellDel`, leaving
/// an empty cell after accept; a deleted blank tail cell lost it too. The
/// mark follows the cell whose every atom is one side's: the deleted tail
/// keeps its own, a cell the revision filled beside an insertion keeps
/// none, and reject gives the original its blank cell back.
#[test]
fn a_cell_mark_follows_the_cell_one_side_alone_holds() {
    for name in [
        "tail deleted beside a changed cell",
        "blank tail deleted beside a changed cell",
        "cell filled beside an insertion",
    ] {
        check(name);
    }
}

/// Mac Word 16 writes no cell mark (#1817) on any probe and meshes each
/// one positionally. Every row is pinned cell by cell: a changed text
/// alignment cannot hide behind a mark count of zero.
#[test]
fn word_mode_writes_no_cell_mark_and_meshes_every_probe_positionally() {
    for probe in probes() {
        let out = redline_packages(
            &docx::docx(&probe_table(&probe.original)),
            &docx::docx(&probe_table(&probe.revised)),
            CompareMode::Word,
        );
        assert!(
            no_cell_marks(&out),
            "{}, --mode word: no cellIns/cellDel",
            probe.name
        );
        assert_eq!(
            cells(&out),
            probe.mac,
            "{}, --mode word: the positional mesh",
            probe.name
        );
    }
}

/// #152 — with the marks, accept and reject give each side its own row
/// back, on packages the validator reports clean: each cell in order, an
/// empty one kept, the grid and each span.
#[test]
fn mid_row_cell_marks_reconcile_on_accept_and_reject() {
    for (original, revised, accepted_left) in [
        // The inserted middle cell goes on reject.
        (
            &[PAIRING_TEXT, "Second cell tail."][..],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ][..],
            Left::Input,
        ),
        // The deleted middle cell's column joins the cell before it on
        // accept, as #2548's trailing deletions do.
        (
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ][..],
            &[PAIRING_TEXT, "Second cell tail."][..],
            Left::Cells(&[(PAIRING_TEXT, 2), ("Second cell tail.", 1)], 3),
        ),
        // #2548's trailing insertion.
        (
            &[PAIRING_TEXT, "Second cell"][..],
            &[PAIRING_TEXT, "Second cell", "Third cell"][..],
            Left::Input,
        ),
    ] {
        let a = docx::docx(&row(original));
        let b = docx::docx(&row(revised));
        let (out, accepted, rejected) = resolved(&a, &b);
        assert_word_valid_package(&out);
        assert_membership(&a, &b, &accepted, &rejected, "mid-row");
        assert_left(accepted_left, &accepted, &b, "accept", "mid-row");
        assert_left(Left::Input, &rejected, &a, "reject", "mid-row");
        for bytes in [&accepted, &rejected] {
            assert!(no_cell_marks(bytes), "no cell mark survives resolution");
        }
    }
}
