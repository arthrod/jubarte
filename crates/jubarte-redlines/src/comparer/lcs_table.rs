// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-FileCopyrightText: Microsoft Corporation
// SPDX-FileCopyrightText: 2025-2026 John Scrudato IV
//
// SPDX-License-Identifier: Apache-2.0 AND MIT

//! M4.D — table / row / cell LCS and row revision marking.
//!
//! Port of `ApplyLcsToTableRows` (:8241), `DoLcsAlgorithmForTable` (:8348),
//! `MarkRowsAsDeletedOrInserted` (:4216), and the
//! `rows_preserving_horizontal_partitions` gate that keeps whole rows for
//! a horizontal repartition outside Word mode. The classic DP LCS over rows
//! keyed on `sha1()` produces Deleted/Inserted/Unknown sequences; the row
//! marker pass turns those into `w:ins`/`w:del` children of each affected
//! row's `w:trPr`, keeping `w:trPrChange` last in `CT_TrPr` order so the
//! output survives Word's PDF-save path.

use super::atoms::{ComparisonUnit, ComparisonUnitGroup, CorrelatedSequence};
use super::{ComparisonUnitGroupType, CorrelationStatus, WmlComparerSettings};
use crate::namespaces::W;
use crate::xmllinq::{Dom, NodeId};

fn as_group(u: &ComparisonUnit) -> Option<&ComparisonUnitGroup> {
    match u {
        ComparisonUnit::Group(g) => Some(g),
        ComparisonUnit::Word(_) => None,
    }
}

/// `w:tbl`/`w:tr` ancestor of a group's FIRST descendant atom.
fn ancestor_named(
    dom: &Dom,
    g: &ComparisonUnitGroup,
    name: &crate::xmllinq::XName,
) -> Option<NodeId> {
    let cu = ComparisonUnit::Group(g.clone());
    let atoms = cu.descendant_atoms();
    let first = atoms.first()?;
    first
        .ancestor_elements
        .iter()
        .rev()
        .copied()
        .find(|&a| dom.name(a).as_ref() == Some(name))
}

/// M4.D.1 — `ApplyLcsToTableRows` (WmlComparer.ts :8241): classic DP LCS
/// over rows keyed on [`ComparisonUnit::sha1`], emitting
/// Deleted/Inserted/Unknown sequences in document order. The match list is
/// reversed so the output is forward order; an inconsistency between the
/// matched/deleted/inserted vectors and the row indexes is a `unreachable!`
/// bug rather than silent data loss.
pub fn apply_lcs_to_table_rows(
    rows1: &[ComparisonUnit],
    rows2: &[ComparisonUnit],
) -> Vec<CorrelatedSequence> {
    let m = rows1.len();
    let n = rows2.len();
    let mut lcs = vec![vec![0usize; n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            lcs[i][j] = if rows1[i - 1].sha1() == rows2[j - 1].sha1() {
                lcs[i - 1][j - 1] + 1
            } else {
                lcs[i - 1][j].max(lcs[i][j - 1])
            };
        }
    }
    let (mut ii, mut jj) = (m, n);
    let mut deleted = Vec::new();
    let mut inserted = Vec::new();
    let mut matched = Vec::new();
    while ii > 0 || jj > 0 {
        if ii > 0 && jj > 0 && rows1[ii - 1].sha1() == rows2[jj - 1].sha1() {
            matched.push((ii - 1, jj - 1));
            ii -= 1;
            jj -= 1;
        } else if jj > 0 && (ii == 0 || lcs[ii][jj - 1] >= lcs[ii - 1][jj]) {
            inserted.push(jj - 1);
            jj -= 1;
        } else {
            deleted.push(ii - 1);
            ii -= 1;
        }
    }
    matched.reverse();
    deleted.reverse();
    inserted.reverse();

    if m == 0 && n == 0 {
        return Vec::new();
    }
    let mut result = Vec::new();
    let (mut i1, mut i2) = (0usize, 0usize);
    let (mut mi, mut di, mut si) = (0usize, 0usize, 0usize);
    while i1 < m || i2 < n {
        if di < deleted.len() && i1 == deleted[di] {
            result.push(CorrelatedSequence::deleted(vec![rows1[i1].clone()]));
            di += 1;
            i1 += 1;
            continue;
        }
        if si < inserted.len() && i2 == inserted[si] {
            result.push(CorrelatedSequence::inserted(vec![rows2[i2].clone()]));
            si += 1;
            i2 += 1;
            continue;
        }
        if mi < matched.len() && i1 == matched[mi].0 && i2 == matched[mi].1 {
            result.push(CorrelatedSequence::paired(
                CorrelationStatus::Unknown,
                vec![rows1[i1].clone()],
                vec![rows2[i2].clone()],
            ));
            mi += 1;
            i1 += 1;
            i2 += 1;
            continue;
        }
        break; // unreachable: the DP emits a monotone del/ins/match ordering that
        // covers every row index exactly once. If this ever fires, the DP
        // or the matched/deleted/inserted vectors are inconsistent — fail
        // loudly rather than silently dropping rows.
    }
    if i1 < m || i2 < n {
        unreachable!(
            "apply_lcs_to_table_rows: matched/deleted/inserted exhausted without covering all rows (i1={}, m={}, i2={}, n={})",
            i1, m, i2, n
        );
    }
    result
}

/// One row operation from Word's shared-word alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordRowOp {
    Pair(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// M4.D.5 — Word's row alignment for paired tables with no identical rows
/// (Task 22, redline `3d4318d7e9`): `score(i, j)` is the number of shared
/// case-insensitive alphanumeric word tokens; global max-weight monotone
/// matching with gap cost 0; the backtrack deletes an old row on a tie,
/// inserts a new row on a tie, and pairs only when strictly better than
/// both; gaps between positive-score anchors fill positionally (pair, then
/// deleted rest, then inserted rest).
pub(crate) fn align_rows_by_shared_words(
    old: &[std::collections::HashSet<String>],
    new: &[std::collections::HashSet<String>],
) -> Vec<WordRowOp> {
    let (m, n) = (old.len(), new.len());
    let score = |i: usize, j: usize| old[i].intersection(&new[j]).count();
    let mut best = vec![vec![0usize; n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            best[i][j] = best[i - 1][j]
                .max(best[i][j - 1])
                .max(best[i - 1][j - 1] + score(i - 1, j - 1));
        }
    }
    // Backtrack: a tied deletion or insertion wins over pairing, so a pair
    // is an anchor only when strictly better than both one-sided moves.
    // (A zero-score diagonal can never be strictly better: it would need
    // `best[i-1][j-1] > best[i-1][j]`, against the table's monotonicity.)
    let mut anchors = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        if best[i - 1][j] == best[i][j] {
            i -= 1;
        } else if best[i][j - 1] == best[i][j] {
            j -= 1;
        } else {
            debug_assert_eq!(best[i - 1][j - 1] + score(i - 1, j - 1), best[i][j]);
            if score(i - 1, j - 1) > 0 {
                anchors.push((i - 1, j - 1));
            }
            i -= 1;
            j -= 1;
        }
    }
    anchors.sort_unstable();
    fill_positional_gaps(anchors, m, n)
}

/// Positional gap fill between sorted `anchors` and around them, to the
/// last cell of each side: a gap pairs as many cells as both sides hold,
/// then deletes the original's rest, then inserts the revision's.
fn fill_positional_gaps(
    anchors: Vec<(usize, usize)>,
    old_len: usize,
    new_len: usize,
) -> Vec<WordRowOp> {
    let mut ops = Vec::new();
    let (mut taken_old, mut taken_new) = (0usize, 0usize);
    for (a, b) in anchors.into_iter().chain([(old_len, new_len)]) {
        let (gap_old, gap_new) = (a - taken_old, b - taken_new);
        let paired = gap_old.min(gap_new);
        for t in 0..paired {
            ops.push(WordRowOp::Pair(taken_old + t, taken_new + t));
        }
        for t in paired..gap_old {
            ops.push(WordRowOp::Delete(taken_old + t));
        }
        for t in paired..gap_new {
            ops.push(WordRowOp::Insert(taken_new + t));
        }
        if (a, b) != (old_len, new_len) {
            ops.push(WordRowOp::Pair(a, b));
        }
        (taken_old, taken_new) = (a + 1, b + 1);
    }
    ops
}

/// The joined `w:t` text of a row as lowercase alphanumeric word tokens.
fn row_word_tokens(dom: &Dom, row: &ComparisonUnit) -> std::collections::HashSet<String> {
    let mut text = String::new();
    let mut previous_paragraph = None;
    for atom in row.descendant_atoms() {
        if dom.name_is(atom.content_element, &W::t()) {
            let paragraph = atom
                .ancestor_elements
                .iter()
                .rev()
                .copied()
                .find(|&node| dom.name_is(node, &W::p()));
            if previous_paragraph.is_some() && previous_paragraph != paragraph {
                text.push(' ');
            }
            text.push_str(&dom.value_str(atom.content_element));
            previous_paragraph = paragraph;
        } else if dom.name_is(atom.content_element, &W::name("tab"))
            || dom.name_is(atom.content_element, &W::name("br"))
            || dom.name_is(atom.content_element, &W::name("cr"))
        {
            text.push(' ');
        }
    }
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

fn table_has_merges(dom: &Dom, rows: &[ComparisonUnit]) -> bool {
    let tbl_name = W::tbl();
    rows.iter()
        .filter_map(as_group)
        .find_map(|g| ancestor_named(dom, g, &tbl_name))
        .is_some_and(|t| contains_merged(dom, t))
}

/// Word's shared-word row alignment owns this table pair when Word mode is
/// on, both sides have rows, no row is identical (the `sha1` LCS owns that
/// case), and neither table uses merges (those keep their dedicated
/// positional routes).
pub(crate) fn shared_word_row_sequences(
    dom: &Dom,
    rows1: &[ComparisonUnit],
    rows2: &[ComparisonUnit],
) -> Option<Vec<CorrelatedSequence>> {
    if rows1.is_empty() || rows2.is_empty() {
        return None;
    }
    if table_has_merges(dom, rows1) || table_has_merges(dom, rows2) {
        return None;
    }
    if rows1
        .iter()
        .any(|r1| rows2.iter().any(|r2| r1.sha1() == r2.sha1()))
    {
        return None;
    }
    let old: Vec<_> = rows1.iter().map(|r| row_word_tokens(dom, r)).collect();
    let new: Vec<_> = rows2.iter().map(|r| row_word_tokens(dom, r)).collect();
    // Content-free rows carry no signal to score; the routes below pair
    // them. A row whose paragraph mark survives is never stamped deleted
    // (`mark_fully_revised_rows`, #1672).
    if !old.iter().any(|t| !t.is_empty()) || !new.iter().any(|t| !t.is_empty()) {
        return None;
    }
    Some(
        align_rows_by_shared_words(&old, &new)
            .into_iter()
            .map(|op| match op {
                WordRowOp::Pair(a, b) => CorrelatedSequence::paired(
                    CorrelationStatus::Unknown,
                    vec![rows1[a].clone()],
                    vec![rows2[b].clone()],
                ),
                WordRowOp::Delete(a) => CorrelatedSequence::deleted(vec![rows1[a].clone()]),
                WordRowOp::Insert(b) => CorrelatedSequence::inserted(vec![rows2[b].clone()]),
            })
            .collect(),
    )
}

fn contains_merged(dom: &Dom, tbl: NodeId) -> bool {
    !dom.descendants(tbl, Some(&W::v_merge())).is_empty()
        || !dom.descendants(tbl, Some(&W::grid_span())).is_empty()
}

/// #152 — Windows Word 2024 pairs a paired row's cells by their content,
/// wherever the extra cell sits: cells of one text pair across positions
/// (a surviving cell with its twin, even when a middle cell was inserted
/// or deleted before it), and only the gaps between those anchors fill
/// positionally, which is where a repartition's boundaries still mesh. So
/// the extra cell stays its own `w:tc` — the wholly inserted or wholly
/// deleted one — instead of folding its text into a positional neighbour.
/// An exact match outranks a partial one ([`align_cells`]): a cell whose
/// words another cell contains is no anchor while a cell of its own text
/// is in the row.
///
/// The pairing is taken only where the cell marks can carry it. `None`
/// leaves the row to the positional zip, the mesh Mac Word 16 writes
/// (#1817), and that is also where these rows stay:
///
/// - a row whose cells carry no words, which give the alignment no signal;
/// - two cells alike in text and properties, which leave which of them is
///   the new or the gone one a guess ([`CellFace::twins_ambiguous`]);
/// - a row needing both an inserted and a deleted cell: its marks are of
///   one type, by net count, and the other type's cell would survive
///   resolution as an empty column;
/// - a deletion Accept All would not leave the revision's spans, where
///   the positional pairing would ([`moves_a_span`]).
pub(crate) fn shared_word_cell_sequences(
    dom: &Dom,
    cells1: &[ComparisonUnit],
    cells2: &[ComparisonUnit],
    settings: &WmlComparerSettings,
) -> Option<Vec<CorrelatedSequence>> {
    if settings.word_platform != super::WordPlatform::Windows {
        return None;
    }
    if cells1.is_empty() || cells2.is_empty() {
        return None;
    }
    let old: Vec<CellFace> = cells1
        .iter()
        .map(|c| CellFace::of(dom, c))
        .collect::<Option<_>>()?;
    let new: Vec<CellFace> = cells2
        .iter()
        .map(|c| CellFace::of(dom, c))
        .collect::<Option<_>>()?;
    let ops = cell_ops(&old, &new)?;
    // Without format tracking a deleted cell keeps its own span, which
    // [`live_row`] does not model.
    if settings.detect_format_changes
        && ops.iter().any(|op| matches!(op, WordRowOp::Delete(_)))
        && moves_a_span(dom, cells1, cells2, &ops)
    {
        return None;
    }
    let contents = |u: &ComparisonUnit| match u {
        ComparisonUnit::Group(g) => g.contents.clone(),
        ComparisonUnit::Word(_) => vec![],
    };
    Some(
        ops.into_iter()
            .map(|op| match op {
                WordRowOp::Pair(a, b) => CorrelatedSequence::paired(
                    CorrelationStatus::Unknown,
                    vec![cells1[a].clone()],
                    vec![cells2[b].clone()],
                ),
                WordRowOp::Delete(a) => CorrelatedSequence::deleted(contents(&cells1[a])),
                WordRowOp::Insert(b) => CorrelatedSequence::inserted(contents(&cells2[b])),
            })
            .collect(),
    )
}

/// Two rows' cells paired by content where the cell marks can carry it
/// ([`shared_word_cell_sequences`]); `None` where they cannot.
fn cell_ops(old: &[CellFace], new: &[CellFace]) -> Option<Vec<WordRowOp>> {
    if !old.iter().any(|c| !c.words.is_empty()) || !new.iter().any(|c| !c.words.is_empty()) {
        return None;
    }
    if CellFace::twins_ambiguous(old, new) {
        return None;
    }
    let ops = align_cells(old, new);
    let (inserted, deleted) = (
        ops.iter().any(|op| matches!(op, WordRowOp::Insert(_))),
        ops.iter().any(|op| matches!(op, WordRowOp::Delete(_))),
    );
    if inserted && deleted { None } else { Some(ops) }
}

/// What a row's cell shows a pairing: its words ([`row_word_tokens`]), its
/// text and its properties.
struct CellFace {
    words: std::collections::HashSet<String>,
    /// The cell's blocks in order, each behind a separator with its kind
    /// and the text of each of its paragraphs: two cells of one text are
    /// one cell only where a paragraph faces a paragraph and a nested
    /// table a nested table.
    text: String,
    /// Its `w:tcPr` ([`super::produce::props_signature`]), which tells two
    /// cells of one text apart where nothing else does.
    props: String,
}

impl CellFace {
    fn of(dom: &Dom, cell: &ComparisonUnit) -> Option<Self> {
        let tc = cell_container(dom, cell)?;
        Some(CellFace {
            words: row_word_tokens(dom, cell),
            text: cell_text(dom, tc),
            props: dom
                .element(tc, &W::tc_pr())
                .map_or_else(String::new, |pr| super::produce::props_signature(dom, pr)),
        })
    }

    /// How alike two cells are, the closer the higher: twins, of one text
    /// and one properties (2); of one text (1), a blank cell's text being
    /// no text unless the properties say so; else not at all (0).
    fn likeness(&self, other: &CellFace) -> u32 {
        if self.text != other.text {
            0
        } else if self.props == other.props {
            2
        } else if self.words.is_empty() {
            0
        } else {
            1
        }
    }

    /// Whether two cells of either row could each be one cell of the
    /// other's: a cell with two twins, or with two cells of its text and
    /// no twin. Which of them is the new or the gone cell is then not a
    /// thing to guess, and the row keeps its positional marks.
    fn twins_ambiguous(old: &[CellFace], new: &[CellFace]) -> bool {
        let rivals = |cell: &CellFace, others: &[CellFace], rank: u32| {
            others.iter().filter(|o| cell.likeness(o) == rank).count()
        };
        let unclear = |cell: &CellFace, others: &[CellFace]| {
            let twins = rivals(cell, others, 2);
            twins > 1 || (twins == 0 && rivals(cell, others, 1) > 1)
        };
        old.iter().any(|c| unclear(c, new)) || new.iter().any(|c| unclear(c, old))
    }
}

/// The `w:tc` every atom of a cell group sits in. A cell's atoms can start
/// inside a nested table, so the nearest `w:tc` of its first atom may be
/// an inner cell's: the cell is the deepest `w:tc` they all share.
fn cell_container(dom: &Dom, cell: &ComparisonUnit) -> Option<NodeId> {
    let atoms = cell.descendant_atoms();
    let first = atoms.first()?;
    first.ancestor_elements.iter().rev().copied().find(|&a| {
        dom.name_is(a, &W::tc()) && atoms.iter().all(|atom| atom.ancestor_elements.contains(&a))
    })
}

/// A cell's text, block by block and paragraph by paragraph.
fn cell_text(dom: &Dom, tc: NodeId) -> String {
    let mut text = String::new();
    for block in dom.elements(tc, None) {
        if dom.name_is(block, &W::tc_pr()) {
            continue;
        }
        text.push('\u{1}');
        if let Some(name) = dom.name(block) {
            text.push_str(name.local_name());
        }
        let paragraphs = if dom.name_is(block, &W::p()) {
            vec![block]
        } else {
            dom.descendants(block, Some(&W::p()))
        };
        for p in paragraphs {
            text.push('\u{2}');
            for t in dom.descendants(p, Some(&W::t())) {
                text.push_str(&dom.value_str(t));
            }
        }
    }
    text
}

/// The cells' alignment: anchors where cells pair by content, the gaps
/// between them positionally. As [`align_rows_by_shared_words`] over the
/// pairs by (likeness, shared words), ranked as a pair: one exact match
/// outranks any number of shared words.
fn align_cells(old: &[CellFace], new: &[CellFace]) -> Vec<WordRowOp> {
    let (m, n) = (old.len(), new.len());
    let score = |i: usize, j: usize| {
        (
            u64::from(old[i].likeness(&new[j])),
            old[i].words.intersection(&new[j].words).count() as u64,
        )
    };
    let mut best = vec![vec![(0u64, 0u64); n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            let (twins, words) = score(i - 1, j - 1);
            let (a, b) = best[i - 1][j - 1];
            best[i][j] = best[i - 1][j]
                .max(best[i][j - 1])
                .max((a + twins, b + words));
        }
    }
    let mut anchors = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        if best[i - 1][j] == best[i][j] {
            i -= 1;
        } else if best[i][j - 1] == best[i][j] {
            j -= 1;
        } else {
            if score(i - 1, j - 1) != (0, 0) {
                anchors.push((i - 1, j - 1));
            }
            i -= 1;
            j -= 1;
        }
    }
    anchors.sort_unstable();
    fill_positional_gaps(anchors, m, n)
}

/// A row's cells as `ops` pair them: the live `gridSpan` of each, before
/// the fit, and whether it carries `cellDel`. A deleted cell takes the
/// live properties of the cell before it and loses its own span
/// ([`super::produce::take_revision_cell_props`]).
fn live_row(ops: &[WordRowOp], new_spans: &[u64]) -> (Vec<u64>, Vec<bool>) {
    ops.iter()
        .map(|op| match op {
            WordRowOp::Pair(_, b) | WordRowOp::Insert(b) => {
                (new_spans.get(*b).copied().unwrap_or(1), false)
            }
            WordRowOp::Delete(_) => (1, true),
        })
        .unzip()
}

/// The `gridSpan`s Accept All leaves a meshed row with. The live spans are
/// fitted to the revision's grid as [`super::produce::fit_spans`] fits
/// them, the later cells giving up theirs first. Then each deleted cell's
/// column joins the cell before it, as `accept_deleted_cells_transform`
/// joins it; a deleted cell at the row's head simply goes.
fn accepted_spans(live: &[u64], deleted: &[bool], columns: u64) -> Vec<u64> {
    let mut used = 0u64;
    let mut accepted: Vec<u64> = Vec::with_capacity(live.len());
    for (i, (&span, &gone)) in live.iter().zip(deleted).enumerate() {
        let after = (live.len() - i - 1) as u64;
        let fitted = span.min(columns.saturating_sub(used).saturating_sub(after).max(1));
        used += fitted;
        if !gone {
            accepted.push(fitted);
        } else if let Some(before) = accepted.last_mut() {
            *before += 1;
        }
    }
    accepted
}

/// Whether the content pairing's deletion would not leave Accept All the
/// revision's spans, where the positional pairing's would. The live spans
/// are fitted to the revision's grid, which the deleted cell's column
/// makes trimmer, and Accept All joins each deleted cell's column to the
/// cell before it: a deleted cell before a spanning survivor widens the
/// wrong cell, and one at the row's head leaves a column of the survivor's
/// trimmed away. The row then keeps the positional mesh, whose accept does
/// give the revised row.
fn moves_a_span(
    dom: &Dom,
    cells1: &[ComparisonUnit],
    cells2: &[ComparisonUnit],
    ops: &[WordRowOp],
) -> bool {
    let Some(new_row) = row_container(dom, &cells2[0]) else {
        return false;
    };
    let new_spans = row_spans(dom, new_row);
    let Some(columns) = super::produce::row_grid_columns(dom, new_row) else {
        return false;
    };
    let leaves = |ops: &[WordRowOp]| {
        let (live, deleted) = live_row(ops, &new_spans);
        accepted_spans(&live, &deleted, u64::from(columns))
    };
    leaves(ops) != new_spans
        && leaves(&fill_positional_gaps(
            Vec::new(),
            cells1.len(),
            cells2.len(),
        )) == new_spans
}

/// A row's cells' `gridSpan`s, in order.
fn row_spans(dom: &Dom, tr: NodeId) -> Vec<u64> {
    let mut edge = 0u64;
    row_partition(dom, tr)
        .into_iter()
        .map(|next| {
            let span = next - edge;
            edge = next;
            span
        })
        .collect()
}

fn positional_rows(rows1: &[ComparisonUnit], rows2: &[ComparisonUnit]) -> Vec<CorrelatedSequence> {
    rows1
        .iter()
        .zip(rows2.iter())
        .map(|(r1, r2)| {
            CorrelatedSequence::paired(
                CorrelationStatus::Unknown,
                vec![r1.clone()],
                vec![r2.clone()],
            )
        })
        .collect()
}

/// Positional row pairing for unequal row counts: zip `min(len)` pairs as
/// Unknown (cell-level LCS follows), then pure del/ins for the longer side's
/// remainder. Word-mode uses this when one table has vMerge/gridSpan and the
/// structure hashes differ — whole-table del+ins shreds the GT shape
/// (batch_to_fix pair 02: cell 0 is `AAA[D:R1C1]`, not a deleted base row
/// followed by an inserted next row).
fn positional_rows_with_remainder(
    rows1: &[ComparisonUnit],
    rows2: &[ComparisonUnit],
) -> Vec<CorrelatedSequence> {
    let n = rows1.len().min(rows2.len());
    let mut out = Vec::with_capacity(rows1.len() + rows2.len());
    for i in 0..n {
        out.push(CorrelatedSequence::paired(
            CorrelationStatus::Unknown,
            vec![rows1[i].clone()],
            vec![rows2[i].clone()],
        ));
    }
    for r in &rows1[n..] {
        out.push(CorrelatedSequence::deleted(vec![r.clone()]));
    }
    for r in &rows2[n..] {
        out.push(CorrelatedSequence::inserted(vec![r.clone()]));
    }
    out
}

/// Physical cell boundaries, independent of vertical merges and nested tables.
/// A row's atoms can start inside a nested table; use their deepest COMMON row
/// ancestor so that an inner row cannot masquerade as the outer row's geometry.
pub(crate) fn row_container(dom: &Dom, row: &ComparisonUnit) -> Option<NodeId> {
    let atoms = row.descendant_atoms();
    let first = atoms.first()?;
    let ancestor = first.ancestor_elements.iter().rev().copied().find(|&a| {
        dom.name_is(a, &W::tr()) && atoms.iter().all(|atom| atom.ancestor_elements.contains(&a))
    })?;
    Some(ancestor)
}

fn horizontal_cell_partition(dom: &Dom, row: &ComparisonUnit) -> Option<Vec<u64>> {
    Some(row_partition(dom, row_container(dom, row)?))
}

/// A `w:tr`'s cell boundaries: the grid column each of its cells ends at.
pub(crate) fn row_partition(dom: &Dom, tr: NodeId) -> Vec<u64> {
    let mut edge = 0u64;
    dom.elements(tr, Some(&W::tc()))
        .into_iter()
        .map(|tc| {
            let span = dom
                .element(tc, &W::tc_pr())
                .and_then(|pr| dom.element(pr, &W::grid_span()))
                .and_then(|span| dom.attribute(span, &W::val()))
                .and_then(|val| val.parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            edge += u64::from(span);
            edge
        })
        .collect()
}

/// Word pairs an original table with one revised table (#1817: in w23 the
/// original's table pairs with the first of two adjacent revised tables, and
/// the second stays a table of its own). In Word mode, rows that H4 flattened
/// out of several tables therefore pair table by table: in order, each table
/// with the one sharing the most rows, the earlier one when they share none.
/// The tables left over are deleted or inserted whole. `None` when each side's
/// rows come from one table, or outside Word mode.
pub(crate) fn rows_by_table(
    dom: &Dom,
    original: &[ComparisonUnit],
    revised: &[ComparisonUnit],
    settings: &WmlComparerSettings,
) -> Option<Vec<CorrelatedSequence>> {
    if !settings.merge_replaced_paragraphs {
        return None;
    }
    let tables = |rows: &[ComparisonUnit]| -> Vec<Vec<ComparisonUnit>> {
        crate::util::group_adjacent(rows.iter().cloned(), |row| {
            row_container(dom, row)
                .and_then(|tr| dom.ancestors(tr, Some(&W::tbl())).first().copied())
        })
        .into_iter()
        .map(|(_, rows)| rows)
        .collect()
    };
    let (old, new) = (tables(original), tables(revised));
    if old.len() < 2 && new.len() < 2 {
        return None;
    }
    let shared = |a: &[ComparisonUnit], b: &[ComparisonUnit]| {
        shared_rows(
            a.iter().map(ComparisonUnit::sha1),
            b.iter().map(ComparisonUnit::sha1),
        )
    };
    // best[i][j]: (rows shared, tables paired) over old[i..] and new[j..].
    let (m, n) = (old.len(), new.len());
    let mut best = vec![vec![(0usize, 0usize); n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            let (s, p) = best[i + 1][j + 1];
            best[i][j] = (s + shared(&old[i], &new[j]), p + 1)
                .max(best[i][j + 1])
                .max(best[i + 1][j]);
        }
    }
    let mut out = Vec::new();
    let (mut old, mut new) = (old.into_iter(), new.into_iter());
    let (mut i, mut j) = (0, 0);
    while i < m || j < n {
        let pairs = i < m && j < n && {
            let (s, p) = best[i + 1][j + 1];
            best[i][j] == (s + shared(&old.as_slice()[0], &new.as_slice()[0]), p + 1)
        };
        if pairs {
            let (a, b) = (old.next()?, new.next()?);
            out.push(CorrelatedSequence::paired(CorrelationStatus::Unknown, a, b));
            (i, j) = (i + 1, j + 1);
        } else if j < n && (i == m || best[i][j] == best[i][j + 1]) {
            out.push(CorrelatedSequence::inserted(new.next()?));
            j += 1;
        } else {
            out.push(CorrelatedSequence::deleted(old.next()?));
            i += 1;
        }
    }
    Some(out)
}

/// A horizontal repartition — a paired row whose cell boundaries moved — in
/// Word mode is meshed the way Word 16 meshes it (#1817; 21 Word Compare
/// redlines in jubarte-loop/fix23/ab1817): the rows pair and the cells keep
/// their own revisions, so `None` here. The other modes keep complete
/// rows under row revisions ([`rows_preserving_horizontal_partitions`]),
/// which conserves both source shapes: Word's mesh gives up the round trip
/// (its Reject All keeps B's extra cell, its Accept All A's), and a
/// row-level revision cannot carry a changed cell count.
pub(crate) fn rows_preserving_horizontal_partitions_for(
    dom: &Dom,
    original: &[ComparisonUnit],
    revised: &[ComparisonUnit],
    settings: &WmlComparerSettings,
) -> Option<Vec<CorrelatedSequence>> {
    if settings.merge_replaced_paragraphs {
        return None;
    }
    rows_preserving_horizontal_partitions(dom, original, revised)
}

/// Complete revised/original rows under ordinary row revisions for every
/// paired row whose horizontal partition differs. An unmatched cell's atoms
/// would otherwise lose their cell group, and closing marks could give it
/// another cell's revised properties; this conserves both source shapes.
pub(crate) fn rows_preserving_horizontal_partitions(
    dom: &Dom,
    rows1: &[ComparisonUnit],
    rows2: &[ComparisonUnit],
) -> Option<Vec<CorrelatedSequence>> {
    let differs = |a: &ComparisonUnit, b: &ComparisonUnit| match (
        horizontal_cell_partition(dom, a),
        horizontal_cell_partition(dom, b),
    ) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    if !rows1.iter().zip(rows2).any(|(a, b)| differs(a, b)) {
        return None;
    }
    let mut out = Vec::new();
    let n = rows1.len().min(rows2.len());
    for (a, b) in rows1[..n].iter().zip(&rows2[..n]) {
        if differs(a, b) {
            out.push(CorrelatedSequence::inserted(vec![b.clone()]));
            out.push(CorrelatedSequence::deleted(vec![a.clone()]));
        } else {
            out.push(CorrelatedSequence::paired(
                CorrelationStatus::Unknown,
                vec![a.clone()],
                vec![b.clone()],
            ));
        }
    }
    out.extend(
        rows1[n..]
            .iter()
            .map(|a| CorrelatedSequence::deleted(vec![a.clone()])),
    );
    out.extend(
        rows2[n..]
            .iter()
            .map(|b| CorrelatedSequence::inserted(vec![b.clone()])),
    );
    Some(out)
}

/// M4.D.2/D.3 — `DoLcsAlgorithmForTable` (WmlComparer.ts :8348):
/// single-table-vs-single-table dispatch. Tries horizontal-partition
/// preservation first, then a row-level LCS on same-row-count content
/// differences, then a merged-cell / structure-hash fallback. `None` means
/// "the caller should fall back to whole-table del+ins".
pub fn do_lcs_algorithm_for_table(
    dom: &Dom,
    cul1: &[ComparisonUnit],
    cul2: &[ComparisonUnit],
    settings: &WmlComparerSettings,
) -> Option<Vec<CorrelatedSequence>> {
    let g1 = as_group(cul1.first()?)?;
    let g2 = as_group(cul2.first()?)?;
    let rows1 = &g1.contents;
    let rows2 = &g2.contents;
    // M4.D.5 — Word's shared-word row alignment owns pairs with no identical
    // rows in Word mode; every other shape keeps its route below.
    if settings.merge_replaced_paragraphs
        && let Some(rows) = shared_word_row_sequences(dom, rows1, rows2)
    {
        return Some(rows);
    }
    if let Some(rows) = rows_preserving_horizontal_partitions_for(dom, rows1, rows2, settings) {
        return Some(rows);
    }

    // same-row-count path
    if rows1.len() == rows2.len() {
        let total = rows1.len();
        let can_collapse = rows1
            .iter()
            .zip(rows2.iter())
            .all(|(r1, r2)| r1.correlated_sha1() == r2.correlated_sha1());
        let hash_diff = rows1
            .iter()
            .zip(rows2.iter())
            .filter(|(r1, r2)| r1.sha1() != r2.sha1())
            .count();
        // FAITHFUL — mirrored from WmlComparer.cs:7912-7918 (DoLcsAlgorithmForTable
        // same-row-count content-LCS heuristic). Guards the "mostly-equal table with
        // a few changed rows" case: do not collapse positionally when at least two
        // rows differ but most still match, fall through to row-level LCS.
        let use_content_lcs = hash_diff > 1 && hash_diff < total && hash_diff > total / 3;
        if can_collapse && use_content_lcs && total >= 7 {
            let r = apply_lcs_to_table_rows(rows1, rows2);
            if !r.is_empty() {
                return Some(r);
            }
        }
        if can_collapse {
            return Some(positional_rows(rows1, rows2));
        }
    }

    // merged-cell / structure-hash fallback
    let tbl_name = W::tbl();
    let left_merged = ancestor_named(dom, g1, &tbl_name).is_some_and(|t| contains_merged(dom, t));
    let right_merged = ancestor_named(dom, g2, &tbl_name).is_some_and(|t| contains_merged(dom, t));
    if left_merged || right_merged {
        if let (Some(s1), Some(s2)) = (&g1.structure_sha1_hash, &g2.structure_sha1_hash)
            && s1 == s2
        {
            return Some(positional_rows(rows1, rows2));
        }
        // Word-mode: still positionally pair rows so cells can mix (pair 02 /
        // table-bookmark-end_table-vmerge-colspan GT: first cell holds both
        // ins AAA and del R1C1). Faithful keeps C# whole-table del+ins.
        if settings.merge_replaced_paragraphs {
            return Some(positional_rows_with_remainder(rows1, rows2));
        }
        return Some(vec![
            CorrelatedSequence::deleted(rows1.to_vec()),
            CorrelatedSequence::inserted(rows2.to_vec()),
        ]);
    }
    None
}

/// M4.D.4 — `MarkRowsAsDeletedOrInserted` (:4216): for each Deleted/Inserted
/// sequence, add `w:del`/`w:ins` into each Row's `w:trPr` (created as first child
/// if absent). Explicit whole-Table lifetimes mark their descendant rows;
/// a Row lifetime marks only its own common row, including nested content.
pub fn mark_rows_as_deleted_or_inserted(
    dom: &mut Dom,
    settings: &WmlComparerSettings,
    sequences: &[CorrelatedSequence],
    next_id: &mut u32,
) {
    let tr_name = W::tr();
    let mut marked = std::collections::HashSet::new();
    for cs in sequences {
        let (units, rev_name) = match cs.correlation_status {
            CorrelationStatus::Deleted => (cs.com_units_1.as_ref(), W::del()),
            CorrelationStatus::Inserted => (cs.com_units_2.as_ref(), W::ins()),
            _ => continue,
        };
        let Some(units) = units else { continue };
        for unit in units {
            let Some(g) = as_group(unit) else { continue };
            let owner_name = match g.group_type {
                ComparisonUnitGroupType::Row => tr_name.clone(),
                ComparisonUnitGroupType::Table => W::tbl(),
                _ => continue,
            };
            let atoms = unit.descendant_atoms();
            let Some(first) = atoms.first() else { continue };
            // A nested table's first atom is also inside its outer row. The
            // lifecycle unit owns the deepest common container, not every
            // row ancestor of that atom.
            let Some(owner) = first.ancestor_elements.iter().rev().copied().find(|&node| {
                dom.name_is(node, &owner_name)
                    && atoms
                        .iter()
                        .all(|atom| atom.ancestor_elements.contains(&node))
            }) else {
                continue;
            };
            let rows = if g.group_type == ComparisonUnitGroupType::Table {
                dom.descendants(owner, Some(&tr_name))
            } else {
                vec![owner]
            };
            for tr in rows {
                if !marked.insert(tr) {
                    continue;
                }
                let trpr = row_properties(dom, tr);
                let rev = dom.new_element(rev_name.clone());
                dom.set_attribute_value(rev, &W::author(), Some(&settings.author_for_revisions));
                dom.set_attribute_value(rev, &W::id(), Some(&next_id.to_string()));
                *next_id += 1;
                dom.set_attribute_value(rev, &W::date(), Some(&settings.date_time_for_revisions));
                add_row_mark(dom, trpr, rev);
            }
        }
    }
}

/// The row's `w:trPr`, created when absent after a `w:tblPrEx` (CT_Row
/// order), else as the row's first child.
pub(crate) fn row_properties(dom: &mut Dom, tr: NodeId) -> NodeId {
    if let Some(p) = dom.element(tr, &W::tr_pr()) {
        return p;
    }
    let p = dom.new_element(W::tr_pr());
    match dom.element(tr, &W::tbl_pr_ex()) {
        Some(ex) => dom.add_after_self(ex, p),
        None => dom.add_first(tr, p),
    }
    p
}

/// Add a row's `w:ins` / `w:del` to its `w:trPr`: CT_TrPr keeps them ahead
/// of a `w:trPrChange` (acce1b593c's header rows wrote the mark after it:
/// the schema rejects that, and Word timed out saving the redline as PDF).
pub(crate) fn add_row_mark(dom: &mut Dom, trpr: NodeId, rev: NodeId) {
    match dom.element(trpr, &W::name("trPrChange")) {
        Some(change) => dom.add_before_self(change, rev),
        None => dom.add(trpr, rev),
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod row_mark_tests {
    use super::*;

    fn child_names(dom: &Dom, n: NodeId) -> Vec<String> {
        dom.elements(n, None)
            .into_iter()
            .filter_map(|c| dom.name(c).map(|x| x.local_name().to_string()))
            .collect()
    }

    #[test]
    fn a_row_mark_goes_before_the_row_property_change() {
        // acce1b593c vs 4e2d5a0b0c: header rows came out as
        // jc, trPrChange, del, which the validator rejects.
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(
            r#"<w:trPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:jc w:val="center"/><w:trPrChange w:id="1" w:author="A" w:date="1970-01-01T00:00:00Z"><w:trPr/></w:trPrChange></w:trPr>"#,
        );
        let trpr = dom.root(doc).expect("trPr");
        let del = dom.new_element(W::del());
        add_row_mark(&mut dom, trpr, del);
        assert_eq!(child_names(&dom, trpr), ["jc", "del", "trPrChange"]);

        let doc = dom.parse_xdocument(
            r#"<w:trPr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:jc w:val="center"/></w:trPr>"#,
        );
        let plain = dom.root(doc).expect("trPr");
        let ins = dom.new_element(W::ins());
        add_row_mark(&mut dom, plain, ins);
        assert_eq!(child_names(&dom, plain), ["jc", "ins"]);
    }
}
#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod horizontal_partition_tests {
    use super::*;

    fn cell(span: u32, width: u32, shade: &str, text: &str) -> String {
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/><w:gridSpan w:val=\"{span}\"/><w:shd w:val=\"clear\" w:fill=\"{shade}\"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"
        )
    }
    fn table(cells: &str) -> String {
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&format!("<w:tr xmlns:w=\"{}\">{cells}</w:tr>", W::URI,));
        let row = dom.root(doc).unwrap();
        let columns: u32 = dom
            .elements(row, Some(&W::tc()))
            .into_iter()
            .map(|tc| {
                dom.element(tc, &W::tc_pr())
                    .and_then(|pr| dom.element(pr, &W::grid_span()))
                    .and_then(|span| dom.attribute(span, &W::val()))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1)
            })
            .sum();
        let columns = columns.max(1);
        let grid: String = (0..columns)
            .map(|i| {
                let width = 5000 / columns + u32::from(i == columns - 1) * (5000 % columns);
                format!("<w:gridCol w:w=\"{width}\"/>")
            })
            .collect();
        format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr><w:trPr><w:trHeight w:val=\"360\"/></w:trPr>{cells}</w:tr></w:tbl>"
        )
    }
    fn package(body: &str) -> Vec<u8> {
        let mut pkg = crate::opc::PartFs::open(include_bytes!(
            "../../../../tests/fixtures/relids/image_doc.docx"
        ))
        .unwrap();
        pkg.set_part("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:p/><w:sectPr/></w:body></w:document>").into_bytes());
        pkg.to_zip().unwrap()
    }
    fn prop(dom: &Dom, n: NodeId) -> String {
        let mut attrs: Vec<_> = dom
            .attributes_iter(n)
            .map(|(k, v)| format!("{}={v}", k.local_name()))
            .collect();
        attrs.sort();
        let mut kids: Vec<_> = dom
            .elements(n, None)
            .into_iter()
            .map(|c| prop(dom, c))
            .collect();
        kids.sort();
        format!("{}:{attrs:?}:{kids:?}", dom.name(n).unwrap().local_name())
    }
    type CellState = (String, String);
    type RowState = (String, Vec<CellState>);
    fn geometry(bytes: &[u8]) -> Vec<Vec<RowState>> {
        let pkg = crate::opc::PartFs::open(bytes).unwrap();
        let xml = std::str::from_utf8(pkg.part_bytes("word/document.xml").unwrap()).unwrap();
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(xml);
        let root = dom.root(doc).unwrap();
        dom.descendants(root, Some(&W::tbl()))
            .into_iter()
            .map(|tbl| {
                dom.elements(tbl, Some(&W::tr()))
                    .into_iter()
                    .map(|tr| {
                        let row_props = dom
                            .element(tr, &W::tr_pr())
                            .filter(|&p| !dom.elements(p, None).is_empty())
                            .map(|p| prop(&dom, p))
                            .unwrap_or_default();
                        let cells = dom
                            .elements(tr, Some(&W::tc()))
                            .into_iter()
                            .map(|tc| {
                                let props = dom
                                    .element(tc, &W::tc_pr())
                                    .map(|p| prop(&dom, p))
                                    .unwrap_or_default();
                                let text = dom
                                    .descendants(tc, Some(&W::t()))
                                    .into_iter()
                                    .map(|t| dom.value(t))
                                    .collect();
                                (props, text)
                            })
                            .collect();
                        (row_props, cells)
                    })
                    .collect()
            })
            .collect()
    }
    fn grids(bytes: &[u8]) -> Vec<Vec<String>> {
        let pkg = crate::opc::PartFs::open(bytes).unwrap();
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
        let root = dom.root(doc).unwrap();
        dom.descendants(root, Some(&W::tbl()))
            .into_iter()
            .map(|tbl| {
                dom.element(tbl, &W::name("tblGrid"))
                    .map(|grid| {
                        dom.elements(grid, Some(&W::grid_col()))
                            .into_iter()
                            .map(|column| prop(&dom, column))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn horizontal_repartition_roundtrips_source_cells_properties_and_nested_tables() {
        let long = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";
        let two = table(&(cell(1, 2500, "AAAAAA", long) + &cell(1, 2500, "BBBBBB", "Right")));
        let spanning = table(&cell(2, 5000, "CCCCCC", long));
        let left_edges =
            table(&(cell(1, 1600, "AAAAAA", long) + &cell(2, 3400, "BBBBBB", "Right")));
        let right_edges =
            table(&(cell(2, 3400, "CCCCCC", long) + &cell(1, 1600, "DDDDDD", "Right")));
        let nested_a = table(&cell(2, 5000, "EEEEEE", long))
            .replace("</w:tc>", &format!("{two}<w:p/></w:tc>"));
        let nested_b = table(&cell(2, 5000, "EEEEEE", long))
            .replace("</w:tc>", &format!("{spanning}<w:p/></w:tc>"));
        let prose =
            "<w:p><w:r><w:t>The supplementary paragraph explains the table.</w:t></w:r></w:p>";
        let before = format!("{prose}{two}");
        let after = format!("{two}{prose}");
        for (a, b) in [
            (&two, &spanning),
            (&spanning, &two),
            (&left_edges, &right_edges),
            (&nested_a, &nested_b),
            (&nested_b, &nested_a),
            (&before, &spanning),
            (&after, &spanning),
            (&spanning, &before),
            (&spanning, &after),
        ] {
            let a = package(a);
            let b = package(b);
            // Outside Word mode only: Word's mesh gives up this round trip
            // (word_mode_meshes_horizontal_repartitions_like_word).
            {
                let settings = WmlComparerSettings::powertools_faithful();
                let compared =
                    crate::document_comparer::compare_documents_with_settings(&a, &b, &settings)
                        .unwrap();
                let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
                let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
                assert_eq!(
                    geometry(&accepted),
                    geometry(&b),
                    "accepted cell/row geometry"
                );
                assert_eq!(
                    geometry(&rejected),
                    geometry(&a),
                    "rejected cell/row geometry"
                );
                assert_eq!(grids(&accepted), grids(&b), "accepted authored grids");
                assert_eq!(grids(&rejected), grids(&a), "rejected authored grids");
                assert_eq!(body_paragraph_texts(&accepted), body_paragraph_texts(&b));
                assert_eq!(body_paragraph_texts(&rejected), body_paragraph_texts(&a));
            }
        }
    }
    fn offset_table(before: u32, after: u32, cells: &str) -> String {
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&format!("<w:tr xmlns:w=\"{}\">{cells}</w:tr>", W::URI));
        let row = dom.root(doc).unwrap();
        let occupied: u32 = dom
            .elements(row, Some(&W::tc()))
            .into_iter()
            .map(|tc| {
                dom.element(tc, &W::tc_pr())
                    .and_then(|pr| dom.element(pr, &W::grid_span()))
                    .and_then(|span| dom.attribute(span, &W::val()))
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1)
            })
            .sum();
        assert_eq!(before + occupied + after, 3, "authored three-column grid");
        format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"6000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:trPr><w:gridBefore w:val=\"{before}\"/><w:gridAfter w:val=\"{after}\"/><w:wBefore w:w=\"{}\" w:type=\"dxa\"/><w:wAfter w:w=\"{}\" w:type=\"dxa\"/><w:trHeight w:val=\"360\"/></w:trPr>{cells}</w:tr></w:tbl>",
            2000 * before,
            2000 * after,
        )
    }

    #[test]
    fn horizontal_row_offsets_roundtrip_exact_authored_grid_and_row_properties() {
        let text = "The shared contractual paragraph identifies the table row and its original cell ownership.";
        let cells = cell(1, 2000, "AAAAAA", text) + &cell(1, 2000, "BBBBBB", "Right cell");
        let left = offset_table(0, 1, &cells);
        let right = offset_table(1, 0, &cells);
        let spanning = offset_table(1, 0, &cell(2, 4000, "CCCCCC", text));
        for (original, revised) in [
            (&left, &right),
            (&right, &left),
            (&left, &spanning),
            (&spanning, &left),
        ] {
            let a = package(original);
            let b = package(revised);
            // Outside Word mode only: Word's mesh gives up this round trip
            // (word_mode_meshes_horizontal_repartitions_like_word).
            {
                let settings = WmlComparerSettings::powertools_faithful();
                let compared =
                    crate::document_comparer::compare_documents_with_settings(&a, &b, &settings)
                        .unwrap();
                let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
                let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
                assert_eq!(
                    geometry(&accepted),
                    geometry(&b),
                    "accepted gridBefore/gridAfter and cell ownership"
                );
                assert_eq!(
                    geometry(&rejected),
                    geometry(&a),
                    "rejected gridBefore/gridAfter and cell ownership"
                );
                assert_eq!(grids(&accepted), grids(&b), "accepted authored table grid");
                assert_eq!(grids(&rejected), grids(&a), "rejected authored table grid");
                assert_eq!(body_paragraph_texts(&accepted), body_paragraph_texts(&b));
                assert_eq!(body_paragraph_texts(&rejected), body_paragraph_texts(&a));
            }
        }
    }

    #[test]
    fn horizontal_row_and_cell_lifetimes_survive_with_format_tracking_disabled() {
        // Cell counts and text ownership are structural lifetimes, independent
        // of whether the caller requests revision records for formatting.
        let text = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";
        let two = table(
            &(cell(1, 2500, "AAAAAA", text) + &cell(1, 2500, "BBBBBB", "Original right cell")),
        );
        let spanning = table(&cell(2, 5000, "CCCCCC", text));
        let structure = |bytes: &[u8]| -> Vec<Vec<Vec<String>>> {
            geometry(bytes)
                .into_iter()
                .map(|rows| {
                    rows.into_iter()
                        .map(|(_, cells)| cells.into_iter().map(|(_, text)| text).collect())
                        .collect()
                })
                .collect()
        };
        for (original, revised) in [(&two, &spanning), (&spanning, &two)] {
            let a = package(original);
            let b = package(revised);
            // Outside Word mode only, as in the round trips above.
            {
                let mut settings = WmlComparerSettings::powertools_faithful();
                settings.detect_format_changes = false;
                let compared =
                    crate::document_comparer::compare_documents_with_settings(&a, &b, &settings)
                        .unwrap();
                let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
                let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
                assert_eq!(
                    structure(&accepted),
                    structure(&b),
                    "accepted row/cell counts and source text"
                );
                assert_eq!(
                    structure(&rejected),
                    structure(&a),
                    "rejected row/cell counts and source text"
                );
                assert_eq!(body_paragraph_texts(&accepted), body_paragraph_texts(&b));
                assert_eq!(body_paragraph_texts(&rejected), body_paragraph_texts(&a));
                let pkg = crate::opc::PartFs::open(&compared).unwrap();
                let mut dom = Dom::new();
                let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
                let root = dom.root(doc).unwrap();
                let rows = dom.descendants(root, Some(&W::tr()));
                assert_eq!(
                    rows.len(),
                    2,
                    "complete authored rows under replacement lifetimes"
                );
                let mut inserted = 0;
                let mut deleted = 0;
                for row in rows {
                    let props = dom.element(row, &W::tr_pr()).unwrap();
                    inserted += dom.elements(props, Some(&W::ins())).len();
                    deleted += dom.elements(props, Some(&W::del())).len();
                }
                assert_eq!((inserted, deleted), (1, 1));
            }
        }
    }

    fn body_paragraph_texts(bytes: &[u8]) -> Vec<String> {
        let pkg = crate::opc::PartFs::open(bytes).unwrap();
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
        let root = dom.root(doc).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        dom.elements(body, Some(&W::p()))
            .into_iter()
            .map(|p| {
                dom.descendants(p, Some(&W::t()))
                    .into_iter()
                    .map(|t| dom.value(t))
                    .collect()
            })
            .collect()
    }

    /// Per cell: its cell marks, whether it has a `tcPrChange`, its old span
    /// and its text.
    type MeshCell = (Vec<String>, bool, u32, String);
    /// A row's `trPr` revision marks and its cells.
    type MeshRow = (Vec<String>, Vec<MeshCell>);
    /// Each row of the first table, and the old grid's column count.
    fn mesh_rows(dom: &Dom, root: NodeId) -> (Vec<MeshRow>, usize) {
        let tbl = dom.descendants(root, Some(&W::tbl()))[0];
        let grid = dom.element(tbl, &W::name("tblGrid")).unwrap();
        let old_grid = dom
            .element(grid, &W::name("tblGridChange"))
            .and_then(|c| dom.element(c, &W::name("tblGrid")))
            .unwrap_or(grid);
        let old_columns = dom.elements(old_grid, Some(&W::grid_col())).len();
        let span = |pr: Option<NodeId>| {
            pr.and_then(|pr| dom.element(pr, &W::grid_span()))
                .and_then(|s| dom.attribute(s, &W::val()))
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1)
        };
        let marks = |pr: Option<NodeId>, names: &[&str]| -> Vec<String> {
            pr.map(|pr| dom.elements(pr, None))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|c| dom.name(c).map(|n| n.local_name().to_string()))
                .filter(|n| names.contains(&n.as_str()))
                .collect()
        };
        let rows = dom
            .elements(tbl, Some(&W::tr()))
            .into_iter()
            .map(|tr| {
                let cells = dom
                    .elements(tr, Some(&W::tc()))
                    .into_iter()
                    .map(|tc| {
                        let pr = dom.element(tc, &W::tc_pr());
                        let change = pr.and_then(|pr| dom.element(pr, &W::name("tcPrChange")));
                        let old = change.and_then(|c| dom.element(c, &W::tc_pr())).or(pr);
                        let text = dom
                            .descendants(tc, None)
                            .into_iter()
                            .filter(|&t| dom.name_is(t, &W::t()) || dom.name_is(t, &W::del_text()))
                            .map(|t| dom.value(t))
                            .collect();
                        (
                            marks(pr, &["cellIns", "cellDel", "cellMerge"]),
                            change.is_some(),
                            span(old),
                            text,
                        )
                    })
                    .collect();
                (marks(dom.element(tr, &W::tr_pr()), &["ins", "del"]), cells)
            })
            .collect();
        (rows, old_columns)
    }

    /// The texts of the first table's cells, empty cells left out.
    fn cell_texts(bytes: &[u8]) -> Vec<String> {
        geometry(bytes)
            .into_iter()
            .next()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|(_, cells)| cells.into_iter().map(|(_, text)| text))
            .filter(|text| !text.is_empty())
            .collect()
    }

    /// #1817 — Word mode meshes a horizontal repartition the way Word 16
    /// does (21 Word Compare redlines, jubarte-loop/fix23/ab1817): the rows
    /// pair; the row keeps its larger cell count with no `cellIns`/`cellDel`
    /// (B's extra cell holds inserted text, A's extra cell deleted text);
    /// every cell of the row records its old properties, since Word's Reject
    /// All gives a cell without a `tcPrChange` in such a row width 0 auto;
    /// and no span overflows its side's grid, since Word's Reject All of an
    /// overflowing row re-spans the table's other rows. Accept keeps A's
    /// extra cell empty after a merge, and reject keeps B's after a split, as
    /// Word's own do.
    #[test]
    fn word_mode_meshes_horizontal_repartitions_like_word() {
        let long = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";
        let two = table(&(cell(1, 2500, "AAAAAA", long) + &cell(1, 2500, "BBBBBB", "Right")));
        let spanning = table(&cell(2, 5000, "CCCCCC", long));
        for (original, revised) in [(&spanning, &two), (&two, &spanning)] {
            let a = package(original);
            let b = package(revised);
            let settings = WmlComparerSettings::default();
            let compared =
                crate::document_comparer::compare_documents_with_settings(&a, &b, &settings)
                    .unwrap();
            let pkg = crate::opc::PartFs::open(&compared).unwrap();
            let mut dom = Dom::new();
            let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
            let root = dom.root(doc).unwrap();
            let (rows, old_columns) = mesh_rows(&dom, root);
            assert_eq!(rows.len(), 1, "one paired row: {rows:?}");
            let (row_marks, cells) = &rows[0];
            assert!(row_marks.is_empty(), "no row ins/del: {rows:?}");
            assert_eq!(cells.len(), 2, "the larger cell count: {rows:?}");
            assert!(
                cells.iter().all(|(marks, _, _, _)| marks.is_empty()),
                "no cellIns/cellDel: {rows:?}"
            );
            assert!(
                cells.iter().all(|&(_, change, _, _)| change),
                "a tcPrChange on every cell: {rows:?}"
            );
            let old_spans: u32 = cells.iter().map(|&(_, _, span, _)| span).sum();
            assert!(
                old_spans as usize <= old_columns,
                "old spans {old_spans} within the old grid's {old_columns} columns: {rows:?}"
            );
            let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
            let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
            assert_eq!(cell_texts(&accepted), cell_texts(&b), "accepted cell texts");
            assert_eq!(cell_texts(&rejected), cell_texts(&a), "rejected cell texts");
            // The live row fits the live grid too: an overflowing one had the
            // grid rebuilt, and neither side's grid came back.
            assert_eq!(grids(&accepted), grids(&b), "accepted grid");
            assert_eq!(grids(&rejected), grids(&a), "rejected grid");
        }
    }

    /// The parsed `word/document.xml` of a package.
    fn document(bytes: &[u8]) -> (Dom, NodeId) {
        let pkg = crate::opc::PartFs::open(bytes).unwrap();
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&pkg.part_string("word/document.xml").unwrap());
        let root = dom.root(doc).unwrap();
        (dom, root)
    }

    /// #2548's settings: Windows Word 2024's platform, a named author and
    /// date.
    fn word_windows() -> WmlComparerSettings {
        use crate::comparer::CompareMode;
        WmlComparerSettings::new(CompareMode::WordWindows)
            .with_author("Legal")
            .with_date("2026-01-02T03:04:05Z")
    }

    /// A row of one cell per text, each in a column of its own.
    fn text_row(texts: &[&str]) -> String {
        const SHADES: [&str; 4] = ["AAAAAA", "BBBBBB", "CCCCCC", "DDDDDD"];
        let count = texts.len();
        let last = count - 1;
        let cells = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                cell(
                    1,
                    5000 / count as u32 + u32::from(i == last) * (5000 % count as u32),
                    SHADES[i],
                    text,
                )
            })
            .collect::<String>();
        table(&cells)
    }

    /// The meshed row of a comparison: one paired row, with no row `ins` or
    /// `del`, of `larger` cells. A fixture that does not mesh fails here,
    /// where the reason shows, not below on marks it would not have anyway.
    fn meshed_cells(compared: &[u8], larger: usize, case: &str) -> (Dom, NodeId, Vec<MeshCell>) {
        let (dom, root) = document(compared);
        let (rows, _) = mesh_rows(&dom, root);
        assert_eq!(rows.len(), 1, "{case}: one paired row: {rows:?}");
        let (row_marks, cells) = rows.into_iter().next().unwrap();
        assert!(
            row_marks.is_empty(),
            "{case}: no row ins/del: {row_marks:?}"
        );
        assert_eq!(
            cells.len(),
            larger,
            "{case}: the larger cell count: {cells:?}"
        );
        (dom, root, cells)
    }

    /// The cell marks of each cell, in row order.
    fn cell_marks(cells: &[MeshCell]) -> Vec<Vec<String>> {
        cells.iter().map(|(marks, _, _, _)| marks.clone()).collect()
    }

    /// #2548: Windows Word 2024 marks the cells a meshed row has beyond the
    /// other side's count — `expected` names the marks of each of the
    /// row's cells — where Mac Word 16 (`--mode word`) writes none.
    /// Returns the Windows comparison.
    fn assert_marks_by_platform(
        a: &[u8],
        b: &[u8],
        larger: usize,
        expected: &[&[&str]],
        case: &str,
    ) -> Vec<u8> {
        let expected: Vec<Vec<String>> = expected
            .iter()
            .map(|marks| marks.iter().map(|mark| mark.to_string()).collect())
            .collect();
        assert_eq!(
            expected.len(),
            larger,
            "{case}: the fixture names every cell"
        );
        let none = vec![Vec::<String>::new(); larger];

        // Mac Word 16 (#1817): no cellIns/cellDel, the larger cell count.
        let compared = crate::document_comparer::compare_documents_with_settings(
            a,
            b,
            &WmlComparerSettings::default(),
        )
        .unwrap();
        let (_, _, cells) = meshed_cells(&compared, larger, &format!("word, {case}"));
        assert_eq!(cell_marks(&cells), none, "word, {case}: no cell mark");

        // Windows Word 2024 (#2548).
        let settings = word_windows();
        let compared =
            crate::document_comparer::compare_documents_with_settings(a, b, &settings).unwrap();
        let (dom, root, cells) = meshed_cells(&compared, larger, &format!("word-windows, {case}"));
        assert_eq!(
            cell_marks(&cells),
            expected,
            "word-windows, {case}: cell marks"
        );

        // Each mark is a revision of its own, on the live `tcPr` of a cell
        // and before its record.
        let marks: Vec<NodeId> = dom
            .descendants(root, None)
            .into_iter()
            .filter(|&n| dom.name_is(n, &W::cell_ins()) || dom.name_is(n, &W::cell_del()))
            .collect();
        let marked = expected.iter().filter(|marks| !marks.is_empty()).count();
        assert_eq!(
            marks.len(),
            marked,
            "word-windows, {case}: one mark per marked cell"
        );
        for mark in marks {
            assert_eq!(
                dom.attribute(mark, &W::author()),
                Some(settings.author_for_revisions.as_str()),
                "word-windows, {case}: the mark's author"
            );
            assert_eq!(
                dom.attribute(mark, &W::date()),
                Some(settings.date_time_for_revisions.as_str()),
                "word-windows, {case}: the mark's date"
            );
            let id: u32 = dom
                .attribute(mark, &W::id())
                .and_then(|id| id.parse().ok())
                .unwrap_or_else(|| panic!("word-windows, {case}: the mark's w:id is a number"));
            assert!(id > 0, "word-windows, {case}: the mark's w:id is positive");
            let pr = dom.parent(mark).unwrap();
            assert!(
                dom.name_is(pr, &W::tc_pr()),
                "word-windows, {case}: the mark sits in a tcPr"
            );
            assert!(
                dom.parent(pr).is_some_and(|tc| dom.name_is(tc, &W::tc())),
                "word-windows, {case}: a cell's live tcPr, not a record's"
            );
            let kids = dom.elements(pr, None);
            let index = kids.iter().position(|&kid| kid == mark).unwrap();
            for change in dom.elements(pr, Some(&W::tc_pr_change())) {
                let record = kids.iter().position(|&kid| kid == change).unwrap();
                assert!(
                    index < record,
                    "word-windows, {case}: the mark precedes tcPrChange"
                );
            }
        }
        // CT_TcPrChange holds CT_TcPrBase, which has no cell mark.
        let records = dom.descendants(root, Some(&W::tc_pr_change()));
        assert!(
            !records.is_empty(),
            "word-windows, {case}: the row records its old properties"
        );
        for change in records {
            assert!(
                dom.descendants(change, Some(&W::cell_ins())).is_empty()
                    && dom.descendants(change, Some(&W::cell_del())).is_empty(),
                "word-windows, {case}: no cell mark inside a tcPrChange"
            );
        }
        compared
    }

    /// A sentence long enough that rows sharing it pair.
    const PAIRING_TEXT: &str = "The first party shall deliver the complete report within thirty days after receiving the written request from the other party.";

    /// #2548 on one pair of text rows: [`assert_marks_by_platform`] on
    /// `original` against `revised`, one cell per text.
    fn assert_pair(original: &[&str], revised: &[&str], expected: &[&[&str]], case: &str) {
        let larger = original.len().max(revised.len());
        assert_marks_by_platform(
            &package(&text_row(original)),
            &package(&text_row(revised)),
            larger,
            expected,
            case,
        );
    }

    /// #2548 — Windows Word 2024 marks a meshed row's cells beyond the other
    /// side's count: the revision's `cellIns`, the original's `cellDel`. A
    /// 3-cell row against the same row with a fourth: the revised cell
    /// carries `cellIns`. Mac Word 16 writes none (#1817).
    #[test]
    fn word_windows_marks_the_revised_extra_cell_of_a_three_to_four_meshed_row() {
        assert_pair(
            &[PAIRING_TEXT, "Second cell", "Third cell"],
            &[PAIRING_TEXT, "Second cell", "Third cell", "Fourth cell"],
            &[&[], &[], &[], &["cellIns"]],
            "3 -> 4",
        );
    }

    /// #2548 — the reverse of the 3-to-4 row: the original's fourth cell
    /// carries `cellDel`. Mac Word 16 writes none (#1817).
    #[test]
    fn word_windows_marks_the_original_extra_cell_of_a_four_to_three_meshed_row() {
        assert_pair(
            &[PAIRING_TEXT, "Second cell", "Third cell", "Fourth cell"],
            &[PAIRING_TEXT, "Second cell", "Third cell"],
            &[&[], &[], &[], &["cellDel"]],
            "4 -> 3",
        );
    }

    /// #2548 — a 4-cell row against its first two: the revised cells 3 and
    /// 4 carry `cellIns`. Mac Word 16 writes none (#1817).
    #[test]
    fn word_windows_marks_the_revised_extra_cells_of_a_two_to_four_meshed_row() {
        assert_pair(
            &[PAIRING_TEXT, "Second cell"],
            &[PAIRING_TEXT, "Second cell", "Third cell", "Fourth cell"],
            &[&[], &[], &["cellIns"], &["cellIns"]],
            "2 -> 4",
        );
    }

    /// #2548 — the reverse of the 2-to-4 row: the original's cells 3 and 4
    /// carry `cellDel`. Mac Word 16 writes none (#1817).
    #[test]
    fn word_windows_marks_the_original_extra_cells_of_a_four_to_two_meshed_row() {
        assert_pair(
            &[PAIRING_TEXT, "Second cell", "Third cell", "Fourth cell"],
            &[PAIRING_TEXT, "Second cell"],
            &[&[], &[], &["cellDel"], &["cellDel"]],
            "4 -> 2",
        );
    }

    /// #152 — Windows Word 2024 marks the cell a middle insertion added,
    /// wherever it sits: a 2-cell row against the same row with a cell
    /// inserted between the two carries `cellIns` on the inserted cell
    /// alone; the unchanged tail cell stays unmarked, its own text equal.
    /// Mac Word 16 writes no cell mark (#1817).
    #[test]
    fn word_windows_marks_the_wholly_inserted_middle_cell_of_a_two_to_three_meshed_row() {
        assert_pair(
            &[PAIRING_TEXT, "Second cell tail."],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ],
            &[&[], &["cellIns"], &[]],
            "2 -> 3 middle",
        );
    }

    /// #152 — the reverse: a 3-cell row against the same row with its
    /// middle cell removed carries `cellDel` on the deleted cell alone; the
    /// surviving tail cell stays unmarked, its own text equal. Mac Word 16
    /// writes no cell mark (#1817).
    #[test]
    fn word_windows_marks_the_wholly_deleted_middle_cell_of_a_three_to_two_meshed_row() {
        assert_pair(
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ],
            &[PAIRING_TEXT, "Second cell tail."],
            &[&[], &["cellDel"], &[]],
            "3 -> 2 middle",
        );
    }

    /// #152 — a deleted middle cell stays its own `w:tc` carrying its text
    /// as `w:del` runs, and an inserted one its own as `w:ins` runs: the
    /// surviving cells keep their own text unmarked, with no folding of the
    /// extra cell's text into a neighbour.
    #[test]
    fn word_windows_keeps_a_mid_row_extra_cell_whole_without_folding_it_into_a_neighbour() {
        let cases = [
            (
                "2 -> 3 middle",
                &[PAIRING_TEXT, "Second cell tail."][..],
                &[
                    PAIRING_TEXT,
                    "Inserted middle cell here.",
                    "Second cell tail.",
                ][..],
                "Inserted middle cell here.",
                W::ins(),
            ),
            (
                "3 -> 2 middle",
                &[
                    PAIRING_TEXT,
                    "Doomed middle cell here.",
                    "Second cell tail.",
                ][..],
                &[PAIRING_TEXT, "Second cell tail."][..],
                "Doomed middle cell here.",
                W::del(),
            ),
        ];
        for (case, original, revised, extra, wrapper) in cases {
            let settings = word_windows();
            let compared = crate::document_comparer::compare_documents_with_settings(
                &package(&text_row(original)),
                &package(&text_row(revised)),
                &settings,
            )
            .unwrap();
            let (dom, root, cells) = meshed_cells(&compared, 3, &format!("word-windows, {case}"));
            let row = dom
                .elements(dom.descendants(root, Some(&W::tbl()))[0], Some(&W::tr()))
                .into_iter()
                .next()
                .unwrap();
            let tcs: Vec<NodeId> = dom.elements(row, Some(&W::tc()));
            let texts: Vec<String> = tcs
                .iter()
                .map(|&tc| {
                    dom.descendants(tc, None)
                        .into_iter()
                        .filter(|&t| dom.name_is(t, &W::t()) || dom.name_is(t, &W::del_text()))
                        .map(|t| dom.value(t))
                        .collect()
                })
                .collect();
            assert_eq!(
                texts,
                [PAIRING_TEXT, extra, "Second cell tail."],
                "word-windows, {case}: each cell holds its own text"
            );
            let runs = dom.descendants(tcs[1], Some(&W::r()));
            assert!(
                !runs.is_empty()
                    && runs
                        .iter()
                        .all(|&r| { dom.parent(r).is_some_and(|p| dom.name_is(p, &wrapper)) }),
                "word-windows, {case}: the extra cell's runs are all inside {wrapper:?}"
            );
            let equal_text = |tc: NodeId| {
                dom.descendants(tc, None)
                    .into_iter()
                    .filter(|&t| dom.name_is(t, &W::t()))
                    .map(|t| dom.value(t))
                    .collect::<String>()
            };
            assert_eq!(equal_text(tcs[0]), PAIRING_TEXT, "word-windows, {case}");
            assert_eq!(
                equal_text(tcs[2]),
                "Second cell tail.",
                "word-windows, {case}: the surviving tail keeps its own text"
            );
            let mark = if wrapper == W::ins() {
                "cellIns"
            } else {
                "cellDel"
            };
            assert_eq!(
                cell_marks(&cells),
                vec![Vec::new(), vec![mark.to_string()], Vec::new(),],
                "word-windows, {case}: the mid-row cell mark"
            );
        }
    }

    /// #2548 — a repartition that moves a boundary but keeps the cell count
    /// (1+2 columns against 2+1) marks no cell on either Word: a mark is
    /// for a cell one side does not have.
    #[test]
    fn word_windows_marks_no_cell_while_the_cell_counts_are_equal() {
        let long = PAIRING_TEXT;
        let left = table(&(cell(1, 1600, "AAAAAA", long) + &cell(2, 3400, "BBBBBB", "Right")));
        let right = table(&(cell(2, 3400, "CCCCCC", long) + &cell(1, 1600, "DDDDDD", "Right")));
        for (original, revised, case) in
            [(&left, &right, "1+2 -> 2+1"), (&right, &left, "2+1 -> 1+2")]
        {
            assert_marks_by_platform(&package(original), &package(revised), 2, &[&[], &[]], case);
        }
    }

    /// #2548 — with the cell marks, accept and reject give each side its own
    /// row back: the revised cell count and cell texts on accept, the
    /// original's on reject, and no cell mark left in either.
    #[test]
    fn word_windows_mesh_cell_marks_reconcile_on_accept_and_reject() {
        /// The first table's first row's cell count.
        fn cells_of(bytes: &[u8]) -> usize {
            geometry(bytes)
                .into_iter()
                .next()
                .unwrap_or_default()
                .into_iter()
                .next()
                .map_or(0, |(_, cells)| cells.len())
        }
        let reconcile = |original: &[&str], revised: &[&str], expected: &[&[&str]], case: &str| {
            let a = package(&text_row(original));
            let b = package(&text_row(revised));
            let compared =
                assert_marks_by_platform(&a, &b, original.len().max(revised.len()), expected, case);
            let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
            let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
            assert_eq!(
                cells_of(&accepted),
                cells_of(&b),
                "word-windows, {case}: accept gives the revised cell count"
            );
            assert_eq!(
                cells_of(&rejected),
                cells_of(&a),
                "word-windows, {case}: reject gives the original cell count"
            );
            assert_eq!(
                cell_texts(&accepted),
                cell_texts(&b),
                "word-windows, {case}: accepted cell texts"
            );
            assert_eq!(
                cell_texts(&rejected),
                cell_texts(&a),
                "word-windows, {case}: rejected cell texts"
            );
            for (side, bytes) in [("accepted", &accepted), ("rejected", &rejected)] {
                let (dom, root) = document(bytes);
                assert!(
                    dom.descendants(root, Some(&W::cell_ins())).is_empty(),
                    "word-windows, {case}: {side} has no cellIns"
                );
                assert!(
                    dom.descendants(root, Some(&W::cell_del())).is_empty(),
                    "word-windows, {case}: {side} has no cellDel"
                );
            }
        };
        let two = [PAIRING_TEXT, "Second cell"];
        let three = [PAIRING_TEXT, "Second cell", "Third cell"];
        let four = [PAIRING_TEXT, "Second cell", "Third cell", "Fourth cell"];
        reconcile(&three, &four, &[&[], &[], &[], &["cellIns"]], "3 -> 4");
        reconcile(&four, &three, &[&[], &[], &[], &["cellDel"]], "4 -> 3");
        reconcile(
            &two,
            &four,
            &[&[], &[], &["cellIns"], &["cellIns"]],
            "2 -> 4",
        );
        reconcile(
            &four,
            &two,
            &[&[], &[], &["cellDel"], &["cellDel"]],
            "4 -> 2",
        );
    }

    /// #152 — the mid-row cell marks reconcile too: a cell inserted or
    /// deleted in the middle of a row accepts to the revised row and
    /// rejects to the original's, with no cell mark left in either.
    #[test]
    fn word_windows_mid_row_cell_marks_reconcile_on_accept_and_reject() {
        let cells_of = |bytes: &[u8]| {
            geometry(bytes)
                .into_iter()
                .next()
                .unwrap_or_default()
                .into_iter()
                .next()
                .map_or(0, |(_, cells)| cells.len())
        };
        let reconcile = |original: &[&str], revised: &[&str], expected: &[&[&str]], case: &str| {
            let a = package(&text_row(original));
            let b = package(&text_row(revised));
            let compared =
                assert_marks_by_platform(&a, &b, original.len().max(revised.len()), expected, case);
            let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
            let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
            assert_eq!(
                cells_of(&accepted),
                cells_of(&b),
                "word-windows, {case}: accept gives the revised cell count"
            );
            assert_eq!(
                cells_of(&rejected),
                cells_of(&a),
                "word-windows, {case}: reject gives the original cell count"
            );
            assert_eq!(
                cell_texts(&accepted),
                cell_texts(&b),
                "word-windows, {case}: accepted cell texts"
            );
            assert_eq!(
                cell_texts(&rejected),
                cell_texts(&a),
                "word-windows, {case}: rejected cell texts"
            );
        };
        reconcile(
            &[PAIRING_TEXT, "Second cell tail."],
            &[
                PAIRING_TEXT,
                "Inserted middle cell here.",
                "Second cell tail.",
            ],
            &[&[], &["cellIns"], &[]],
            "2 -> 3 middle",
        );
        reconcile(
            &[
                PAIRING_TEXT,
                "Doomed middle cell here.",
                "Second cell tail.",
            ],
            &[PAIRING_TEXT, "Second cell tail."],
            &[&[], &["cellDel"], &[]],
            "3 -> 2 middle",
        );
    }

    #[test]
    fn split_changed_prose_keeps_original_literal_space_and_tracks_its_new_boundary() {
        let original = "The second party shall deliver the updated report within sixty days after receiving the signed request from the first party.";
        let first = "The first party shall deliver the complete report";
        let second = "within thirty days after receiving the written request from the other party.";
        let para = |text| format!("<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>");
        for with_table in [false, true] {
            let old_table = if with_table {
                table(
                    &(cell(1, 2500, "AAAAAA", "Heading")
                        + &cell(1, 2500, "BBBBBB", "Revised value")),
                )
            } else {
                String::new()
            };
            let a = package(&(para(original) + &old_table));
            let b = package(&(para(first) + &para(second)));
            for reverse in [false, true] {
                let (left, right) = if reverse { (&b, &a) } else { (&a, &b) };
                let compared = crate::document_comparer::compare_documents_with_settings(
                    left,
                    right,
                    &WmlComparerSettings::default(),
                )
                .unwrap();
                let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
                let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
                assert_eq!(
                    body_paragraph_texts(&accepted),
                    body_paragraph_texts(right),
                    "accepted paragraphs, with_table={with_table}, reverse={reverse}"
                );
                assert_eq!(
                    body_paragraph_texts(&rejected),
                    body_paragraph_texts(left),
                    "rejected original space/boundary, with_table={with_table}, reverse={reverse}"
                );
                assert_eq!(geometry(&accepted), geometry(right));
                assert_eq!(geometry(&rejected), geometry(left));
            }
        }
    }

    #[test]
    fn actual_atomized_split_with_deleted_table_conserves_source_through_production() {
        use super::super::{
            atomize, cross_para, formatchg, lcs, moves, preprocess, produce, units,
        };
        let original = "The second party shall deliver the updated report within sixty days after receiving the signed request from the first party.";
        let first = "The first party shall deliver the complete report";
        let second = "within thirty days after receiving the written request from the other party.";
        let paragraph = |t| format!("<w:p><w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>");
        let mut dom = Dom::new();
        let mut bodies = Vec::new();
        for fragment in [
            paragraph(original)
                + &table(
                    &(cell(1, 2500, "AAAAAA", "Heading")
                        + &cell(1, 2500, "BBBBBB", "Revised value")),
                ),
            paragraph(first) + &paragraph(second),
        ] {
            let doc = dom.parse_xdocument(&format!("<w:document xmlns:w=\"{}\"><w:body>{fragment}<w:p/><w:sectPr/></w:body></w:document>",W::URI));
            let root = dom.root(doc).unwrap();
            bodies.push(dom.element(root, &W::body()).unwrap());
        }
        let settings = WmlComparerSettings::default();
        let mut source_atoms = Vec::new();
        let mut source_units = Vec::new();
        for &body in &bodies {
            crate::unid::assign_to_all_elements(&mut dom, body);
            let _ = preprocess::hash_block_level_content(
                &mut dom,
                body,
                body,
                &settings,
                &preprocess::null_rel_resolver,
            );
            preprocess::add_sha1_hash_to_block_level_content(
                &mut dom,
                body,
                &settings,
                &preprocess::null_rel_resolver,
            );
            let atoms = atomize::create_comparison_unit_atom_list(&mut dom, body, &settings);
            source_units.push(units::get_comparison_unit_list(&dom, &atoms, &settings));
            source_atoms.push(atoms);
        }
        let text = |dom: &Dom, atoms: &[super::super::atoms::ComparisonUnitAtom]| -> String {
            atoms
                .iter()
                .filter(|a| dom.name_is(a.content_element, &W::t()))
                .map(|a| dom.value(a.content_element))
                .collect()
        };
        let expected = text(&dom, &source_atoms[0]);
        let before = source_units.remove(0);
        let after = source_units.remove(0);
        let mut seqs = lcs::lcs(&mut dom, before, after, &settings);
        let check = |dom: &Dom, seqs: &[CorrelatedSequence], stage| {
            let left: Vec<_> = seqs
                .iter()
                .flat_map(|s| s.com_units_1.iter().flatten())
                .flat_map(ComparisonUnit::descendant_atoms)
                .cloned()
                .collect();
            assert_eq!(text(dom, &left), expected, "source text after {stage}");
        };
        check(&dom, &seqs, "actual LCS");
        lcs::pair_story_final_marks(&dom, &mut seqs);
        check(&dom, &seqs, "final mark pairing");
        cross_para::restream_cross_paragraph_regions(&mut dom, &mut seqs, &settings);
        check(&dom, &seqs, "cross-paragraph restream");
        moves::promote_skip_ahead_equals(&mut seqs, &settings);
        check(&dom, &seqs, "move promotion");
        let mut id = 1;
        mark_rows_as_deleted_or_inserted(&mut dom, &settings, &seqs, &mut id);
        let mut flat = produce::flatten_to_comparison_unit_atom_list(&dom, &seqs);
        let rejected_text =
            |dom: &Dom, flat: &[super::super::atoms::ComparisonUnitAtom]| -> String {
                flat.iter()
                    .filter_map(|a| {
                        let a = match a.correlation_status {
                            CorrelationStatus::Inserted | CorrelationStatus::MovedDestination => {
                                return None;
                            }
                            CorrelationStatus::Equal => a.comparison_unit_atom_before.as_deref()?,
                            _ => a,
                        };
                        dom.name_is(a.content_element, &W::t())
                            .then(|| dom.value(a.content_element))
                    })
                    .collect()
            };
        assert_eq!(
            rejected_text(&dom, &flat),
            expected,
            "source text after actual flatten"
        );
        moves::detect_moves_in_atom_list(&dom, &mut flat, &settings);
        assert_eq!(
            rejected_text(&dom, &flat),
            expected,
            "source text after move detection"
        );
        formatchg::detect_format_changes_in_atom_list(&mut dom, &mut flat, &settings);
        produce::assemble_ancestor_unids(&mut dom, &mut flat);
        let children = produce::produce_new_wml_markup_from_correlated_sequence(
            &mut dom, &flat, &settings, &mut id,
        );
        let root = dom.new_element(W::document());
        let body = dom.new_element(W::body());
        dom.add(root, body);
        for child in children {
            dom.add(body, child);
        }
        let root = super::super::finalize::mark_content_as_deleted_or_inserted(
            &mut dom, root, &settings, &mut id,
        );
        let copy = dom.clone_subtree(root);
        let rejected = crate::revision_processor::reject_revisions_document(&mut dom, copy);
        let text: String = dom
            .descendants(rejected, Some(&W::t()))
            .into_iter()
            .map(|t| dom.value(t))
            .collect();
        assert_eq!(
            text, expected,
            "source text after markup production and revision marking"
        );
    }

    #[test]
    fn justified_underline_peel_preserves_both_sources_and_word_three_mix_shape() {
        let paragraph = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
        let a_body = paragraph("Justified Underline Demo")
            + &paragraph(
                "This document combines justify alignment with underline formatting for a formal document look.",
            );
        let b_body = paragraph("Justify Alignment Demo")
            + &paragraph("This document demonstrates justified text alignment.")
            + &paragraph("Justified text spreads evenly across the full width of the line.");
        let source_package = |body: &str| {
            let mut pkg = crate::opc::PartFs::open(include_bytes!(
                "../../../../tests/fixtures/relids/image_doc.docx"
            ))
            .unwrap();
            pkg.set_part(
                "word/document.xml",
                format!(
                    "<w:document xmlns:w=\"{}\"><w:body>{body}<w:sectPr/></w:body></w:document>",
                    W::URI
                )
                .into_bytes(),
            );
            pkg.to_zip().unwrap()
        };
        let a = source_package(&a_body);
        let b = source_package(&b_body);
        for settings in [
            WmlComparerSettings::default(),
            WmlComparerSettings::powertools_faithful(),
        ] {
            let compared =
                crate::document_comparer::compare_documents_with_settings(&a, &b, &settings)
                    .unwrap();
            let accepted = crate::document_comparer::accept_revisions(&compared).unwrap();
            let rejected = crate::document_comparer::reject_revisions(&compared).unwrap();
            let pkg = crate::opc::PartFs::open(&compared).unwrap();
            let xml = pkg.part_string("word/document.xml").unwrap();
            assert_eq!(
                body_paragraph_texts(&accepted),
                body_paragraph_texts(&b),
                "accepted authored family paragraphs"
            );
            assert_eq!(
                body_paragraph_texts(&rejected),
                body_paragraph_texts(&a),
                "rejected authored family paragraphs"
            );
            if settings.merge_replaced_paragraphs {
                let mut dom = Dom::new();
                let doc = dom.parse_xdocument(&xml);
                let root = dom.root(doc).unwrap();
                let body = dom.element(root, &W::body()).unwrap();
                let paragraphs = dom.elements(body, Some(&W::p()));
                assert_eq!(paragraphs.len(), 3);
                for p in paragraphs {
                    assert!(
                        !dom.elements(p, Some(&W::ins())).is_empty(),
                        "Word MIX keeps revised runs"
                    );
                    assert!(
                        !dom.elements(p, Some(&W::del())).is_empty(),
                        "Word MIX keeps original runs"
                    );
                }
            }
        }
    }

    fn row_unit(dom: &mut Dom, cells: &str) -> ComparisonUnit {
        let doc = dom.parse_xdocument(&format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{}</w:body></w:document>",table(cells)));
        let root = dom.root(doc).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        let settings = WmlComparerSettings::default();
        let atoms = super::super::atomize::create_comparison_unit_atom_list(dom, body, &settings);
        let units = super::super::units::get_comparison_unit_list(dom, &atoms, &settings);
        as_group(&units[0]).unwrap().contents[0].clone()
    }
    #[test]
    fn same_horizontal_partition_keeps_vertical_merge_pairing_and_normalizes_zero_span() {
        let mut dom = Dom::new();
        let a = row_unit(&mut dom, &cell(1, 2500, "AAAAAA", "Alpha"));
        let b = row_unit(
            &mut dom,
            &cell(0, 2500, "BBBBBB", "Beta")
                .replace("</w:tcPr>", "<w:vMerge w:val=\"restart\"/></w:tcPr>"),
        );
        assert_eq!(horizontal_cell_partition(&dom, &a), Some(vec![1]));
        assert_eq!(horizontal_cell_partition(&dom, &b), Some(vec![1]));
        assert!(rows_preserving_horizontal_partitions(&dom, &[a], &[b]).is_none());
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod nested_lifecycle_owner_regressions {
    use super::*;

    fn group_owned_by(
        units: &[ComparisonUnit],
        owner: NodeId,
        kind: ComparisonUnitGroupType,
    ) -> Option<ComparisonUnit> {
        for unit in units {
            let Some(group) = as_group(unit) else {
                continue;
            };
            let atoms = unit.descendant_atoms();
            if group.group_type == kind
                && !atoms.is_empty()
                && atoms
                    .iter()
                    .all(|atom| atom.ancestor_elements.contains(&owner))
            {
                return Some(unit.clone());
            }
            if let Some(found) = group_owned_by(&group.contents, owner, kind) {
                return Some(found);
            }
        }
        None
    }

    #[test]
    fn lifecycle_units_mark_their_own_rows_even_when_the_first_atom_is_nested() {
        for table_unit in [false, true] {
            let mut dom = Dom::new();
            let doc = dom.parse_xdocument(&format!(r#"<w:document xmlns:w="{}"><w:body><w:tbl><w:tr><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Inner first</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>Inner second</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>Outer tail</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"#, W::URI));
            let root = dom.root(doc).unwrap();
            let body = dom.element(root, &W::body()).unwrap();
            let outer = dom.elements(body, Some(&W::tbl()))[0];
            let outer_row = dom.elements(outer, Some(&W::tr()))[0];
            let inner = dom.descendants(outer, Some(&W::tbl()))[0];
            let inner_rows = dom.elements(inner, Some(&W::tr()));
            let settings = WmlComparerSettings::powertools_faithful();
            let atoms =
                super::super::atomize::create_comparison_unit_atom_list(&mut dom, body, &settings);
            let units = super::super::units::get_comparison_unit_list(&dom, &atoms, &settings);
            let (owner, kind) = if table_unit {
                (inner, ComparisonUnitGroupType::Table)
            } else {
                (outer_row, ComparisonUnitGroupType::Row)
            };
            let unit = group_owned_by(&units, owner, kind).expect("production lifecycle group");
            let mut next_id = 100;
            mark_rows_as_deleted_or_inserted(
                &mut dom,
                &settings,
                &[CorrelatedSequence::inserted(vec![unit])],
                &mut next_id,
            );
            assert_eq!(next_id, if table_unit { 102 } else { 101 });
            for row in std::iter::once(outer_row).chain(inner_rows) {
                let insertion = dom
                    .element(row, &W::tr_pr())
                    .and_then(|pr| dom.element(pr, &W::ins()));
                assert_eq!(
                    insertion.is_some(),
                    if table_unit {
                        row != outer_row
                    } else {
                        row == outer_row
                    }
                );
                if let Some(mark) = insertion {
                    assert_eq!(
                        dom.attribute(mark, &W::author()),
                        Some(settings.author_for_revisions.as_str())
                    );
                    assert_eq!(
                        dom.attribute(mark, &W::date()),
                        Some(settings.date_time_for_revisions.as_str())
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod horizontal_gate_by_mode {
    use super::*;
    use crate::namespaces::PT;

    fn table(rows: &[Vec<(u32, &str)>]) -> String {
        let mut xml = String::from(
            "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"1000\"/></w:tblGrid>",
        );
        for row in rows {
            xml.push_str("<w:tr>");
            for &(span, merge) in row {
                let merged = if merge.is_empty() {
                    String::new()
                } else {
                    format!("<w:vMerge w:val=\"{merge}\"/>")
                };
                let span = if span == 1 {
                    String::new()
                } else {
                    format!("<w:gridSpan w:val=\"{span}\"/>")
                };
                xml.push_str(&format!("<w:tc><w:tcPr>{span}{merged}</w:tcPr><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc>"));
            }
            xml.push_str("</w:tr>");
        }
        xml.push_str("</w:tbl>");
        xml
    }

    fn units(dom: &mut Dom, body: &str, prefix: &str) -> Vec<ComparisonUnit> {
        let document = dom.parse_xdocument(&format!(
            "<w:document xmlns:w=\"{}\"><w:body>{body}</w:body></w:document>",
            W::URI
        ));
        let root = dom.root(document).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        for (index, table) in dom.elements(body, Some(&W::tbl())).into_iter().enumerate() {
            dom.set_attribute_value(table, &PT::unid(), Some(&format!("{prefix}{index}")));
        }
        let settings = WmlComparerSettings::default();
        let atoms = super::super::atomize::create_comparison_unit_atom_list(dom, body, &settings);
        super::super::units::get_comparison_unit_list(dom, &atoms, &settings)
    }

    #[test]
    /// Every repartition, M42's package geometry or not: whole rows outside
    /// Word mode, Word's mesh in it (#1817).
    fn word_mode_meshes_every_horizontal_repartition_and_the_others_keep_rows() {
        for mutation in 0..4 {
            let mut dom = Dom::new();
            let original: String = [
                (3, 3),
                (3, 4),
                (2, 2),
                (2, 3),
                (3, 5),
                (3, 3),
                (3, 3),
                (3, 3),
            ]
            .into_iter()
            .map(|(rows, cells)| table(&vec![vec![(1, ""); cells]; rows]))
            .collect();
            let mut revised_rows = vec![
                vec![(2, "")],
                vec![(1, "restart"), (1, "")],
                vec![(1, "continue"), (1, "")],
                vec![(1, ""), (1, "restart")],
                vec![(1, ""), (1, "continue")],
            ];
            if mutation == 1 {
                revised_rows[0][0].0 = 1;
            }
            if mutation == 2 {
                revised_rows[2][0].1 = "restart";
            }
            let mut revised = table(&revised_rows);
            revised.push_str(&table(&[
                vec![(1, ""); 4],
                vec![(1, ""), (2, "restart"), (1, "")],
                vec![(1, ""), (2, "continue"), (1, "")],
                vec![(1, ""); 4],
            ]));
            if mutation == 3 {
                revised.push_str(&table(&[vec![(1, "")]]));
            }
            let a = units(&mut dom, &original, "a");
            let b = units(&mut dom, &revised, "b");
            let rows_a = &as_group(&a[0]).unwrap().contents;
            let rows_b = &as_group(&b[0]).unwrap().contents;
            assert!(
                rows_preserving_horizontal_partitions_for(
                    &dom,
                    rows_a,
                    rows_b,
                    &WmlComparerSettings::powertools_faithful()
                )
                .is_some(),
                "powertools keeps whole rows (mutation {mutation})"
            );
            assert!(
                rows_preserving_horizontal_partitions_for(
                    &dom,
                    rows_a,
                    rows_b,
                    &WmlComparerSettings::default()
                )
                .is_none(),
                "Word mode meshes (mutation {mutation})"
            );
        }
    }

    /// A table of text rows, one cell per string.
    fn text_table(rows: &[&[&str]]) -> String {
        let mut xml = String::from(
            "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2500\"/><w:gridCol w:w=\"2500\"/></w:tblGrid>",
        );
        for row in rows {
            xml.push_str("<w:tr>");
            for text in *row {
                xml.push_str(&format!(
                    "<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"
                ));
            }
            xml.push_str("</w:tr>");
        }
        xml.push_str("</w:tbl>");
        xml
    }

    /// The rows of every table in `body`, hashed as the comparer hashes them,
    /// then flattened as H4 flattens them.
    fn flat_rows(dom: &mut Dom, body: &str) -> Vec<ComparisonUnit> {
        use crate::comparer::{atomize, preprocess, units};
        let document = dom.parse_xdocument(&format!(
            "<w:document xmlns:w=\"{}\"><w:body>{body}</w:body></w:document>",
            W::URI
        ));
        let root = dom.root(document).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        let settings = WmlComparerSettings::default();
        crate::unid::assign_to_all_elements(dom, body);
        preprocess::hash_block_level_content(
            dom,
            body,
            body,
            &settings,
            &preprocess::null_rel_resolver,
        )
        .unwrap();
        preprocess::add_sha1_hash_to_block_level_content(
            dom,
            body,
            &settings,
            &preprocess::null_rel_resolver,
        );
        let atoms = atomize::create_comparison_unit_atom_list(dom, body, &settings);
        units::get_comparison_unit_list(dom, &atoms, &settings)
            .iter()
            .filter_map(as_group)
            .filter(|g| g.group_type == ComparisonUnitGroupType::Table)
            .flat_map(|g| g.contents.clone())
            .collect()
    }

    /// Each sequence's status and its original and revised row counts.
    fn shape(sequences: &[CorrelatedSequence]) -> Vec<(CorrelationStatus, usize, usize)> {
        sequences
            .iter()
            .map(|s| {
                (
                    s.correlation_status,
                    s.com_units_1.as_ref().map_or(0, Vec::len),
                    s.com_units_2.as_ref().map_or(0, Vec::len),
                )
            })
            .collect()
    }

    #[test]
    /// #1817 — rows flattened out of several tables pair table by table in
    /// Word mode: a table with the revised table that shares its rows (a new
    /// table inserted right above an edited one), with the first one when
    /// none shares a row (w23), and the others are inserted whole.
    fn word_mode_pairs_flattened_rows_table_by_table() {
        use CorrelationStatus::{Inserted, Unknown};
        let parties: &[&[&str]] = &[
            &["Party", "Role"],
            &["Alice Example", "Seller"],
            &["Bob Example", "Buyer"],
        ];
        let edited: &[&[&str]] = &[
            &["Party", "Role"],
            &["Alice Example", "Seller"],
            &["Bob Example", "Purchaser"],
        ];
        let schedule: &[&[&str]] = &[&["Schedule", "Date"], &["Closing", "Friday"]];
        let summary: &[&[&str]] = &[&["Summary of the transaction"]];
        let mut dom = Dom::new();
        let original = flat_rows(&mut dom, &text_table(parties));
        let above = flat_rows(&mut dom, &(text_table(schedule) + &text_table(edited)));
        let unrelated = flat_rows(&mut dom, &(text_table(summary) + &text_table(schedule)));
        let one = flat_rows(&mut dom, &text_table(edited));
        let word = WmlComparerSettings::default();
        assert_eq!(
            shape(&rows_by_table(&dom, &original, &above, &word).unwrap()),
            [(Inserted, 0, 2), (Unknown, 3, 3)],
            "the table sharing rows pairs"
        );
        assert_eq!(
            shape(&rows_by_table(&dom, &original, &unrelated, &word).unwrap()),
            [(Unknown, 3, 1), (Inserted, 0, 2)],
            "the first table pairs when none shares a row"
        );
        assert!(
            rows_by_table(&dom, &original, &one, &word).is_none(),
            "one table a side"
        );
        let powertools = WmlComparerSettings::powertools_faithful();
        assert!(rows_by_table(&dom, &original, &above, &powertools).is_none());
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod deterministic_table_dispatch_tests {
    use super::*;
    use crate::namespaces::PT;

    fn source(dom: &mut Dom, labels: &[&str], merge: Option<&str>) -> ComparisonUnit {
        let rows: String = labels.iter().enumerate().map(|(index, label)| {
            let merged = if index == 0 {
                merge.map(|merge| format!("<w:vMerge w:val=\"{merge}\"/>")).unwrap_or_default()
            } else { String::new() };
            format!("<w:tr><w:tc><w:tcPr><w:tcW w:w=\"2400\" w:type=\"dxa\"/>{merged}</w:tcPr><w:p><w:r><w:t>{label}</w:t></w:r></w:p></w:tc></w:tr>")
        }).collect();
        let document = dom.parse_xdocument(&format!("<w:document xmlns:w=\"{}\"><w:body><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2400\"/></w:tblGrid>{rows}</w:tbl></w:body></w:document>", W::URI));
        let root = dom.root(document).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        let settings = WmlComparerSettings::powertools_faithful();
        super::super::preprocess::add_sha1_hash_to_block_level_content(
            dom,
            body,
            &settings,
            &super::super::preprocess::null_rel_resolver,
        );
        let table = dom.element(body, &W::tbl()).unwrap();
        // The dispatch can receive positionally correlated, content-different
        // rows. All rows here share the same one-cell structural ownership.
        for row in dom.elements(table, Some(&W::tr())) {
            dom.set_attribute_value(
                row,
                &PT::correlated_sha1_hash(),
                Some("one-cell-aligned-row"),
            );
        }
        let atoms = super::super::atomize::create_comparison_unit_atom_list(dom, body, &settings);
        let units = super::super::units::get_comparison_unit_list(dom, &atoms, &settings);
        units
            .into_iter()
            .find(|unit| {
                as_group(unit)
                    .is_some_and(|group| group.group_type == ComparisonUnitGroupType::Table)
            })
            .unwrap()
    }
    fn atoms(units: &[ComparisonUnit]) -> Vec<(NodeId, Vec<NodeId>)> {
        units
            .iter()
            .flat_map(ComparisonUnit::descendant_atoms)
            .map(|atom| (atom.content_element, atom.ancestor_elements.to_vec()))
            .collect()
    }
    fn assert_sources(
        out: &[CorrelatedSequence],
        left: &[ComparisonUnit],
        right: &[ComparisonUnit],
    ) {
        let a: Vec<_> = out
            .iter()
            .flat_map(|sequence| sequence.com_units_1.iter().flatten())
            .cloned()
            .collect();
        let b: Vec<_> = out
            .iter()
            .flat_map(|sequence| sequence.com_units_2.iter().flatten())
            .cloned()
            .collect();
        assert_eq!(
            atoms(&a),
            atoms(left),
            "every original payload and paragraph mark stays ordered under its own row/cell"
        );
        assert_eq!(
            atoms(&b),
            atoms(right),
            "every revised payload and paragraph mark stays ordered under its own row/cell"
        );
    }

    #[test]
    fn row_lcs_ties_and_both_one_sided_remainders_conserve_actual_atom_ownership() {
        for (left_labels, right_labels, statuses) in [
            (
                vec!["A", "B"],
                vec!["B", "A"],
                vec![
                    CorrelationStatus::Deleted,
                    CorrelationStatus::Unknown,
                    CorrelationStatus::Inserted,
                ],
            ),
            (
                vec!["A", "B", "C"],
                vec!["A", "C"],
                vec![
                    CorrelationStatus::Unknown,
                    CorrelationStatus::Deleted,
                    CorrelationStatus::Unknown,
                ],
            ),
            (
                vec!["A", "C"],
                vec!["A", "B", "C"],
                vec![
                    CorrelationStatus::Unknown,
                    CorrelationStatus::Inserted,
                    CorrelationStatus::Unknown,
                ],
            ),
            (
                vec!["A"],
                vec!["B"],
                vec![CorrelationStatus::Deleted, CorrelationStatus::Inserted],
            ),
        ] {
            let mut dom = Dom::new();
            let a = source(&mut dom, &left_labels, None);
            let b = source(&mut dom, &right_labels, None);
            let left = &as_group(&a).unwrap().contents;
            let right = &as_group(&b).unwrap().contents;
            let out = apply_lcs_to_table_rows(left, right);
            assert_eq!(
                out.iter()
                    .map(|sequence| sequence.correlation_status)
                    .collect::<Vec<_>>(),
                statuses
            );
            assert_sources(&out, left, right);
            for sequence in out
                .iter()
                .filter(|sequence| sequence.correlation_status == CorrelationStatus::Unknown)
            {
                assert_eq!(
                    sequence.com_units_1.as_ref().unwrap()[0].sha1(),
                    sequence.com_units_2.as_ref().unwrap()[0].sha1()
                );
            }
            for (one_side, inserted) in [(left, false), (right, true)] {
                let out = if inserted {
                    apply_lcs_to_table_rows(&[], one_side)
                } else {
                    apply_lcs_to_table_rows(one_side, &[])
                };
                assert_sources(
                    &out,
                    if inserted { &[] } else { one_side },
                    if inserted { one_side } else { &[] },
                );
                assert!(out.iter().all(|sequence| sequence.correlation_status
                    == if inserted {
                        CorrelationStatus::Inserted
                    } else {
                        CorrelationStatus::Deleted
                    }));
            }
        }
        assert!(apply_lcs_to_table_rows(&[], &[]).is_empty());
    }

    #[test]
    fn seven_aligned_rows_use_content_lcs_while_six_use_positional_pairs() {
        for count in [6, 7] {
            let mut dom = Dom::new();
            let a = source(
                &mut dom,
                &["A", "B", "C", "D", "E", "F", "G"][..count],
                None,
            );
            let b = source(
                &mut dom,
                &["A", "X", "B", "C", "Y", "F", "G"][..count],
                None,
            );
            let out = do_lcs_algorithm_for_table(
                &dom,
                std::slice::from_ref(&a),
                std::slice::from_ref(&b),
                &WmlComparerSettings::powertools_faithful(),
            )
            .unwrap();
            assert_sources(
                &out,
                &as_group(&a).unwrap().contents,
                &as_group(&b).unwrap().contents,
            );
            if count == 7 {
                assert!(
                    out.iter()
                        .any(|sequence| sequence.correlation_status == CorrelationStatus::Deleted)
                );
                assert!(
                    out.iter()
                        .any(|sequence| sequence.correlation_status == CorrelationStatus::Inserted)
                );
            } else {
                assert_eq!(out.len(), 6);
                assert!(
                    out.iter()
                        .all(|sequence| sequence.correlation_status == CorrelationStatus::Unknown)
                );
            }
        }
    }

    #[test]
    fn vertical_merge_structure_dispatch_preserves_same_partition_and_each_remainder() {
        for longer_original in [false, true] {
            for faithful in [false, true] {
                let mut dom = Dom::new();
                let left_labels = if longer_original {
                    vec!["A", "B", "C"]
                } else {
                    vec!["A", "B"]
                };
                let right_labels = if longer_original {
                    vec!["X", "Y"]
                } else {
                    vec!["X", "Y", "Z"]
                };
                let a = source(&mut dom, &left_labels, Some("restart"));
                let b = source(&mut dom, &right_labels, None);
                let settings = if faithful {
                    WmlComparerSettings::powertools_faithful()
                } else {
                    WmlComparerSettings::default()
                };
                let out = do_lcs_algorithm_for_table(
                    &dom,
                    std::slice::from_ref(&a),
                    std::slice::from_ref(&b),
                    &settings,
                )
                .unwrap();
                let left = &as_group(&a).unwrap().contents;
                let right = &as_group(&b).unwrap().contents;
                assert_sources(&out, left, right);
                if faithful {
                    assert_eq!(
                        out.iter()
                            .map(|sequence| sequence.correlation_status)
                            .collect::<Vec<_>>(),
                        [CorrelationStatus::Deleted, CorrelationStatus::Inserted]
                    );
                } else {
                    assert_eq!(
                        out.iter()
                            .filter(|sequence| sequence.correlation_status
                                == CorrelationStatus::Unknown)
                            .count(),
                        2
                    );
                    assert_eq!(
                        out.last().unwrap().correlation_status,
                        if longer_original {
                            CorrelationStatus::Deleted
                        } else {
                            CorrelationStatus::Inserted
                        }
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod shared_word_alignment_tests {
    use super::*;
    use std::collections::HashSet;

    fn toks(words: &[&str]) -> HashSet<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    fn rows(lists: &[&[&str]]) -> Vec<HashSet<String>> {
        lists.iter().map(|words| toks(words)).collect()
    }

    use WordRowOp::{Delete, Insert, Pair};

    /// Task 22 first table: 3 old rows against 21 new, anchors at new 0/3/7
    /// (here 0/3/7 of 8). Gaps fill positionally around the anchors.
    #[test]
    fn anchors_win_over_positional_heads_with_inserted_gap_rows() {
        let old = rows(&[&["rhythmia"], &["left", "atrium"], &["right", "atrium"]]);
        let new = rows(&[
            &["motivation"],
            &["contribution"],
            &["post"],
            &["atrium", "skills"],
            &["post"],
            &["build"],
            &["post"],
            &["atrium", "range"],
        ]);
        // `atrium` is the only shared token: old row 1 anchors new 3, old
        // row 2 anchors new 7; the header pair comes from gap fill.
        assert_eq!(
            align_rows_by_shared_words(&old, &new),
            vec![
                Pair(0, 0),
                Insert(1),
                Insert(2),
                Pair(1, 3),
                Insert(4),
                Insert(5),
                Insert(6),
                Pair(2, 7),
            ]
        );
    }

    /// No shared token at all: heads pair positionally, the rest inserts.
    #[test]
    fn zero_score_tables_pair_heads_positionally() {
        let old = rows(&[&["february"], &["sat"]]);
        let new = rows(&[&["nev"], &["beosztas"], &["mobilitas"]]);
        assert_eq!(
            align_rows_by_shared_words(&old, &new),
            vec![Pair(0, 0), Pair(1, 1), Insert(2)]
        );
    }

    /// Deleting the old row beats pairing it when both reach the optimum
    /// (Task 22 second table tail: A18 stays deleted, B9 keeps A14).
    #[test]
    fn deletion_wins_ties_against_pairing() {
        let old = rows(&[&["m"], &["n"], &["n"]]);
        let new = rows(&[&["m"], &["n"]]);
        assert_eq!(
            align_rows_by_shared_words(&old, &new),
            vec![Pair(0, 0), Pair(1, 1), Delete(2)]
        );
    }

    /// Symmetric inference (no direct Word case): inserting the new row
    /// beats pairing it on a tie.
    #[test]
    fn insertion_wins_ties_against_pairing() {
        let old = rows(&[&["m"], &["n"]]);
        let new = rows(&[&["m"], &["n"], &["n"]]);
        assert_eq!(
            align_rows_by_shared_words(&old, &new),
            vec![Pair(0, 0), Pair(1, 1), Insert(2)]
        );
    }

    /// A higher-weight anchor pulls the alignment even when an earlier
    /// single-share pairing is available (Task 22: A10 takes B5 for 2).
    #[test]
    fn heavier_anchor_pull_beats_earlier_single() {
        let old = rows(&[&["a", "solo"], &["solo", "double", "trouble"]]);
        let new = rows(&[&["solo"], &["double", "trouble"]]);
        assert_eq!(
            align_rows_by_shared_words(&old, &new),
            vec![Pair(0, 0), Pair(1, 1)]
        );
    }
    #[test]
    fn row_tokens_keep_cell_paragraph_and_tab_boundaries_but_join_run_fragments() {
        let mut dom = Dom::new();
        let document = dom.parse_xdocument(&format!(
            r#"<w:document xmlns:w="{}"><w:body><w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>Al</w:t></w:r><w:r><w:t>pha</w:t></w:r></w:p><w:p><w:r><w:t>Beta</w:t><w:tab/><w:t>Gamma</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Delta</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"#, W::URI
        ));
        let root = dom.root(document).unwrap();
        let body = dom.element(root, &W::body()).unwrap();
        let settings = WmlComparerSettings::default();
        let atoms =
            super::super::atomize::create_comparison_unit_atom_list(&mut dom, body, &settings);
        let units = super::super::units::get_comparison_unit_list(&dom, &atoms, &settings);
        let table = as_group(&units[0]).unwrap();
        assert_eq!(
            row_word_tokens(&dom, &table.contents[0]),
            toks(&["alpha", "beta", "gamma", "delta"])
        );
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod cell_pairing_tests {
    //! #152: a row's cells paired by content — an exact match outranks a
    //! partial one, cells alike in text and properties leave nothing to
    //! guess, and the marks' resolution decides a deletion's pairing.
    use super::*;

    fn face(words: &[&str], text: &str, props: &str) -> CellFace {
        CellFace {
            words: words.iter().map(|w| w.to_lowercase()).collect(),
            text: text.to_string(),
            props: props.to_string(),
        }
    }

    fn pair(a: usize, b: usize) -> WordRowOp {
        WordRowOp::Pair(a, b)
    }

    fn gone(a: usize) -> WordRowOp {
        WordRowOp::Delete(a)
    }

    fn new(b: usize) -> WordRowOp {
        WordRowOp::Insert(b)
    }

    fn h() -> CellFace {
        face(
            &["the", "first", "party"],
            "\u{1}p\u{2}The first party",
            "a",
        )
    }

    fn base(props: &str) -> CellFace {
        face(&["base", "rent"], "\u{1}p\u{2}Base rent", props)
    }

    fn adjustment() -> CellFace {
        face(
            &["base", "rent", "adjustment"],
            "\u{1}p\u{2}Base rent adjustment",
            "b",
        )
    }

    fn end() -> CellFace {
        face(&["end"], "\u{1}p\u{2}End", "c")
    }

    fn tail(props: &str) -> CellFace {
        face(&["tail"], "\u{1}p\u{2}Tail", props)
    }

    fn blank(props: &str) -> CellFace {
        face(&[], "\u{1}p\u{2}", props)
    }

    /// "Base rent" shares its words with "Base rent adjustment", which
    /// contains them: the cell of its own text is the match, in the
    /// middle of the row and before an unchanged tail.
    #[test]
    fn cells_of_one_text_pair_over_a_partial_word_match() {
        assert_eq!(
            cell_ops(&[h(), base("a")], &[h(), adjustment(), base("a")]),
            Some(vec![pair(0, 0), new(1), pair(1, 2)])
        );
        assert_eq!(
            cell_ops(
                &[h(), base("a"), end()],
                &[h(), adjustment(), base("a"), end()]
            ),
            Some(vec![pair(0, 0), new(1), pair(1, 2), pair(2, 3)])
        );
    }

    /// The other way round: "Base rent adjustment" goes, and the deleted
    /// cell is that one, not the "Base rent" a word-set score would pair.
    #[test]
    fn a_deleted_cell_whose_words_another_cell_contains_keeps_its_place() {
        assert_eq!(
            cell_ops(&[h(), adjustment(), base("a")], &[h(), base("a")]),
            Some(vec![pair(0, 0), gone(1), pair(2, 1)])
        );
        assert_eq!(
            cell_ops(
                &[h(), adjustment(), base("a"), end()],
                &[h(), base("a"), end()]
            ),
            Some(vec![pair(0, 0), gone(1), pair(2, 1), pair(3, 2)])
        );
    }

    /// Two cells of one text and one property are one cell to the
    /// comparer too: which is new or gone is not guessed, and the row
    /// keeps the positional mesh. Two properties tell them apart.
    #[test]
    fn cells_alike_in_text_and_properties_leave_the_row_positional() {
        assert_eq!(
            cell_ops(&[h(), tail("one")], &[h(), tail("one"), tail("one")]),
            None
        );
        assert_eq!(
            cell_ops(&[h(), tail("one"), tail("one")], &[h(), tail("one")]),
            None
        );
        // Of one text, no twin, twice over.
        assert_eq!(
            cell_ops(&[h(), tail("one")], &[h(), tail("two"), tail("three")]),
            None
        );
        // A blank cell is a twin by its properties alone.
        assert_eq!(
            cell_ops(&[h(), blank("one")], &[h(), blank("one"), blank("one")]),
            None
        );
        assert_eq!(cell_ops(&[blank("one")], &[blank("two")]), None);
        assert_eq!(
            cell_ops(&[h(), tail("green")], &[h(), tail("pink"), tail("green")]),
            Some(vec![pair(0, 0), new(1), pair(1, 2)])
        );
        assert_eq!(
            cell_ops(&[h(), tail("pink"), tail("green")], &[h(), tail("green")]),
            Some(vec![pair(0, 0), gone(1), pair(2, 1)])
        );
        assert_eq!(
            cell_ops(
                &[h(), blank("green")],
                &[h(), blank("pink"), blank("green")]
            ),
            Some(vec![pair(0, 0), new(1), pair(1, 2)])
        );
    }

    /// One cell goes and another comes: a row's marks are of one type.
    #[test]
    fn a_row_needing_an_inserted_and_a_deleted_cell_keeps_the_positional_mesh() {
        let remove = || face(&["remove", "me"], "\u{1}p\u{2}Remove me", "b");
        let keep = || face(&["keep", "exactly"], "\u{1}p\u{2}Keep exactly", "c");
        let fresh = || face(&["fresh", "two"], "\u{1}p\u{2}Fresh two", "d");
        assert_eq!(
            cell_ops(&[h(), remove(), keep()], &[h(), keep(), fresh()]),
            None
        );
        assert_eq!(
            cell_ops(&[h(), keep(), fresh()], &[h(), remove(), keep()]),
            None
        );
    }

    /// What Accept All leaves, cell for cell: the fit trims from the last
    /// cell back, then a deleted cell's column joins the cell before it.
    #[test]
    fn accepted_cell_spans_fit_the_grid_then_join_the_cell_before() {
        // A deleted middle cell: its column joins the first cell.
        assert_eq!(accepted_spans(&[1, 1, 2], &[false, true, false], 3), [2, 1]);
        // The positional mesh of that row: the deleted tail cell's column
        // joins the cell holding the revised two-column cell.
        assert_eq!(accepted_spans(&[1, 2, 1], &[false, false, true], 3), [1, 2]);
        // A deleted tail cell (#2548), and one at the row's head.
        assert_eq!(accepted_spans(&[1, 1, 1], &[false, false, true], 2), [1, 2]);
        assert_eq!(accepted_spans(&[1, 1, 1], &[true, false, false], 2), [1, 1]);
        // Nothing deleted: the fit alone, a row that fits staying as it is.
        assert_eq!(accepted_spans(&[1, 2, 1], &[false; 3], 4), [1, 2, 1]);
        assert_eq!(accepted_spans(&[1, 2, 1], &[false; 3], 3), [1, 1, 1]);
    }

    /// A cell holding a nested table is no cell of a paragraph with the
    /// same words.
    #[test]
    fn a_nested_table_cell_is_no_paragraph_cell_of_the_same_words() {
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&format!(
            "<w:tr xmlns:w=\"{}\"><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>inside nested</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:tc><w:tc><w:p><w:r><w:t>inside nested</w:t></w:r></w:p></w:tc></w:tr>",
            W::URI
        ));
        let tr = dom.root(doc).unwrap();
        let cells = dom.elements(tr, Some(&W::tc()));
        assert_eq!(cells.len(), 2);
        assert_ne!(cell_text(&dom, cells[0]), cell_text(&dom, cells[1]));
    }
}

/// How many rows of `a` pair one to one with a row of `b` of the same hash:
/// a row on either side pairs at most once.
fn shared_rows<'a>(a: impl Iterator<Item = &'a str>, b: impl Iterator<Item = &'a str>) -> usize {
    let mut left: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for row in b {
        *left.entry(row).or_default() += 1;
    }
    a.filter(|row| {
        left.get_mut(row)
            .filter(|n| **n > 0)
            .map(|n| *n -= 1)
            .is_some()
    })
    .count()
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod shared_rows_tests {
    use super::shared_rows;

    /// Each row on either side pairs once: `[X, X, X]` shares one row with
    /// `[X, Y]`, fewer than `[X, Y]` itself (#1921).
    #[test]
    fn a_duplicate_row_is_shared_once() {
        let score = |a: &[&str], b: &[&str]| shared_rows(a.iter().copied(), b.iter().copied());
        assert_eq!(score(&["X", "X", "X"], &["X", "Y"]), 1);
        assert_eq!(score(&["X", "Y"], &["X", "Y"]), 2);
        assert_eq!(score(&["X", "Y", "X"], &["X", "X", "Z"]), 2);
    }
}
