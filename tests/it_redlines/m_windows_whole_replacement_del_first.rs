// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! `--mode word-windows` writes a whole replacement's deletions before its
//! insertions, as Windows Word 2024's Compare does.
//!
//! When base and next are unrelated, the compare takes its whole-replacement
//! shortcut, which returns next's inserted sequence first and base's deleted
//! sequence after it: Mac Word 16's order, which `--mode word` keeps. On the
//! Windows platform the shortcut's deletions move ahead of its insertions.
//!
//! The pairs are small synthetic unrelated documents, in the shapes in which
//! that order reaches the page: a next that ends on a table, the same next
//! with an empty closing paragraph (Windows Word then joins the base's last
//! deleted paragraph and the revision's first words in one paragraph), and a
//! base that ends on an empty paragraph as well. Two other shapes are not
//! among them. A replacement whose last inserted paragraph folds into its
//! first deleted one is still written insertions first:
//! `merge_replaced_paragraphs_in` writes Mac Word's order there again. Where
//! the shortcut pairs words inside a paragraph, the reorder stays between
//! two kept words, so Accept All and Reject All still read as the two
//! documents.
//!
//! Both documents holding tables pairs the base's table with the revision's
//! and diffs them cell by cell (#1817). The blocks the base has after its
//! table and the revision after theirs then follow the pair, in the
//! platform's order: Windows Word the base's before the revision's, Mac
//! Word the revision's before the base's. Windows Word's order is written
//! only around plain blocks that read text: the passes after the table plan
//! fold an empty paragraph or a content control into the other side's
//! content, so such a gap keeps the revision first, and Accept All and
//! Reject All keep reading as the two documents.
//!
//! Accept All and Reject All are the real resolution throughout, compared
//! with the two documents paragraph for paragraph and table for table, not
//! as text alone.

use jubarte::comparer::CompareMode;
use jubarte::namespaces::W;

use crate::common::docx::{self, para};
use crate::common::redline_probe::{
    assert_resolves, body_blocks, redline, sides, signs, text, views,
};

const BASE: [&str; 3] = [
    "Helvetica Font Demo",
    "This document demonstrates the Helvetica font family.",
    "Helvetica is a classic Swiss sans-serif typeface.",
];

/// The revision: a title, two blank paragraphs and a checklist table.
const REVISION: [&str; 3] = ["HR Onboarding Checklist", "", ""];

/// A checklist table.
const CHECKLIST: [&[&str]; 3] = [
    &["Step", "Task", "Done"],
    &["1", "Sign NDA", "Yes"],
    &["2", "Setup laptop", "No"],
];

/// A table unlike the checklist in every cell.
const ROSTER: [&[&str]; 3] = [
    &["Phase", "Owner", "State"],
    &["Plan", "Rental desk", "Open"],
    &["Run", "Studio lead", "Shut"],
];

/// A second table unlike both, for a revision that adds a table.
const REGISTER: [&[&str]; 3] = [
    &["Code", "Label", "Note"],
    &["A7", "Badge", "Temporary"],
    &["B2", "Laptop", "Issued"],
];

/// A third table, for a revision that adds two.
const QUARTERS: [&[&str]; 3] = [
    &["Quarter", "Lead", "Flag"],
    &["Q1", "North team", "Green"],
    &["Q2", "South team", "Amber"],
];

/// A table of `rows`: each row its cells, each cell one paragraph.
fn table(rows: &[&[&str]]) -> String {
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

/// A package whose body is `paragraphs`, then `blocks`, then an empty
/// paragraph when `closing`.
fn package(paragraphs: &[&str], blocks: &str, closing: bool) -> Vec<u8> {
    let mut body: String = paragraphs.iter().map(|line| para(line)).collect();
    body.push_str(blocks);
    if closing {
        body.push_str(&para(""));
    }
    docx::docx(&body)
}

/// One unrelated pair: its name, its two packages, and the signs `--mode
/// word` and `--mode word-windows` write it in.
struct Pair {
    name: &'static str,
    original: Vec<u8>,
    revised: Vec<u8>,
    word: &'static str,
    windows: &'static str,
}

fn unrelated() -> Vec<Pair> {
    let checklist = table(&CHECKLIST);
    vec![
        Pair {
            name: "a next that ends on a table",
            original: package(&BASE, "", false),
            revised: package(&REVISION, &checklist, false),
            word: "++++---",
            windows: "---++++",
        },
        Pair {
            name: "a next that closes on an empty paragraph after its table",
            original: package(&BASE, "", false),
            revised: package(&REVISION, &checklist, true),
            word: "++++---",
            windows: "--*+++.",
        },
        Pair {
            name: "a base and a next that both close on an empty paragraph",
            original: package(&BASE, "", true),
            revised: package(&REVISION, &checklist, true),
            word: "++++---.",
            windows: "---++++.",
        },
    ]
}

/// In every stretch of one-sided body blocks, a deleted or an inserted block
/// standing between the blocks that are neither, every deleted block
/// precedes the inserted ones.
fn assert_deletions_first(label: &str, docx: &[u8]) {
    let sides = sides(docx);
    assert!(
        sides.contains(&Some(true)),
        "{label}: nothing is inserted in {}",
        signs(docx)
    );
    assert!(
        sides.contains(&Some(false)),
        "{label}: nothing is deleted in {}",
        signs(docx)
    );
    let mut inserted = false;
    for side in sides {
        match side {
            Some(true) => inserted = true,
            Some(false) => assert!(
                !inserted,
                "{label}: a deleted block follows an inserted one in {}",
                signs(docx)
            ),
            None => inserted = false,
        }
    }
}

#[test]
fn a_whole_replacement_writes_deletions_first_in_word_windows() {
    for pair in unrelated() {
        let out = redline(&pair.original, &pair.revised, CompareMode::WordWindows);
        assert_deletions_first(pair.name, &out);
        assert_eq!(signs(&out), pair.windows, "{}", pair.name);
        crate::common::validity::assert_word_valid_package(&out);
    }
}

#[test]
fn word_keeps_insertions_first_for_a_whole_replacement() {
    for pair in unrelated() {
        let out = redline(&pair.original, &pair.revised, CompareMode::Word);
        assert_eq!(signs(&out), pair.word, "{}: today's order", pair.name);
        let sides = sides(&out);
        let first_deleted = sides
            .iter()
            .position(|&side| side == Some(false))
            .expect("a deleted block");
        let last_inserted = sides
            .iter()
            .rposition(|&side| side == Some(true))
            .expect("an inserted block");
        assert!(
            last_inserted < first_deleted,
            "{}: a deleted block precedes an inserted one in {}",
            pair.name,
            signs(&out)
        );
    }
}

/// Windows Word joins the base's last deleted paragraph and the revision's
/// first words in one paragraph, on an inserted mark, the deletion before
/// the insertion; the base's other paragraphs keep their own.
#[test]
fn windows_word_joins_the_last_deleted_paragraph_with_the_first_inserted_one() {
    let pair = unrelated().remove(1);
    let out = redline(&pair.original, &pair.revised, CompareMode::WordWindows);
    let (dom, blocks) = body_blocks(&out);
    let joined = blocks[2];
    let mark = dom
        .element(joined, &W::p_pr())
        .and_then(|ppr| dom.element(ppr, &W::r_pr()))
        .expect("the joined paragraph has properties");
    assert!(
        dom.element(mark, &W::ins()).is_some(),
        "its mark is inserted"
    );
    assert!(
        dom.element(mark, &W::del()).is_none(),
        "its mark is not deleted"
    );
    let reads: Vec<(char, String)> = dom
        .elements(joined, None)
        .into_iter()
        .filter(|&c| !dom.name_is(c, &W::p_pr()))
        .map(|c| {
            let kind = match dom.name(c) {
                Some(n) if n == W::ins() => 'i',
                Some(n) if n == W::del() => 'd',
                _ => 'x',
            };
            (kind, text(&dom, c))
        })
        .collect();
    assert_eq!(
        reads,
        [
            (
                'd',
                "Helvetica is a classic Swiss sans-serif typeface.".to_string()
            ),
            ('i', "HR Onboarding Checklist".to_string()),
        ]
    );
    assert_eq!(text(&dom, blocks[0]), "Helvetica Font Demo");
    assert_eq!(
        text(&dom, blocks[1]),
        "This document demonstrates the Helvetica font family."
    );
    crate::common::validity::assert_word_valid_package(&out);
}

/// The order of the blocks is all that differs between the two platforms:
/// each redline resolves to the two documents, paragraph for paragraph and
/// table for table.
#[test]
fn the_two_orders_accept_and_reject_to_the_same_document() {
    for pair in unrelated() {
        let word = redline(&pair.original, &pair.revised, CompareMode::Word);
        let windows = redline(&pair.original, &pair.revised, CompareMode::WordWindows);
        assert_eq!(views(&word), views(&windows), "{}", pair.name);
        assert_resolves(&windows, &pair.original, &pair.revised, pair.name);
    }
}

/// A whole replacement whose two documents both hold tables, in the shape
/// of the bench's hr-onboarding checklist against a report: the base is one
/// table and the paragraph after it, the revision three tables with a
/// paragraph between each. No cell and no paragraph reads alike on the two
/// sides, so Word pairs the base's table with the revision's first and
/// diffs it cell by cell. After that pair the base has its paragraph and
/// the revision its other blocks: the table plan's `TP` against `TPTPT`.
fn table_pair() -> (Vec<u8>, Vec<u8>) {
    let original = docx::docx(&format!(
        "{}{}",
        table(&CHECKLIST),
        para("Original closing line that the next drops.")
    ));
    (original, three_tables())
}

/// The revision of [`table_pair`]: three tables with a paragraph between.
fn three_tables() -> Vec<u8> {
    docx::docx(&format!(
        "{}{}{}{}{}",
        table(&ROSTER),
        para("Fresh agenda note below."),
        table(&REGISTER),
        para("Second fresh note follows."),
        table(&QUARTERS)
    ))
}

/// Windows Word writes the base's paragraph after its table before the
/// revision's blocks after theirs, as it writes every deletion before the
/// insertion it stands against: the paired table, the deleted paragraph,
/// then the inserted ones. The paragraph has to be written there: every
/// table the revision adds is a barrier to the paragraph reorder that
/// settles the order of the other blocks.
#[test]
fn windows_writes_the_trailing_deletion_before_the_extra_tables() {
    let (original, revised) = table_pair();
    let out = redline(&original, &revised, CompareMode::WordWindows);
    assert_deletions_first("a paired table and the blocks after it", &out);
    assert_eq!(signs(&out), "*-++++");
    assert_eq!(
        sides(&out),
        [
            None,
            Some(false),
            Some(true),
            Some(true),
            Some(true),
            Some(true)
        ]
    );
    let (dom, blocks) = body_blocks(&out);
    assert!(
        dom.name_is(blocks[0], &W::tbl()),
        "the first block is the paired table"
    );
    // The paired table reads both sides' cells: the base's word deleted
    // before the revision's inserted.
    let first_cell = dom.descendants(blocks[0], Some(&W::tc()))[0];
    let reads: Vec<(char, String)> = dom
        .elements(
            dom.element(first_cell, &W::p()).expect("a cell paragraph"),
            None,
        )
        .into_iter()
        .map(|c| {
            let kind = match dom.name(c) {
                Some(n) if n == W::ins() => 'i',
                Some(n) if n == W::del() => 'd',
                _ => 'x',
            };
            (kind, text(&dom, c))
        })
        .collect();
    assert_eq!(
        reads,
        [('d', "Step".to_string()), ('i', "Phase".to_string())]
    );
    assert_eq!(
        text(&dom, blocks[1]),
        "Original closing line that the next drops."
    );
    assert_eq!(text(&dom, blocks[2]), "Fresh agenda note below.");
    assert_eq!(
        text(&dom, blocks[3]),
        "CodeLabelNoteA7BadgeTemporaryB2LaptopIssued"
    );
    assert_eq!(text(&dom, blocks[4]), "Second fresh note follows.");
    assert_eq!(
        text(&dom, blocks[5]),
        "QuarterLeadFlagQ1North teamGreenQ2South teamAmber"
    );
    assert_resolves(&out, &original, &revised, "word-windows");
    crate::common::validity::assert_word_valid_package(&out);
}

/// Mac Word 16 writes the revision's blocks first in each gap of a region
/// whose tables pair: the revision's other blocks after the pair, and the
/// base's paragraph after them.
#[test]
fn word_keeps_the_revision_first_around_a_paired_table() {
    let (original, revised) = table_pair();
    let out = redline(&original, &revised, CompareMode::Word);
    assert_eq!(
        signs(&out),
        "*++++-",
        "Mac Word 16 writes the revision's blocks first"
    );
    assert_resolves(&out, &original, &revised, "word");
    crate::common::validity::assert_word_valid_package(&out);
}

/// A content control (`w:sdt`) around `blocks`.
fn control(blocks: &str) -> String {
    format!(
        "<w:sdt><w:sdtPr><w:id w:val=\"1\"/></w:sdtPr><w:sdtContent>{blocks}</w:sdtContent></w:sdt>"
    )
}

/// Windows Word's order is written only where the passes after the table
/// plan keep it as such. A content control among the original's trailing
/// paragraphs is not such a place: with the plan moving them ahead of the
/// revision's blocks, Accept All read the revision's first paragraph with
/// five spaces before its words (the same as bench pair `60697d46b7…`,
/// strict01 against the OOXML style link demo, where twenty came before
/// its title). The gap keeps the revision first, as Mac Word writes it,
/// and the redline reads as the two documents.
#[test]
fn windows_keeps_the_revision_first_around_a_content_control() {
    let original = docx::docx(&format!(
        "{}{}{}",
        table(&CHECKLIST),
        para("Original closing line that the next drops."),
        control(&format!(
            "{}{}",
            para("A paragraph kept inside a control."),
            para("Another one inside the same control.")
        ))
    ));
    let revised = three_tables();
    let out = redline(&original, &revised, CompareMode::WordWindows);
    assert_eq!(
        signs(&out),
        "*++++-",
        "the revision's blocks stay ahead of the original's"
    );
    assert_resolves(&out, &original, &revised, "word-windows");
    crate::common::validity::assert_word_valid_package(&out);
}

/// The same around an empty paragraph first on the revision's side. In
/// bench pair `73444f5e84…` the original's empty paragraph, written before
/// the revision's, let the passes after the plan fold the revision's into
/// it, and Accept All lost the empty paragraph between the revision's two
/// tables.
#[test]
fn windows_keeps_the_revision_first_around_an_empty_paragraph() {
    let original = docx::docx(&format!(
        "{}{}",
        table(&CHECKLIST),
        para("Original closing line that the next drops.")
    ));
    let revised = docx::docx(&format!(
        "{}{}{}{}{}",
        table(&ROSTER),
        para(""),
        table(&REGISTER),
        para("Second fresh note follows."),
        table(&QUARTERS)
    ));
    let out = redline(&original, &revised, CompareMode::WordWindows);
    assert_eq!(
        signs(&out),
        "*++++-",
        "the revision's blocks stay ahead of the original's"
    );
    assert_resolves(&out, &original, &revised, "word-windows");
    crate::common::validity::assert_word_valid_package(&out);
}

/// A pair the whole-replacement shortcut takes while pairing words inside
/// its paragraphs: two one-page demos whose titles and sentences share a
/// few words (the shape of bench pair `file_139` against `file_140`).
/// Windows Word 2024 keeps each paragraph's shared words in place there,
/// so a deletion never moves past a kept word: Reject All still reads as
/// the original and Accept All as the revision.
#[test]
fn windows_keeps_a_paired_paragraphs_words_in_place() {
    const ORIGINAL: [&str; 4] = [
        "file_139.docx",
        "Heading 3 Style Demo",
        "This document demonstrates Heading 3 paragraph style.",
        "Heading 3 provides a third level of document hierarchy.",
    ];
    const REVISED: [&str; 4] = [
        "file_140.docx",
        "Font Size 12 Demo",
        "This document demonstrates font size 12 point text.",
        "Size 12 is a standard readable font size for documents.",
    ];
    let original = package(&ORIGINAL, "", false);
    let revised = package(&REVISED, "", false);
    for mode in [CompareMode::Word, CompareMode::WordWindows] {
        let out = redline(&original, &revised, mode);
        assert_resolves(&out, &original, &revised, &format!("{mode:?}"));
        crate::common::validity::assert_word_valid_package(&out);
    }
}
