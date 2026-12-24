// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! `jubarte doctor` says what this build can draw with, and with no font
//! at all `jubarte convert` exits non-zero with `FONT_UNAVAILABLE`, writes
//! no PDF and never panics (#196).
//!
//! Each test runs the binary with the machine's fonts out of reach
//! (`JUBARTE_SYSTEM_FONTS=off`) and a font folder of its own, and asks
//! `doctor --json` whether the build embeds the 17 programs: the same
//! test states what a default build and a slim one (`--no-default-features
//! --features cli`) must each do, on any machine.

use crate::common;

use common::docx::{docx, para};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_jubarte");
const SUBSTITUTES: [&str; 4] = [
    "Carlito",
    "Liberation Sans",
    "Liberation Serif",
    "Liberation Mono",
];
const STYLES: [&str; 4] = ["regular", "bold", "italic", "bold-italic"];

/// `jubarte` with no font from this machine: the system, Word and
/// cloud-font folders off, `fonts` as the one font folder, and no font
/// index on disk.
fn hermetic(fonts: &Path) -> Command {
    let mut command = Command::new(BIN);
    command
        .env("JUBARTE_SYSTEM_FONTS", "off")
        .env("JUBARTE_FONT_DIR", fonts)
        .env("JUBARTE_FONT_INDEX", "off");
    command
}

/// The 17 programs of the repository, staged as a machine's fonts: the
/// four substitute families in four styles each, and Jubarte Math (#387).
fn staged_fonts(fonts: &Path) -> Vec<PathBuf> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/jubarte-render/assets/fonts");
    std::fs::create_dir_all(fonts).unwrap();
    let mut staged = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&source)
        .unwrap_or_else(|e| panic!("read {}: {e}", source.display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ttf"))
        .collect();
    names.sort();
    for path in names {
        let to = fonts.join(path.file_name().expect("file name"));
        std::fs::copy(&path, &to).unwrap();
        staged.push(to);
    }
    staged
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn doctor(fonts: &Path) -> Value {
    let out = hermetic(fonts).args(["doctor", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {:?}", out.stdout))
}

fn styles<'a>(family: &'a Value, source: &str) -> Vec<&'a str> {
    family[source]
        .as_array()
        .unwrap_or_else(|| panic!("{family}"))
        .iter()
        .map(|style| style.as_str().expect("a style name"))
        .collect()
}

#[test]
fn doctor_json_names_the_build_the_search_folder_and_what_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    std::fs::create_dir(&fonts).unwrap();
    let report = doctor(&fonts);
    assert_eq!(report["schema_version"], 1, "{report}");
    let embedded = cfg!(feature = "embedded-fonts");
    assert_eq!(report["embedded"], embedded, "{report}");
    // The machine's folders are out of reach: jubarte's own is the one.
    assert_eq!(
        report["search_directories"],
        json!([fonts.to_string_lossy()]),
        "{report}"
    );
    let families = report["families"].as_array().expect("families");
    let listed: Vec<&str> = families
        .iter()
        .map(|family| family["family"].as_str().unwrap())
        .collect();
    assert_eq!(listed, SUBSTITUTES, "{report}");
    for family in families {
        assert!(
            !family["stands_for"].as_array().unwrap().is_empty(),
            "{family}"
        );
        let mut covered: Vec<&str> = styles(family, "embedded");
        covered.extend(styles(family, "host"));
        covered.extend(styles(family, "missing"));
        covered.sort();
        let mut every = STYLES;
        every.sort();
        assert_eq!(covered, every, "{family}: each style has one source");
        if embedded {
            assert_eq!(styles(family, "embedded"), STYLES, "{family}");
            assert!(styles(family, "missing").is_empty(), "{family}");
        } else {
            assert!(styles(family, "embedded").is_empty(), "{family}");
            assert!(styles(family, "host").is_empty(), "{family}");
            assert_eq!(styles(family, "missing"), STYLES, "{family}");
        }
    }
    let missing: Vec<&str> = report["missing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|family| family.as_str().unwrap())
        .collect();
    if embedded {
        assert_eq!(missing, Vec::<&str>::new(), "{report}");
    } else {
        assert_eq!(missing, SUBSTITUTES, "{report}");
    }
}

#[test]
fn doctor_text_says_the_same_without_json() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    std::fs::create_dir(&fonts).unwrap();
    let out = hermetic(&fonts).arg("doctor").output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = String::from_utf8(out.stdout).unwrap();
    let first = format!(
        "embedded fonts: {}",
        if cfg!(feature = "embedded-fonts") {
            "yes"
        } else {
            "no"
        }
    );
    assert!(text.starts_with(&first), "{text}");
    assert!(
        text.contains(&format!("search folders:\n  {}\n", fonts.display())),
        "{text}"
    );
    for family in SUBSTITUTES {
        assert!(text.contains(&format!("{family}: ")), "{family}: {text}");
        assert!(text.contains("stands in for"), "{text}");
    }
    if cfg!(feature = "embedded-fonts") {
        assert!(text.contains("missing: none"), "{text}");
        for family in SUBSTITUTES {
            assert!(text.contains(&format!("{family}: embedded")), "{text}");
        }
    } else {
        assert!(
            text.contains(&format!("missing: {}", SUBSTITUTES.join(", "))),
            "{text}"
        );
        for family in SUBSTITUTES {
            assert!(text.contains(&format!("{family}: missing")), "{text}");
        }
        assert!(
            text.contains("A document whose family is installed draws in it"),
            "{text}"
        );
    }
    assert!(text.ends_with('\n'), "{text}");
}

#[test]
fn with_no_font_at_all_convert_exits_nonzero_with_font_unavailable_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    std::fs::create_dir(&fonts).unwrap();
    let input = dir.path().join("in.docx");
    std::fs::write(&input, docx(&para("A line this build has no face for."))).unwrap();
    let (pdf, report, font_report) = (
        dir.path().join("out.pdf"),
        dir.path().join("out-report.json"),
        dir.path().join("out-fonts.json"),
    );
    let embedded = doctor(&fonts)["embedded"] == true;
    let out = hermetic(&fonts)
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(&pdf)
        .arg("--report")
        .arg(&report)
        .arg("--font-report")
        .arg(&font_report)
        .output()
        .unwrap();
    let stderr = stderr(&out);
    if embedded {
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert!(pdf.is_file(), "the embedded faces draw it");
        return;
    }
    // The exit is a status, not a signal: nothing panicked.
    assert!(
        out.status.code().is_some_and(|code| code != 0),
        "a non-zero status, not {:?}: {stderr}",
        out.status
    );
    assert!(stderr.contains("FONT_UNAVAILABLE"), "{stderr}");
    assert!(stderr.contains("convert failed"), "{stderr}");
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    for (path, what) in [
        (&pdf, "PDF"),
        (&report, "report"),
        (&font_report, "font report"),
    ] {
        assert!(!path.exists(), "the {what} was published without a face");
    }
}

#[test]
fn a_slim_build_draws_with_the_faces_of_jubartes_own_font_folder() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    let staged = staged_fonts(&fonts);
    assert_eq!(staged.len(), 17, "the repository's 17 programs");
    let report = doctor(&fonts);
    assert_eq!(report["missing"], json!([]), "{report}");
    for family in report["families"].as_array().unwrap() {
        // The folder's 16 substitute faces are found, embedded or not.
        assert_eq!(styles(family, "host"), STYLES, "{family}");
        assert!(styles(family, "missing").is_empty(), "{family}");
    }

    let input = dir.path().join("in.docx");
    let run = |family: &str, style: &str, text: &str| {
        format!(
            r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="{family}" w:hAnsi="{family}" w:cs="{family}"/>{style}</w:rPr><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    std::fs::write(
        &input,
        docx(&format!(
            "{}{}",
            run("Calibri", "", "Calibri body text."),
            run("Arial", "<w:b/><w:i/>", "Arial bold italic")
        )),
    )
    .unwrap();
    let pdf = dir.path().join("out.pdf");
    let out = hermetic(&fonts)
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(&pdf)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // The folder's faces are the ones embedded: the same PDF, whatever
    // this build carries.
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Carlito"), "Carlito draws the Calibri run");
    assert!(
        text.contains("/LiberationSans"),
        "Liberation Sans draws the Arial run"
    );
    let font_report = dir.path().join("fonts.json");
    let out = hermetic(&fonts)
        .arg("convert")
        .arg(&input)
        .arg("-o")
        .arg(dir.path().join("again.pdf"))
        .arg("--font-report")
        .arg(&font_report)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report: Value =
        serde_json::from_str(&std::fs::read_to_string(&font_report).unwrap()).unwrap();
    let physical: Vec<&str> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["physical"].as_str().unwrap())
        .collect();
    assert!(physical.contains(&"Carlito"), "{report}");
    assert!(physical.contains(&"LiberationSans-BoldItalic"), "{report}");
}

#[cfg(feature = "cli")]
#[test]
fn doctor_takes_json_and_nothing_else() {
    let result: Value = serde_json::from_str(&jubarte::cli::parse_json(
        &["doctor".to_string(), "--json".to_string()],
        "jubarte",
        &[],
    ))
    .unwrap();
    assert_eq!(result["command"], "doctor", "{result}");
    assert!(result.to_string().contains("\"json\":true"), "{result}");
    let plain: Value = serde_json::from_str(&jubarte::cli::parse_json(
        &["doctor".to_string()],
        "jubarte",
        &[],
    ))
    .unwrap();
    assert_eq!(plain["command"], "doctor", "{plain}");
    let refused: Value = serde_json::from_str(&jubarte::cli::parse_json(
        &[
            "doctor".to_string(),
            "--json".to_string(),
            "extra".to_string(),
        ],
        "jubarte",
        &[],
    ))
    .unwrap();
    assert_eq!(refused["exit_code"], 2, "{refused}");
    // A host without the task says so in one usage error.
    let host: Value = serde_json::from_str(&jubarte::cli::parse_json(
        &["doctor".to_string()],
        "jubarte-python",
        &["convert".to_string()],
    ))
    .unwrap();
    assert_eq!(host["exit_code"], 2, "{host}");
    assert!(
        host["text"]
            .as_str()
            .unwrap()
            .contains("this jubarte-python has no doctor task"),
        "{host}"
    );
}
