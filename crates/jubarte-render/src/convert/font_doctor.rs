// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! What a render on this machine can draw with (#196): `jubarte doctor`'s
//! report. The 16 embedded font programs are a build feature
//! (`embedded-fonts`, [`super::EMBEDDED_FONTS`]); a build without them
//! takes its faces from the machine, and refuses a document whose family
//! is neither installed nor covered by an open substitute
//! (`FONT_UNAVAILABLE`). The report says which it is, where a render
//! looks, and which of the four open substitute families it found. Missing
//! script fallback glyphs instead paint .notdef blanks; see the script list.

use serde::Serialize;
use std::fmt::Write as _;
use std::path::PathBuf;

use super::EMBEDDED_FONTS;
use super::font::{self, FaceId};

/// One of the four styles a family is asked in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FontStyle {
    /// The upright face of normal weight.
    Regular,
    /// The upright face of bold weight.
    Bold,
    /// The slanted face of normal weight.
    Italic,
    /// The slanted face of bold weight.
    BoldItalic,
}

impl FontStyle {
    /// Every style, in the order reports list them.
    const ALL: [Self; 4] = [Self::Regular, Self::Bold, Self::Italic, Self::BoldItalic];

    /// `regular`, `bold`, `italic` or `bold-italic`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Regular => "regular",
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::BoldItalic => "bold-italic",
        }
    }

    /// The style's (bold, italic).
    const fn flags(self) -> (bool, bool) {
        match self {
            Self::Regular => (false, false),
            Self::Bold => (true, false),
            Self::Italic => (false, true),
            Self::BoldItalic => (true, true),
        }
    }
}

/// One open substitute family, and where each of its styles comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SubstituteFamily {
    /// The family (`Carlito`, `Liberation Sans`, ...).
    pub family: String,
    /// The Word families whose catalogue slots stand in for it: a
    /// document in one of them draws in this family when its own is
    /// neither embedded nor installed.
    pub stands_for: Vec<String>,
    /// The styles the embedded programs provide.
    pub embedded: Vec<FontStyle>,
    /// Installed styles accepted by the renderer's face constructor.
    pub host: Vec<FontStyle>,
    /// The styles no source provides.
    pub missing: Vec<FontStyle>,
}

/// An installed script-fallback candidate (never one of the bundled programs).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScriptFamily {
    /// Candidate family name.
    pub family: String,
    /// Installed styles in regular, bold, italic, bold-italic order.
    pub host: Vec<FontStyle>,
}

/// `jubarte doctor`'s report: what a render on this machine can draw with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FontDoctor {
    /// Version of this JSON report contract.
    pub schema_version: u32,
    /// Whether this build carries the 16 embedded font programs.
    pub embedded: bool,
    /// The folders a render searches for an installed face, in order.
    /// Serialized lossily: a Unix folder name need not be UTF-8.
    #[serde(serialize_with = "lossy_paths")]
    pub search_directories: Vec<PathBuf>,
    /// The four open substitute families.
    pub families: Vec<SubstituteFamily>,
    /// Known CJK, Thaana, Thai and Devanagari fallback candidates.
    pub script_families: Vec<ScriptFamily>,
    /// The substitute families with a style no source provides.
    pub missing: Vec<String>,
}

/// The report for this build on this machine.
#[must_use]
pub fn font_doctor() -> FontDoctor {
    font_doctor_with(
        EMBEDDED_FONTS,
        font::search_directories(),
        &font::installed_family_faces,
    )
}

/// The open substitute families, in the order every report lists them.
const SUBSTITUTES: [&str; 4] = [
    "Carlito",
    "Liberation Sans",
    "Liberation Serif",
    "Liberation Mono",
];

/// Candidates used by add_cjk_fallbacks, add_thaana_fallback and the
/// Thai/Devanagari add_script_fallback calls. Order is part of the report.
const SCRIPT_FAMILIES: [&str; 13] = [
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Batang",
    "MS Gothic",
    "MS Mincho",
    "MV Boli",
    "Noto Sans Thaana",
    "Leelawadee UI",
    "Thonburi",
    "Mangal",
    "Kohinoor Devanagari",
    "Devanagari MT",
];

/// Paths as strings, invalid UTF-8 replaced by U+FFFD.
fn lossy_paths<S: serde::Serializer>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(paths.iter().map(|path| path.to_string_lossy()))
}

/// [`font_doctor`] over given sources.
fn font_doctor_with(
    embedded: bool,
    search_directories: Vec<PathBuf>,
    host_faces: &impl Fn(&str) -> Vec<((bool, bool), Vec<u8>)>,
) -> FontDoctor {
    let families: Vec<SubstituteFamily> = SUBSTITUTES
        .iter()
        .map(|substitute| {
            // Each Word family once, in the catalogue's order.
            let mut stands_for: Vec<&str> = Vec::new();
            for id in FaceId::all() {
                if font::open_substitute(id) == *substitute
                    && !stands_for.contains(&id.logical_family())
                {
                    stands_for.push(id.logical_family());
                }
            }
            let installed: Vec<(bool, bool)> = host_faces(substitute)
                .into_iter()
                .filter(|(_, bytes)| font::face_from_program(FaceId::SansRegular, bytes).is_some())
                .map(|(style, _)| style)
                .collect();
            // The build's programs answer first; the machine's faces are
            // listed all the same, as what a slim build on it would find.
            let (mut own, mut host, mut missing) = (Vec::new(), Vec::new(), Vec::new());
            for style in FontStyle::ALL {
                if installed.contains(&style.flags()) {
                    host.push(style);
                }
                if embedded {
                    own.push(style);
                } else if !installed.contains(&style.flags()) {
                    missing.push(style);
                }
            }
            SubstituteFamily {
                family: (*substitute).to_string(),
                stands_for: stands_for.into_iter().map(str::to_string).collect(),
                embedded: own,
                host,
                missing,
            }
        })
        .collect();
    let missing = families
        .iter()
        .filter(|family| !family.missing.is_empty())
        .map(|family| family.family.clone())
        .collect();
    let script_families = SCRIPT_FAMILIES
        .iter()
        .map(|name| {
            let installed: Vec<_> = host_faces(name)
                .into_iter()
                .filter(|(_, bytes)| font::face_from_program(FaceId::SansRegular, bytes).is_some())
                .collect();
            ScriptFamily {
                family: (*name).to_string(),
                host: FontStyle::ALL
                    .into_iter()
                    .filter(|style| installed.iter().any(|(flags, _)| *flags == style.flags()))
                    .collect(),
            }
        })
        .collect();
    FontDoctor {
        script_families,
        schema_version: 1,
        embedded,
        search_directories,
        families,
        missing,
    }
}

/// The report as `jubarte doctor` prints it without `--json`: the build's
/// embedded programs, the search folders, one line per substitute family
/// (where each style comes from), the families with a style missing and,
/// when one is, what that means for a document.
#[must_use]
pub fn font_doctor_text(report: &FontDoctor) -> String {
    let mut out = String::new();
    if report.embedded {
        out.push_str("embedded fonts: yes\n");
    } else {
        out.push_str("embedded fonts: no (this build draws with the faces of this machine)\n");
    }
    out.push_str(
        "Scope: four open substitute families; not a document-specific availability check.\n",
    );
    if !report.search_directories.is_empty() {
        out.push_str("search folders:\n");
        for dir in &report.search_directories {
            let _ = writeln!(out, "  {}", dir.display());
        }
    }
    let styles = |styles: &[FontStyle]| {
        styles
            .iter()
            .map(|style| style.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    for family in &report.families {
        let mut sources = Vec::new();
        if !family.embedded.is_empty() {
            sources.push(format!("embedded {}", styles(&family.embedded)));
        }
        if !family.host.is_empty() {
            sources.push(format!("host {}", styles(&family.host)));
        }
        if !family.missing.is_empty() {
            sources.push(format!("missing {}", styles(&family.missing)));
        }
        let _ = writeln!(
            out,
            "{}: {} (stands in for {})",
            family.family,
            sources.join("; "),
            family.stands_for.join(", ")
        );
    }
    out.push_str("Script fallback faces (host):\n");
    for family in &report.script_families {
        if family.host.is_empty() {
            let _ = writeln!(out, "  {}: missing", family.family);
        } else {
            let _ = writeln!(out, "  {}: host {}", family.family, styles(&family.host));
        }
    }
    out.push_str("CJK/Thai/Devanagari/Thaana without a covering face paint .notdef blanks; script fallback absence does not trigger FONT_UNAVAILABLE.\n");
    if report.missing.is_empty() {
        out.push_str("missing: none\n");
    } else {
        let _ = writeln!(out, "missing: {}", report.missing.join(", "));
        out.push_str(
            "A document whose family is installed draws in it; a missing substitute refuses a \
             document in a family it stands in for (FONT_UNAVAILABLE). Put the family's fonts in \
             a search folder.\n",
        );
    }
    out
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod tests {
    use super::*;

    const ALL: [FontStyle; 4] = FontStyle::ALL;

    /// An in-memory machine catalogue using the renderer's font fixtures.
    fn host(families: &[(&str, &[(bool, bool)])]) -> impl Fn(&str) -> Vec<((bool, bool), Vec<u8>)> {
        let families: Vec<(String, Vec<(bool, bool)>)> = families
            .iter()
            .map(|(family, styles)| (family.to_string(), styles.to_vec()))
            .collect();
        move |family: &str| {
            families
                .iter()
                .filter(|(name, _)| name == family)
                .flat_map(|(_, styles)| {
                    styles.iter().map(|style| {
                        let id = match *style {
                            (false, false) => FaceId::CarlitoRegular,
                            (true, false) => FaceId::CarlitoBold,
                            (false, true) => FaceId::CarlitoItalic,
                            (true, true) => FaceId::CarlitoBoldItalic,
                        };
                        (*style, id.bytes().to_vec())
                    })
                })
                .collect()
        }
    }

    fn family<'a>(report: &'a FontDoctor, name: &str) -> &'a SubstituteFamily {
        report
            .families
            .iter()
            .find(|family| family.family == name)
            .unwrap_or_else(|| panic!("{name}: {:?}", report.families))
    }

    #[test]
    fn the_report_lists_the_four_substitute_families_in_a_fixed_order() {
        let report = font_doctor_with(true, Vec::new(), &host(&[]));
        let names: Vec<&str> = report.families.iter().map(|f| f.family.as_str()).collect();
        assert_eq!(
            names,
            [
                "Carlito",
                "Liberation Sans",
                "Liberation Serif",
                "Liberation Mono"
            ]
        );
        assert_eq!(
            family(&report, "Carlito").stands_for,
            ["Calibri", "Aptos", "Aptos Display", "Calibri Light"]
        );
        assert_eq!(
            family(&report, "Liberation Sans").stands_for,
            ["Arial", "Verdana", "Symbol"]
        );
        assert_eq!(
            family(&report, "Liberation Serif").stands_for,
            ["Times New Roman", "Cambria", "Georgia", "Book Antiqua"]
        );
        assert_eq!(
            family(&report, "Liberation Mono").stands_for,
            ["Courier New", "Consolas"]
        );
        // Every catalogue slot stands behind one of them, once.
        let covered: usize = report.families.iter().map(|f| f.stands_for.len()).sum();
        let distinct: Vec<&String> = report
            .families
            .iter()
            .flat_map(|f| f.stands_for.iter())
            .collect();
        assert_eq!(covered, distinct.len());
        for id in FaceId::all() {
            let name = id.logical_family();
            let family = report
                .families
                .iter()
                .find(|family| family.family == font::open_substitute(id))
                .unwrap_or_else(|| panic!("{name}"));
            assert!(
                family.stands_for.iter().any(|stood| stood == name),
                "{name} is not listed behind {}",
                family.family
            );
        }
    }

    #[test]
    fn a_build_with_the_embedded_programs_misses_nothing() {
        let report = font_doctor_with(true, Vec::new(), &host(&[]));
        assert!(report.embedded);
        assert!(report.missing.is_empty(), "{:?}", report.missing);
        for family in &report.families {
            assert_eq!(family.embedded, ALL, "{}", family.family);
            assert!(family.host.is_empty(), "{}", family.family);
            assert!(family.missing.is_empty(), "{}", family.family);
        }
    }

    #[test]
    fn a_slim_build_on_a_machine_without_the_faces_misses_every_family() {
        let report = font_doctor_with(false, Vec::new(), &host(&[]));
        assert!(!report.embedded);
        assert_eq!(
            report.missing,
            [
                "Carlito",
                "Liberation Sans",
                "Liberation Serif",
                "Liberation Mono"
            ]
        );
        for family in &report.families {
            assert!(family.embedded.is_empty(), "{}", family.family);
            assert!(family.host.is_empty(), "{}", family.family);
            assert_eq!(family.missing, ALL, "{}", family.family);
        }
    }

    #[test]
    fn a_slim_build_reports_what_the_machine_has_style_by_style() {
        let report = font_doctor_with(
            false,
            Vec::new(),
            &host(&[
                ("Carlito", &[(false, false), (true, false)]),
                (
                    "Liberation Mono",
                    &[(false, false), (false, true), (true, false), (true, true)],
                ),
                // Not a substitute family: a report does not count it.
                (
                    "Calibri",
                    &[(false, false), (true, false), (false, true), (true, true)],
                ),
            ]),
        );
        let carlito = family(&report, "Carlito");
        assert_eq!(carlito.host, [FontStyle::Regular, FontStyle::Bold]);
        assert_eq!(carlito.missing, [FontStyle::Italic, FontStyle::BoldItalic]);
        assert_eq!(family(&report, "Liberation Mono").host, ALL);
        assert!(family(&report, "Liberation Mono").missing.is_empty());
        assert_eq!(
            report.missing,
            ["Carlito", "Liberation Sans", "Liberation Serif"]
        );
    }

    #[test]
    fn the_embedded_programs_come_first_and_the_host_fills_no_gap() {
        // A style both provide is the build's: a machine's file never
        // replaces an embedded program, so the report does not list it
        // as found for its own sake.
        let report = font_doctor_with(true, Vec::new(), &host(&[("Carlito", &[(false, false)])]));
        let carlito = family(&report, "Carlito");
        assert_eq!(carlito.embedded, ALL);
        assert_eq!(carlito.host, [FontStyle::Regular]);
        assert!(carlito.missing.is_empty());
    }

    #[test]
    fn the_report_names_the_search_folders_in_order() {
        let dirs = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let report = font_doctor_with(true, dirs.clone(), &host(&[]));
        assert_eq!(report.search_directories, dirs);
    }

    #[test]
    fn doctor_rejects_unloadable_host_faces_including_script_candidates() {
        let faces = |name: &str| match name {
            "Carlito" => vec![
                ((false, false), vec![0, 1, 2]),
                ((true, false), FaceId::CarlitoBold.bytes().to_vec()),
                ((false, true), FaceId::CarlitoItalic.bytes()[..16].to_vec()),
            ],
            "Mangal" => vec![((false, false), vec![0, 1, 2])],
            _ => vec![],
        };
        let report = font_doctor_with(false, Vec::new(), &faces);
        let carlito = family(&report, "Carlito");
        assert_eq!(
            carlito.host,
            [FontStyle::Bold],
            "only a face the renderer can construct is available"
        );
        assert_eq!(
            carlito.missing,
            [FontStyle::Regular, FontStyle::Italic, FontStyle::BoldItalic]
        );
        assert!(
            report
                .script_families
                .iter()
                .find(|f| f.family == "Mangal")
                .unwrap()
                .host
                .is_empty()
        );
    }

    #[test]
    fn doctor_lists_script_faces_and_explains_missing_glyph_blanks() {
        let report = font_doctor_with(
            false,
            Vec::new(),
            &host(&[
                ("Mangal", &[(true, false), (false, false)]),
                ("MV Boli", &[(false, false)]),
            ]),
        );
        let json = serde_json::to_value(&report).unwrap();
        let scripts = json["script_families"]
            .as_array()
            .expect("script families reported");
        let names: Vec<_> = scripts
            .iter()
            .map(|f| f["family"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "Microsoft YaHei",
                "Yu Gothic",
                "Malgun Gothic",
                "Batang",
                "MS Gothic",
                "MS Mincho",
                "MV Boli",
                "Noto Sans Thaana",
                "Leelawadee UI",
                "Thonburi",
                "Mangal",
                "Kohinoor Devanagari",
                "Devanagari MT"
            ]
        );
        assert_eq!(scripts[10]["host"], serde_json::json!(["regular", "bold"]));
        assert_eq!(scripts[0]["host"], serde_json::json!([]));
        let text = font_doctor_text(&report);
        assert!(text.contains("Mangal: host regular, bold"));
        assert!(text.contains("Microsoft YaHei: missing"));
        assert!(text.contains("CJK/Thai/Devanagari/Thaana"));
        assert!(text.contains(".notdef blanks"));
        assert!(text.contains("does not trigger FONT_UNAVAILABLE"));
    }

    // Review of #288 (CodeAnt): a folder whose name is not UTF-8 (a Unix
    // JUBARTE_FONT_DIR can be any bytes) still serializes, lossily.
    #[cfg(unix)]
    #[test]
    fn a_non_utf8_folder_still_serializes() {
        use std::os::unix::ffi::OsStrExt;
        let odd = PathBuf::from(std::ffi::OsStr::from_bytes(b"/fonts/\xFF"));
        let report = font_doctor_with(false, vec![odd], &host(&[]));
        let json: serde_json::Value = serde_json::to_value(&report).expect("serializes");
        assert_eq!(
            json["search_directories"],
            serde_json::json!(["/fonts/\u{FFFD}"])
        );
    }

    #[test]
    fn the_json_names_what_the_text_says() {
        let report = font_doctor_with(
            false,
            vec![PathBuf::from("/fonts")],
            &host(&[("Carlito", &[(false, false), (true, false)])]),
        );
        let json: serde_json::Value = serde_json::to_value(&report).expect("serializes");
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["embedded"], false);
        assert_eq!(json["search_directories"], serde_json::json!(["/fonts"]));
        assert_eq!(
            json["families"][0],
            serde_json::json!({
                "family": "Carlito",
                "stands_for": ["Calibri", "Aptos", "Aptos Display", "Calibri Light"],
                "embedded": [],
                "host": ["regular", "bold"],
                "missing": ["italic", "bold-italic"],
            })
        );
        assert_eq!(json["families"].as_array().expect("array").len(), 4);
        assert_eq!(
            json["missing"],
            serde_json::json!([
                "Carlito",
                "Liberation Sans",
                "Liberation Serif",
                "Liberation Mono"
            ])
        );
    }

    #[test]
    fn the_text_says_whether_the_build_embeds_and_what_is_missing() {
        let slim = font_doctor_with(
            false,
            vec![PathBuf::from("/fonts")],
            &host(&[("Carlito", &[(false, false), (true, false)])]),
        );
        let text = font_doctor_text(&slim);
        assert!(text.contains("four open substitute families"));
        assert!(text.contains("not a document-specific availability check"));
        assert!(
            text.lines()
                .any(|line| line.starts_with("embedded fonts: no")),
            "{text}"
        );
        assert!(text.contains("\n  /fonts\n"), "{text}");
        assert!(
            text.lines().any(|line| line
                == "Carlito: host regular, bold; missing italic, bold-italic (stands in for Calibri, Aptos, Aptos Display, Calibri Light)"),
            "{text}"
        );
        assert!(
            text.lines().any(|line| line
                == "missing: Carlito, Liberation Sans, Liberation Serif, Liberation Mono"),
            "{text}"
        );
        let full = font_doctor_with(true, Vec::new(), &host(&[]));
        let text = font_doctor_text(&full);
        assert!(
            text.lines()
                .any(|line| line.starts_with("embedded fonts: yes")),
            "{text}"
        );
        assert!(
            text.lines().any(
                |line| line.starts_with("Carlito: embedded regular, bold, italic, bold-italic")
            ),
            "{text}"
        );
        assert!(text.lines().any(|line| line == "missing: none"), "{text}");
        assert!(!text.contains("search folders"), "{text}");
    }

    #[test]
    fn this_builds_report_matches_its_feature() {
        let report = font_doctor();
        assert_eq!(report.embedded, EMBEDDED_FONTS);
        assert_eq!(report.embedded, cfg!(feature = "embedded-fonts"));
        assert_eq!(report.families.len(), 4);
        // Whatever the machine has, the build's own programs answer.
        if EMBEDDED_FONTS {
            assert!(report.missing.is_empty());
        }
        // A test build carries the user folder unless the scope leaves
        // it out; the system ones depend on the variable.
        assert_eq!(
            report.search_directories,
            font::search_directories(),
            "the report lists what the search lists"
        );
    }
}
