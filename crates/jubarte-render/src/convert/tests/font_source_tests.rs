// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Where a catalogue slot's face comes from, and what happens when no
//! source has one: a build without `embedded-fonts` (#196) on a machine
//! without the face. The catalogue is injected here, so each test states
//! its sources whatever this build embeds and whatever this machine has
//! installed.

use super::*;

/// A catalogue no source fills, for the scope of `f`.
fn without_catalogue_fonts<T>(f: impl FnOnce() -> T) -> T {
    font::with_slot_loader(|_| None, f)
}

#[test]
fn a_slot_no_source_fills_hands_out_an_absent_face_instead_of_panicking() {
    without_catalogue_fonts(|| {
        let fonts = Fonts::new();
        for id in FaceId::all() {
            assert!(font::catalogue_face(id).is_none(), "{id:?} is not loaded");
            let face = fonts.get(id);
            assert!(face.is_absent(), "{id:?}");
            assert_eq!(face.pdf_name(), "", "{id:?} names no physical face");
            assert!(face.bytes().is_empty(), "{id:?} carries no program");
            // It measures like a plain text face, so a layout that reaches
            // it divides by nothing zero and indexes nothing empty.
            assert_eq!(
                face.width_1000('x'),
                500,
                "{id:?}: glyph 0 moves half an em"
            );
            assert!(face.single_line_pt(11.0) > 0.0, "{id:?}");
            assert!(face.ascent_pt(11.0) > 0.0, "{id:?}");
            assert!(face.width_pt("Hello", 11.0) > 0.0, "{id:?}");
            for text in ["Hello", "研究", "متن", "\u{F0B7}"] {
                assert_eq!(
                    face.glyphs(text).len(),
                    text.chars().count(),
                    "{id:?}: {text}"
                );
                assert_eq!(
                    face.glyph_texts(text, false).len(),
                    text.chars().count(),
                    "{id:?}: {text}"
                );
            }
        }
        // A document's own face still answers under its own name.
        let mut fonts = Fonts::new();
        fonts.insert_embedded("Memory", false, false, FaceId::MonoRegular.bytes());
        assert_eq!(
            fonts.get(fonts.resolve("Memory", false, false)).pdf_name(),
            "LiberationMono"
        );
    });
}

#[test]
fn the_injected_catalogue_reaches_every_slot_a_document_asks_for() {
    font::with_slot_loader(
        |id| (id == FaceId::CarlitoRegular).then(|| Face::bundled(id)),
        || {
            let fonts = Fonts::new();
            assert_eq!(fonts.get(FaceId::CarlitoRegular).pdf_name(), "Carlito");
            assert!(fonts.get(FaceId::CarlitoBold).is_absent());
            // An unknown family ends in the Cambria slot, which is empty.
            assert!(
                fonts
                    .get(fonts.resolve("No Such Family", true, true))
                    .is_absent()
            );
        },
    );
}

#[test]
fn an_injected_catalogue_ends_with_its_scope() {
    font::with_slot_loader(
        |_| None,
        || {
            assert!(font::catalogue_face(FaceId::SansRegular).is_none());
        },
    );
    // A test build carries the embedded programs, so the process's own
    // catalogue serves the slot again.
    assert!(font::catalogue_face(FaceId::SansRegular).is_some());
}

#[test]
fn the_catalogue_remembers_what_its_loader_answered() {
    let catalogue = font::Catalogue::new(counting_loader);
    for _ in 0..3 {
        assert!(catalogue.get(FaceId::MonoBold).is_some());
        assert!(catalogue.get(FaceId::MonoItalic).is_none());
    }
    // Once per slot, answer or absence alike: the sources are read once.
    assert_eq!(ASKED.with(|asked| asked.get()), 2);
}

thread_local! {
    static ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// A loader that counts its asks and fills one slot.
fn counting_loader(id: FaceId) -> Option<Face<'static>> {
    ASKED.with(|asked| asked.set(asked.get() + 1));
    (id == FaceId::MonoBold).then(|| Face::bundled(id))
}

#[test]
fn the_embedded_programs_are_a_feature_and_a_test_fixture() {
    // A test build carries the statics as the fixtures the unit tests
    // measure, with or without the feature: a TrueType file's header.
    assert!(
        FaceId::CarlitoRegular
            .bytes()
            .starts_with(&[0x00, 0x01, 0x00, 0x00])
    );
    assert_eq!(font::EMBEDDED_FONTS, cfg!(feature = "embedded-fonts"));
}
