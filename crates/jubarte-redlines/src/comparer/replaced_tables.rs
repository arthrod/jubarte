// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Word pairs the tables of a replaced region in order (#1817).
//!
//! Word's Compare diffs one flat token stream in which a table's cell and row
//! marks are tokens like any word. Where a region of the original gives way
//! to a region of the revision, the two regions' tables share those marks,
//! so Word pairs the original's k-th table with the revision's k-th table
//! and diffs them row by row, whatever their text. The LCS here matches a
//! table only with an equal table, so such a region came out as the
//! revision's tables inserted whole and the original's deleted whole; Word
//! 16.115 crashed on some of those deleted rows (w12, the empty one-row form
//! boxes).
//!
//! Word pairs tables in all 72 comparisons of the bench corpus whose
//! documents both hold two or more tables, the k-th with the k-th from the
//! region's start (fix23 round 31).
//!
//! Which side leads the blocks around a pair is the platform's: Mac Word
//! writes the revision's first, Windows Word 2024 the original's, where the
//! passes after this one keep that order without folding one side's
//! content into the other's.

use super::atoms::{ComparisonUnit, CorrelatedSequence};
use super::{ComparisonUnitGroupType, CorrelationStatus, WmlComparerSettings, WordPlatform, lcs};
use crate::namespaces::W;
use crate::xmllinq::Dom;

/// One piece of a rebuilt region, in order: so many of the revision's or
/// the original's next units, or the next table of each paired.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Inserted(usize),
    Deleted(usize),
    Paired,
}

fn group_type(u: &ComparisonUnit) -> Option<ComparisonUnitGroupType> {
    match u {
        ComparisonUnit::Group(g) => Some(g.group_type),
        ComparisonUnit::Word(_) => None,
    }
}

fn is_block(u: &ComparisonUnit) -> bool {
    matches!(
        group_type(u),
        Some(ComparisonUnitGroupType::Paragraph | ComparisonUnitGroupType::Table)
    )
}

/// The rebuilt region: around each table pair the two sides' blocks in the
/// platform's order, then the pair; after the last pair the rest the same
/// way. Mac Word writes a replaced region revision first, so there
/// `deletions_first` is false: the revision's blocks, then the original's.
///
/// Windows Word 2024 writes the original's first, its deletions ahead of its
/// insertions as everywhere else in its redline. The passes after this one
/// fold and join what stands next to what as Mac Word's order has it, so
/// that order is written only in a gap where `windows_safe` holds for every
/// one of the original's units and for every one of the revision's units:
/// whole blocks that stand in the story by themselves and read text of
/// their own. Around an empty paragraph, a loose word or a content control
/// those passes fold the revision's paragraph into the original's, or
/// write the control around the other side's content, and Accept All no
/// longer reads as the revision. Such a gap keeps the revision first, as
/// Mac Word writes it: the original's loose words, for one, stay next to
/// the paragraph mark they pair with beyond the region.
///
/// `None` leaves the region as it is: no table on one side, or a unit the
/// reordering could misplace. Only whole paragraphs and tables may precede
/// the last pair; loose words (a paragraph whose mark pairs past the
/// region) only end the rebuilt region, where they still end their
/// paragraph. The same regions pair on both platforms.
fn plan(
    deleted: &[&ComparisonUnit],
    inserted: &[&ComparisonUnit],
    deletions_first: bool,
    windows_safe: impl Fn(&ComparisonUnit) -> bool,
) -> Option<Vec<Step>> {
    let tables = |units: &[&ComparisonUnit]| -> Vec<usize> {
        (0..units.len())
            .filter(|&i| group_type(units[i]) == Some(ComparisonUnitGroupType::Table))
            .collect()
    };
    let (td, ti) = (tables(deleted), tables(inserted));
    let pairs = td.len().min(ti.len());
    if pairs == 0 {
        return None;
    }
    let (dl, il) = (td[pairs - 1] + 1, ti[pairs - 1] + 1);
    let words_end_tail = inserted[il..]
        .iter()
        .chain(&deleted[dl..])
        .skip_while(|u| is_block(u))
        .all(|u| matches!(u, ComparisonUnit::Word(_)));
    if !words_end_tail
        || !deleted[..dl]
            .iter()
            .chain(&inserted[..il])
            .all(|u| is_block(u))
    {
        return None;
    }
    // One gap of the original's `d` units and the revision's `i` goes in
    // Windows Word's order only where both sides stand to it.
    let original_first = |d: &[&ComparisonUnit], i: &[&ComparisonUnit]| {
        deletions_first
            && !d.is_empty()
            && !i.is_empty()
            && d.iter().all(|&u| windows_safe(u))
            && i.iter().all(|&u| windows_safe(u))
    };
    let mut steps = Vec::new();
    let (mut d, mut i) = (0, 0);
    for (&dt, &it) in td.iter().zip(&ti) {
        let first = original_first(&deleted[d..dt], &inserted[i..it]);
        gap(&mut steps, dt - d, it - i, first);
        steps.push(Step::Paired);
        (d, i) = (dt + 1, it + 1);
    }
    let first = original_first(&deleted[d..], &inserted[i..]);
    gap(&mut steps, deleted.len() - d, inserted.len() - i, first);
    Some(steps)
}

/// Whether Windows Word's order is safe around `u` ([`plan`]): a whole
/// paragraph or table that stands in the story by itself, with no content
/// control around it, and reads text of its own.
fn windows_safe(dom: &Dom, u: &ComparisonUnit) -> bool {
    if !is_block(u) {
        return false;
    }
    let atoms = u.descendant_atoms();
    atoms.iter().all(|a| {
        a.ancestor_elements
            .iter()
            .all(|&n| !dom.name_is(n, &W::sdt()) && !dom.name_is(n, &W::sdt_content()))
    }) && atoms.iter().any(|a| {
        dom.name_is(a.content_element, &W::t())
            && !dom.value_str(a.content_element).trim().is_empty()
    })
}

/// One gap of the rebuilt region: `d` of the original's units and `i` of
/// the revision's, the original's first where `deletions_first` and the
/// revision's first otherwise. An empty side writes no step.
fn gap(steps: &mut Vec<Step>, d: usize, i: usize, deletions_first: bool) {
    let mut push = |step| match step {
        Step::Deleted(n) if n > 0 => steps.push(Step::Deleted(n)),
        Step::Inserted(n) if n > 0 => steps.push(Step::Inserted(n)),
        Step::Deleted(_) | Step::Inserted(_) | Step::Paired => {}
    };
    if deletions_first {
        push(Step::Deleted(d));
        push(Step::Inserted(i));
    } else {
        push(Step::Inserted(i));
        push(Step::Deleted(d));
    }
}

/// Rebuilds each replaced region of a body's correlated sequences (a run of
/// deletions and insertions between kept content) whose two sides hold
/// tables, pairing them in order and diffing each pair as one table. The
/// blocks around each pair are written in the platform's order ([`plan`]).
pub fn pair_replaced_tables(
    dom: &mut Dom,
    seqs: &mut Vec<CorrelatedSequence>,
    settings: &WmlComparerSettings,
) {
    let mut out = Vec::with_capacity(seqs.len());
    let mut region = Vec::new();
    for s in std::mem::take(seqs) {
        if matches!(
            s.correlation_status,
            CorrelationStatus::Deleted | CorrelationStatus::Inserted
        ) {
            region.push(s);
        } else {
            rebuild(dom, std::mem::take(&mut region), &mut out, settings);
            out.push(s);
        }
    }
    rebuild(dom, region, &mut out, settings);
    *seqs = out;
}

fn rebuild(
    dom: &mut Dom,
    region: Vec<CorrelatedSequence>,
    out: &mut Vec<CorrelatedSequence>,
    settings: &WmlComparerSettings,
) {
    let units = |status| -> Vec<&ComparisonUnit> {
        region
            .iter()
            .filter(|s| s.correlation_status == status)
            .flat_map(|s| match status {
                CorrelationStatus::Deleted => s.com_units_1.iter().flatten(),
                _ => s.com_units_2.iter().flatten(),
            })
            .collect()
    };
    let Some(steps) = plan(
        &units(CorrelationStatus::Deleted),
        &units(CorrelationStatus::Inserted),
        settings.word_platform == WordPlatform::Windows,
        |u| windows_safe(dom, u),
    ) else {
        out.extend(region);
        return;
    };
    let (mut deleted, mut inserted) = (Vec::new(), Vec::new());
    for s in region {
        deleted.extend(s.com_units_1.unwrap_or_default());
        inserted.extend(s.com_units_2.unwrap_or_default());
    }
    let (mut deleted, mut inserted) = (deleted.into_iter(), inserted.into_iter());
    for step in steps {
        match step {
            Step::Inserted(n) => out.push(CorrelatedSequence::inserted(
                inserted.by_ref().take(n).collect(),
            )),
            Step::Deleted(n) => out.push(CorrelatedSequence::deleted(
                deleted.by_ref().take(n).collect(),
            )),
            Step::Paired => {
                if let (Some(a), Some(b)) = (deleted.next(), inserted.next()) {
                    out.extend(lcs::resolve_correlated_sequences(
                        dom,
                        vec![CorrelatedSequence::paired(
                            CorrelationStatus::Unknown,
                            vec![a],
                            vec![b],
                        )],
                        settings,
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod plan_tests {
    use super::*;
    use crate::comparer::atoms::{
        ComparisonUnitAtom, ComparisonUnitGroup, ComparisonUnitWord, Sha1Keyed,
    };
    use crate::xmllinq::NodeId;

    /// One unit per character. `P` a paragraph that reads text, `T` a table,
    /// `E` an empty paragraph, `S` a paragraph and `t` a table inside a
    /// content control, anything else a loose word.
    fn units(shape: &str) -> Vec<ComparisonUnit> {
        shape
            .chars()
            .map(|c| {
                let atom = ComparisonUnitAtom::new(NodeId(0), Vec::<NodeId>::new(), c.to_string());
                let word = ComparisonUnitWord::new(vec![atom]);
                let group_type = match c {
                    'P' | 'E' | 'S' => ComparisonUnitGroupType::Paragraph,
                    'T' | 't' => ComparisonUnitGroupType::Table,
                    _ => return ComparisonUnit::Word(word),
                };
                ComparisonUnit::Group(ComparisonUnitGroup {
                    correlation_status: CorrelationStatus::Nil,
                    group_type,
                    contents: vec![ComparisonUnit::Word(word)],
                    level: 0,
                    sha1: Sha1Keyed::new(c.to_string()),
                    correlated_sha1_hash: None,
                    structure_sha1_hash: None,
                    atom_count_memo: std::cell::Cell::new(usize::MAX),
                })
            })
            .collect()
    }

    /// A paragraph or a table that reads its own text outside any content
    /// control: what [`windows_safe`] holds for.
    fn plain(c: char) -> bool {
        matches!(c, 'P' | 'T')
    }

    fn plan_in(
        deleted: &str,
        inserted: &str,
        deletions_first: bool,
        safe: impl Fn(char) -> bool,
    ) -> Option<Vec<Step>> {
        let (d, i) = (units(deleted), units(inserted));
        let kind = |u: &ComparisonUnit| {
            deleted
                .chars()
                .chain(inserted.chars())
                .zip(d.iter().chain(&i))
                .find(|(_, x)| std::ptr::eq(*x, u))
                .map(|(c, _)| c)
        };
        plan(
            &d.iter().collect::<Vec<_>>(),
            &i.iter().collect::<Vec<_>>(),
            deletions_first,
            |u| kind(u).is_some_and(&safe),
        )
    }

    /// The plan that writes each gap's revision first.
    fn plan_of(deleted: &str, inserted: &str) -> Option<Vec<Step>> {
        plan_in(deleted, inserted, false, plain)
    }

    /// The Windows plan over plain blocks.
    fn windows_plan_of(deleted: &str, inserted: &str) -> Option<Vec<Step>> {
        plan_in(deleted, inserted, true, plain)
    }

    #[test]
    fn the_kth_tables_pair_with_the_revisions_blocks_first() {
        use Step::*;
        assert_eq!(
            plan_of("PTPT", "PPTTPT"),
            Some(vec![
                Inserted(2),
                Deleted(1),
                Paired,
                Deleted(1),
                Paired,
                Inserted(2)
            ])
        );
    }

    #[test]
    fn the_unpaired_tables_end_the_region_revision_first() {
        use Step::*;
        assert_eq!(
            plan_of("TPTT", "PT"),
            Some(vec![Inserted(1), Paired, Deleted(3)])
        );
        assert_eq!(plan_of("T", "TPT"), Some(vec![Paired, Inserted(2)]));
    }

    #[test]
    fn a_side_without_a_table_leaves_the_region() {
        assert_eq!(plan_of("PP", "PTP"), None);
        assert_eq!(plan_of("TP", "PP"), None);
    }

    #[test]
    fn a_loose_word_before_the_last_pair_leaves_the_region() {
        assert_eq!(plan_of("PwT", "T"), None);
        assert_eq!(plan_of("T", "wT"), None);
    }

    #[test]
    fn loose_words_may_only_end_the_rebuilt_region() {
        use Step::*;
        assert_eq!(plan_of("T", "TPww"), Some(vec![Paired, Inserted(3)]));
        assert_eq!(
            plan_of("TPw", "TP"),
            Some(vec![Paired, Inserted(1), Deleted(2)])
        );
        // The revision's words would be cut off from their paragraph's mark
        // by the original's paragraph written after them.
        assert_eq!(plan_of("TP", "Tw"), None);
        assert_eq!(plan_of("TwP", "T"), None);
    }

    /// Windows Word 2024 writes a replaced region's deletions before its
    /// insertions: on that platform every gap of plain blocks puts the
    /// original's before the revision's, before each table pair and after
    /// the last one. A base table followed by a paragraph of its own,
    /// against a revision table followed by an extra table, ends on the
    /// paragraph and then the table, not the other way round.
    #[test]
    fn windows_writes_each_gaps_deletions_before_its_insertions() {
        use Step::*;
        assert_eq!(
            windows_plan_of("TP", "TT"),
            Some(vec![Paired, Deleted(1), Inserted(1)])
        );
        assert_eq!(
            windows_plan_of("PTPT", "PPTTPT"),
            Some(vec![
                Deleted(1),
                Inserted(2),
                Paired,
                Deleted(1),
                Paired,
                Inserted(2)
            ])
        );
        assert_eq!(
            windows_plan_of("TPTT", "PT"),
            Some(vec![Inserted(1), Paired, Deleted(3)])
        );
        assert_eq!(windows_plan_of("T", "TPT"), Some(vec![Paired, Inserted(2)]));
        assert_eq!(
            windows_plan_of("T", "TPww"),
            Some(vec![Paired, Inserted(3)])
        );
        assert_eq!(windows_plan_of("TPP", "T"), Some(vec![Paired, Deleted(2)]));
    }

    /// The same regions pair on both platforms: what Mac Word's order cannot
    /// rebuild, Windows Word's leaves alone too.
    #[test]
    fn windows_pairs_the_regions_the_mac_pairs() {
        assert_eq!(windows_plan_of("PP", "PTP"), None);
        assert_eq!(windows_plan_of("TP", "PP"), None);
        assert_eq!(windows_plan_of("PwT", "T"), None);
        assert_eq!(windows_plan_of("T", "wT"), None);
        assert_eq!(windows_plan_of("TP", "Tw"), None);
        assert_eq!(windows_plan_of("TwP", "T"), None);
    }

    /// The original's loose words end the region next to the paragraph mark
    /// they pair with beyond it. The revision's blocks written after them
    /// would come between the two, so that tail keeps the revision first.
    #[test]
    fn windows_keeps_the_revision_first_where_the_originals_loose_words_end() {
        use Step::*;
        assert_eq!(
            windows_plan_of("TPw", "TP"),
            Some(vec![Paired, Inserted(1), Deleted(2)])
        );
        // The revision's loose words end the region with nothing after them:
        // the tail reads the same in both orders.
        assert_eq!(windows_plan_of("T", "TPw"), Some(vec![Paired, Inserted(2)]));
    }

    /// The passes after the plan fold an empty paragraph, or a block inside
    /// a content control, into whatever the other side writes next to it.
    /// A gap with one on the original's side, or first on the revision's,
    /// keeps the revision first: Windows Word's order is written only where
    /// Accept All and Reject All still read as the two documents.
    #[test]
    fn windows_keeps_the_revision_first_around_what_the_later_passes_fold() {
        use Step::*;
        // After the last pair: such a block on the original's side, ...
        assert_eq!(
            windows_plan_of("TE", "TT"),
            Some(vec![Paired, Inserted(1), Deleted(1)])
        );
        assert_eq!(
            windows_plan_of("TS", "TT"),
            Some(vec![Paired, Inserted(1), Deleted(1)])
        );
        assert_eq!(
            windows_plan_of("Tt", "TP"),
            Some(vec![Paired, Inserted(1), Deleted(1)])
        );
        // ... or first on the revision's.
        assert_eq!(
            windows_plan_of("TP", "TET"),
            Some(vec![Paired, Inserted(2), Deleted(1)])
        );
        assert_eq!(
            windows_plan_of("TP", "TST"),
            Some(vec![Paired, Inserted(2), Deleted(1)])
        );
        // Before a pair, a plain gap takes the Windows order only when every
        // block on both sides is safe (F2).
        assert_eq!(
            windows_plan_of("PT", "PT"),
            Some(vec![Deleted(1), Inserted(1), Paired])
        );
        assert_eq!(
            windows_plan_of("PT", "PET"),
            Some(vec![Inserted(2), Deleted(1), Paired])
        );
        assert_eq!(
            windows_plan_of("ET", "PT"),
            Some(vec![Inserted(1), Deleted(1), Paired])
        );
        assert_eq!(
            windows_plan_of("ST", "PT"),
            Some(vec![Inserted(1), Deleted(1), Paired])
        );
        assert_eq!(
            windows_plan_of("PT", "ET"),
            Some(vec![Inserted(1), Deleted(1), Paired])
        );
        // One gap's blocks do not speak for another's.
        assert_eq!(
            windows_plan_of("ETT", "PTP"),
            Some(vec![
                Inserted(1),
                Deleted(1),
                Paired,
                Deleted(1),
                Inserted(1)
            ])
        );
    }
}
