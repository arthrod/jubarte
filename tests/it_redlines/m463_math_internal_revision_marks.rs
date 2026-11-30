// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! M463 — inserted/deleted OMML math carries Word's INTERNAL revision marks:
//! each `m:r` wraps its (m:rPr?, w:rPr?, m:t*) in `w:ins`/`w:del` (m:t stays
//! m:t — never delText), and each `m:ctrlPr` holds a `w:ins`/`w:del` with the
//! Cambria Math rPr. Word does NOT wrap the whole `m:oMath(Para)` in an outer
//! `w:ins`/`w:del`.
//!
//! Oracle: behavior__math_func_tests_0434dd11 ×
//! behavior__math_groupchr_tests_4a4970fc. LibreOffice renders Word's
//! internal-marked math as placeholder boxes; our outer-wrapped clean math
//! rendered as live formulas — every formula's ink diverged from the oracle
//! (54.6 on this pair, math family n=28 mean ≈58).

use std::io::Read;
use std::path::PathBuf;

use jubarte::document_comparer::compare_documents;

/// The element name opening the last tag strictly before `i`.
fn last_tag_before(hay: &str, i: usize) -> &str {
    let start = hay[..i].rfind('<').unwrap_or(0);
    let rest = &hay[start..i];
    let end = rest.find([' ', '>', '/']).unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn math_revision_marks_go_inside_runs() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src = root
        .join("tests/corpus/bench/neurotic_docx_bench/corpus/word_redlines_superdoc/docx_source");
    let a = src.join("behavior__math_func_tests_0434dd11.docx");
    let b = src.join("behavior__math_groupchr_tests_4a4970fc.docx");
    if !a.exists() || !b.exists() {
        eprintln!("skip: fixtures missing");
        return;
    }
    let out = compare_documents(
        &std::fs::read(&a).unwrap(),
        &std::fs::read(&b).unwrap(),
        "Redline",
    )
    .expect("compare");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(out)).unwrap();
    let mut f = zip.by_name("word/document.xml").unwrap();
    let mut xml = String::new();
    f.read_to_string(&mut xml).unwrap();
    // Collapse inter-tag whitespace (source pretty-printing survives in
    // cloned math subtrees).
    let flat: String = xml
        .split('>')
        .map(str::trim_start)
        .collect::<Vec<_>>()
        .join(">");

    // (a) no outer revision wrap directly around the math object
    for pat in ["<m:oMathPara>", "<m:oMath>"] {
        for (i, _) in flat.match_indices(pat) {
            let tag = last_tag_before(&flat, i);
            assert!(
                tag != "<w:ins" && tag != "<w:del",
                "math object must not be outer-wrapped (found {tag} before {pat})"
            );
        }
    }
    // (b) inserted math run: internal w:ins inside m:r
    assert!(
        flat.contains("<m:r><w:ins "),
        "expected internal w:ins inside m:r"
    );
    // (c) deleted math run: internal w:del inside m:r, content stays m:t
    assert!(
        flat.contains("<m:r><w:del "),
        "expected internal w:del inside m:r"
    );
    let mut pos = 0;
    while let Some(j) = flat[pos..].find("<m:r><w:del ") {
        let at = pos + j;
        let seg_end = flat[at..].find("</m:r>").map_or(flat.len(), |e| at + e);
        let seg = &flat[at..seg_end];
        assert!(
            !seg.contains("<w:delText"),
            "math del content must stay m:t, got: {seg}"
        );
        pos = seg_end;
    }
    // (d) ctrlPr revision mark
    assert!(
        flat.contains("<m:ctrlPr><w:ins ") || flat.contains("<m:ctrlPr><w:del "),
        "expected ctrlPr revision mark"
    );
}

/// #177's probe: prose replaced by inline math, a table and a blank
/// paragraph. Word's own Compare of this pair (Word for Mac, 2026-11-30)
/// writes `<m:r><w:ins …><w:rPr>…</w:rPr><m:t>x</m:t></w:ins></m:r>`, the
/// shape OpenXmlValidator reports as `Sch_InvalidElementContentExpectingComplex`;
/// Word opens jubarte's redline of it without repair in both modes, and its
/// Accept All and Reject All give B and A. So the shape stays, in both
/// modes, and neither `jubarte validate` nor the settled views object.
#[test]
fn inserted_inline_math_before_a_table_keeps_words_marks_and_settles() {
    use crate::common::docx::{docx, part_string};
    use crate::common::validity::assert_word_valid_package;
    use jubarte::comparer::{CompareMode, WmlComparerSettings};
    use jubarte::document_comparer::{
        accept_revisions, compare_documents_with_settings, reject_revisions,
    };
    const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
    let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let a = docx(&(p("Kept heading") + &p("Old prose sentence.")));
    let b = docx(&format!(
        r#"{}<w:p><m:oMath xmlns:m="{M}"><m:r><m:t>x=5</m:t></m:r></m:oMath></w:p><w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#,
        p("Kept heading")
    ));
    let text = |pkg: &[u8]| -> String {
        let xml = part_string(pkg, "word/document.xml").unwrap();
        let mut out = String::new();
        for piece in xml.split('<').skip(1) {
            let (tag, rest) = piece.split_once('>').unwrap_or((piece, ""));
            if tag.starts_with("w:t") && !tag.starts_with("w:tbl") && !tag.starts_with("w:tc")
                || tag.starts_with("m:t") && !tag.starts_with("m:type")
                || tag.starts_with("w:delText")
            {
                out.push_str(rest);
            } else if tag == "/w:p" {
                out.push('|');
            }
        }
        out
    };
    // A `w:ins` element, with or without attributes, that directly wraps an
    // `m:r`: the run-level shape Word does not write around math runs.
    let ins_wraps_math_run = |xml: &str| {
        xml.match_indices("<w:ins").any(|(at, _)| {
            let tag = &xml[at + "<w:ins".len()..];
            let Some(end) = tag.find('>') else {
                return false;
            };
            (tag.starts_with('>') || tag.starts_with(' '))
                && !tag[..end].ends_with('/')
                && (tag[end + 1..].starts_with("<m:r>") || tag[end + 1..].starts_with("<m:r "))
        })
    };
    assert!(ins_wraps_math_run("<w:ins><m:r>"));
    assert!(ins_wraps_math_run(r#"<w:ins w:id="1" w:author="a"><m:r>"#));
    assert!(!ins_wraps_math_run(
        r#"<m:r><w:ins w:id="1" w:author="a"/><m:t>"#
    ));
    assert!(!ins_wraps_math_run(r#"<w:ins w:id="1"><m:rPr>"#));
    assert_eq!(text(&a), "Kept heading|Old prose sentence.|");
    assert_eq!(text(&b), "Kept heading|x=5|Cell|");
    for mode in [CompareMode::Word, CompareMode::WordWindows] {
        let redline =
            compare_documents_with_settings(&a, &b, &WmlComparerSettings::new(mode)).unwrap();
        assert_word_valid_package(&redline);
        let xml = part_string(&redline, "word/document.xml").unwrap();
        assert!(xml.contains("<m:r><w:ins "), "{mode:?}: {xml}");
        assert!(!ins_wraps_math_run(&xml), "{mode:?}: {xml}");
        let accepted = accept_revisions(&redline).unwrap();
        let rejected = reject_revisions(&redline).unwrap();
        assert_eq!(text(&accepted), text(&b), "{mode:?} accept");
        assert_eq!(text(&rejected), text(&a), "{mode:?} reject");
    }
}
