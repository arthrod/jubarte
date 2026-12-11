// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! #382: Word's East Asian fallback is a cascade. A character the first
//! face lacks falls to the next face that has it: MS Mincho, then Yu
//! Gothic, then Microsoft JhengHei. We painted every character of a run
//! in the first face, so the 72 characters MS Mincho lacks came out as
//! .notdef boxes.

use super::*;

/// Word's own East Asian faces, or nothing to walk the cascade with.
fn word_cjk_fonts() -> Option<Fonts<'static>> {
    let dir = std::path::Path::new("/Applications/Microsoft Word.app/Contents/Resources/DFonts");
    for face in ["msmincho.ttc", "YuGothR.ttc", "MSJH.ttf"] {
        if !dir.join(face).is_file() {
            return None;
        }
    }
    let mut embedded = font::EmbeddedFonts::new();
    font::add_cjk_fallbacks(&mut embedded);
    Some(Fonts::for_document(Box::leak(Box::new(embedded))))
}

/// A run whose East Asian face is a Latin one, as #382's document: its
/// text falls back to Word's East Asian faces.
fn cjk_run_style() -> RunStyle {
    let mut style = default_run_style();
    style.family_ea = Some("Calibri".into());
    style.size = 12.0;
    style
}

/// The face, the text and the glyphs of every glyph the run paints.
fn painted(fonts: &Fonts, lay: &Layout) -> Vec<(String, String, Vec<u16>, FaceRef)> {
    lay.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text {
                face, text, glyphs, ..
            } => Some((
                fonts.get(*face).pdf_name().to_string(),
                text.clone(),
                glyphs.clone(),
                *face,
            )),
            _ => None,
        })
        .collect()
}

/// The face a character is painted in.
fn face_of(painted: &[(String, String, Vec<u16>, FaceRef)], c: char) -> Option<String> {
    painted
        .iter()
        .find(|(_, text, _, _)| text.contains(c))
        .map(|(face, _, _, _)| face.clone())
}

#[test]
fn a_cjk_character_falls_down_the_cascade_to_the_face_that_has_it() {
    let Some(fonts) = word_cjk_fonts() else {
        return;
    };
    let mut lay = Layout::new(&fonts, Defaults::word().page, HfChrome::default(), 15);
    let run = TextRun::new("作强为", cjk_run_style());
    lay.paint_stretched(&[run], 72.0, 700.0, 2.0);
    let painted = painted(&fonts, &lay);
    // MS Mincho has 作; Yu Gothic has 强 (Microsoft JhengHei has it too
    // and comes after Yu Gothic); Microsoft JhengHei has 为 alone.
    assert!(
        face_of(&painted, '作').is_some_and(|face| face.contains("Mincho")),
        "作 paints in MS Mincho: {painted:?}"
    );
    assert!(
        face_of(&painted, '强').is_some_and(|face| face.contains("YuGothic")),
        "强 paints in Yu Gothic: {painted:?}"
    );
    assert!(
        face_of(&painted, '为').is_some_and(|face| face.contains("JhengHei")),
        "为 paints in Microsoft JhengHei: {painted:?}"
    );
    // No character is painted as .notdef any more.
    for (face, text, glyphs, _) in &painted {
        assert!(
            glyphs.iter().all(|gid| *gid != 0),
            "{text} paints .notdef in {face}"
        );
    }
}

#[test]
fn every_character_the_fallback_face_lacks_finds_a_face_that_has_it() {
    let Some(fonts) = word_cjk_fonts() else {
        return;
    };
    // The characters MS Mincho lacks in #382's document: 强权类 are in
    // Yu Gothic, the rest in Microsoft JhengHei alone.
    let text = "强权类为优传伤值创势实导应总报择损时显术疗组织绍药获虑见认讨论该调输这进选间险频风";
    let mut lay = Layout::new(&fonts, Defaults::word().page, HfChrome::default(), 15);
    let run = TextRun::new(text, cjk_run_style());
    lay.paint_stretched(&[run], 72.0, 700.0, 2.0);
    let painted = painted(&fonts, &lay);
    for (face, text, glyphs, _) in &painted {
        assert!(
            glyphs.iter().all(|gid| *gid != 0),
            "{text} paints .notdef in {face}"
        );
    }
    // Every character is painted in a face that has its glyph.
    for c in text.chars() {
        let face = painted
            .iter()
            .find(|(_, painted, _, _)| painted.contains(c))
            .map(|(_, _, _, face)| *face);
        let Some(face) = face else {
            panic!("{c} is not painted at all");
        };
        assert_ne!(fonts.get(face).glyph(c), 0, "{c} has no glyph in its face");
    }
}
