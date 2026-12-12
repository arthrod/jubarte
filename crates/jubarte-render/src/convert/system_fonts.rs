// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! The machine's own fonts: where they are looked for, and what a font
//! program says about itself (#439).
//!
//! The npm/WASM build reads the machine's font folders itself (Node) or
//! asks the browser for them (Local Font Access). The folders and the
//! per-family preference are the native build's own, so both read the
//! same places: this module is that policy, exported as data, and the
//! JavaScript side only reads the files.

use std::path::PathBuf;

use super::font;

/// Where the machine's own faces are looked for, and what a catalogue
/// slot answers to (#439).
///
/// The folders are the native build's own, in the native build's order:
/// a family a slot answers to is looked for under the file names Word
/// gives it, in the folders the slot prefers, and every other family is
/// looked for by its own name in the machine's folders.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontSearchPolicy {
    /// The machine's own folders, in order.
    pub dirs: Vec<PathBuf>,
    /// The roots to walk, where the machine's folders are nested (Linux
    /// keeps its faces in folders under the roots).
    pub dir_roots: Vec<PathBuf>,
    /// How deep the walk of the roots goes.
    pub dir_depth: u32,
    /// How many folders the walk of the roots takes at most.
    pub dir_limit: u32,
    /// jubarte's own font folder: the one the scope searches whatever
    /// the machine's own folders are left out.
    pub user_dir: Option<PathBuf>,
    /// The Word family name the catalogue slot answers for: the family
    /// the document names is laid out with this slot's program.
    pub slot_family: Option<String>,
    /// The catalogue slot's own program paints this family: the file
    /// names the slot answers to are the ones to look for.
    pub catalogue: bool,
    /// The family a face found for this family is registered under: the
    /// catalogue slot's family when the slot paints it, else the family
    /// itself.
    pub register_as: String,
    /// The folders a catalogue slot's own file names are looked for in,
    /// in order. Empty when the family is not a catalogue slot.
    pub slot_dirs: Vec<PathBuf>,
    /// The file names the slot answers to, by style: regular, bold,
    /// italic and bold italic. Empty when the family is not a slot.
    pub slot_files: [Vec<String>; 4],
    /// The PostScript names the slot's own program carries, with the
    /// style each is: Word's cloud cache holds the program under a
    /// numeric name.
    pub slot_postscripts: Vec<(String, bool, bool)>,
    /// The folder Word's cloud-font cache files that program in.
    pub slot_cloud_dir: Option<PathBuf>,
    /// The folders an East Asian family is looked for in.
    pub cjk_dirs: Vec<PathBuf>,
    /// The file stems an East Asian family answers to, in order.
    pub cjk_stems: Vec<String>,
    /// Word's cloud-font cache: each family has a folder of its own.
    pub cloud_root: Option<PathBuf>,
}

/// What the wasm build cannot read for itself (#439): the home folder
/// and the folders the machine keeps its fonts in.
///
/// The wasm build has no environment of its own: the caller reads it and
/// hands it over, and the folders are the native build's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontEnvironment {
    /// The user's home folder.
    pub home: Option<String>,
    /// The platform the build runs on: "darwin", "win32" or "linux".
    pub platform: Option<String>,
    /// @code{JUBARTE_FONT_DIR}: jubarte's own font folder.
    pub font_dir: Option<String>,
    /// @code{%APPDATA%}, on Windows.
    pub app_data: Option<String>,
    /// @code{%LOCALAPPDATA%}, on Windows.
    pub local_app_data: Option<String>,
    /// @code{%WINDIR%}, on Windows.
    pub windows_dir: Option<String>,
    /// @code{%SystemRoot%}, on Windows.
    pub system_root: Option<String>,
    /// @code{$XDG_DATA_HOME}, on Linux.
    pub xdg_data_home: Option<String>,
}

/// The folders and the file names the native build looks for a family's
/// face in, on this OS.
///
/// @param system false leaves the machine's own folders out, as
/// @code{JUBARTE_SYSTEM_FONTS=off} does in the native build.
pub fn font_search_policy(family: &str, system: bool, env: &FontEnvironment) -> FontSearchPolicy {
    let mut policy = FontSearchPolicy::default();
    let platform = env.platform.as_deref().unwrap_or("darwin");
    fn os(value: &Option<String>) -> Option<&std::ffi::OsStr> {
        value.as_deref().map(std::ffi::OsStr::new)
    }
    if system {
        match platform {
            "win32" => {
                policy.dirs = font::windows_font_dirs_from_values(
                    os(&env.windows_dir),
                    os(&env.system_root),
                    os(&env.local_app_data),
                );
            }
            "linux" => {
                policy.dir_roots =
                    font::linux_font_roots_from(os(&env.home), os(&env.xdg_data_home));
            }
            _ => policy.dirs = font::macos_font_dirs(),
        }
        policy.cloud_root = font::cloud_font_root_from(os(&env.home));
    }
    policy.dir_depth = u32::try_from(font::FONT_DIR_MAX_DEPTH).unwrap_or(8);
    policy.dir_limit = u32::try_from(font::FONT_DIR_MAX_DIRS).unwrap_or(4096);
    policy.user_dir = font::user_font_dir_from(
        os(&env.font_dir),
        Some(platform),
        os(&env.home),
        os(&env.app_data),
        os(&env.xdg_data_home),
    );
    // The East Asian families live in Word's own folders, and in
    // Windows' own.
    if system {
        policy.cjk_dirs = match platform {
            "win32" => font::windows_font_dirs_from_values(
                os(&env.windows_dir),
                os(&env.system_root),
                os(&env.local_app_data),
            ),
            "linux" => Vec::new(),
            _ => font::macos_cjk_dirs(),
        };
    }
    policy.cjk_dirs.extend(policy.user_dir.clone());
    // The catalogue slot the family names, and the file names each of
    // its styles answers to.
    let key = font::slot_key(family);
    let slots = [
        font::slot_for_family(&key, false, false),
        font::slot_for_family(&key, true, false),
        font::slot_for_family(&key, false, true),
        font::slot_for_family(&key, true, true),
    ];
    // The slot that paints the family is the one the native build draws
    // it with: the slot whose own program carries the family's name.
    policy.catalogue = font::slot_paints_family(family);
    policy.register_as = family.to_string();
    if let Some(first) = slots[0].or(slots[1]).or(slots[2]).or(slots[3]) {
        policy.slot_family = Some(first.logical_family().to_string());
        if policy.catalogue {
            policy.register_as = first.logical_family().to_string();
        }
        policy.slot_dirs = font::slot_dirs(first).iter().map(PathBuf::from).collect();
        for (index, slot) in slots.iter().enumerate() {
            let Some(slot) = slot else {
                continue;
            };
            policy.slot_files[index] = font::slot_file_names(*slot)
                .iter()
                .map(|name| (*name).to_string())
                .collect();
        }
        policy.slot_postscripts = slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                slot.map(|slot| {
                    (
                        slot.postscript().to_string(),
                        index == 1 || index == 3,
                        index == 2 || index == 3,
                    )
                })
            })
            .collect();
        // Word's cloud cache files that program in a folder of its own.
        policy.slot_cloud_dir = policy
            .cloud_root
            .as_ref()
            .map(|root| root.join("Aptos Display"));
    }
    // An East Asian family answers to its own file stems, in Word's own
    // folders.
    let stems = font::cjk_file_stems(family);
    if !stems.is_empty() {
        policy.cjk_stems = stems.iter().map(|stem| (*stem).to_string()).collect();
    }
    policy
}

/// A family name folded the way the native build folds it: full-width
/// Latin to ASCII (the Japanese "ＭＳ 明朝" is MS Mincho's own name),
/// ASCII lower case, and no spaces, underscores or hyphens.
#[must_use]
pub fn fold_font_family(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// A name folded the way the native build folds a file name: the ASCII
/// alphanumerics only, in lower case ("Times New Roman Bold" and
/// "timesnewromanbold" are one name).
#[must_use]
pub fn normalize_font_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// One family name a font program carries (#439).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontFamilyName {
    /// The name itself.
    pub name: String,
    /// The name table's ID: 1 is the family, 16 the typographic family.
    pub id: u16,
}

/// What a font program says about itself (#439).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontFaceFacts {
    /// The family names the program carries: the family (name ID 1) and
    /// the typographic family (name ID 16), each with its name ID.
    pub families: Vec<FontFamilyName>,
    /// The Word family name the program answers for.
    pub word_family: String,
    /// The face is bold.
    pub bold: bool,
    /// The face is italic, as the general rule reads it.
    pub italic: bool,
    /// The face carries the italic bit.
    pub italic_bit: bool,
    /// The face leans: its italic angle is not zero.
    pub italic_angle: bool,
    /// The face has an OS/2 table.
    pub has_os2: bool,
    /// The PostScript name the program carries.
    pub postscript: Option<String>,
    /// The face's style name says it leans.
    pub slanted: bool,
    /// The face's width or weight is off its style's: the ranking
    /// adjustment the native build applies.
    pub pass_adjust: u8,
}

/// What a font program says about itself, from its `name`, `OS/2` and
/// `post` tables.
///
/// The tables are read apart, so a caller can read them with positioned
/// reads and never hold a whole font file (#439).
#[must_use]
pub fn font_face_facts(name: &[u8], os2: &[u8], post: &[u8]) -> FontFaceFacts {
    let records = name_records(name);
    let families: Vec<FontFamilyName> = records
        .iter()
        .filter(|record| record.id == 1 || record.id == 16)
        .map(|record| FontFamilyName {
            name: record.text.clone(),
            id: record.id,
        })
        .collect();
    let family = pick(&records, &[1]);
    let typographic = pick(&records, &[16]).or_else(|| pick(&records, &[21]));
    let subfamily = pick(&records, &[17]).or_else(|| pick(&records, &[22]));
    // Word gives a family a name of its own where the typographic family
    // and subfamily name one ("Calibri Light" is Calibri's Light style).
    let word_family = typographic
        .as_deref()
        .zip(subfamily.as_deref())
        .map(|(family, subfamily)| format!("{family} {subfamily}"))
        .filter(|combined| {
            font::slot_families()
                .iter()
                .any(|s| s.eq_ignore_ascii_case(combined))
        })
        .or(family)
        .or(typographic)
        .unwrap_or_default();
    // The style, as the OS/2 and post tables say it.
    let u16_at = |table: &[u8], at: usize| -> Option<u16> {
        table
            .get(at..at + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let version = u16_at(os2, 0).unwrap_or(0);
    // A face with no OS/2 table weighs 400, as the engine reads it.
    let weight = if os2.is_empty() {
        400
    } else {
        u16_at(os2, 4).unwrap_or(0)
    };
    let width = u16_at(os2, 6).unwrap_or(0);
    let selection = u16_at(os2, 62).unwrap_or(0);
    let bold = selection & (1 << 5) != 0;
    // The italic bit, and the oblique bit where the table is new enough
    // to carry it.
    let leaning = selection & (1 << 0) != 0 || (version >= 4 && selection & (1 << 9) != 0);
    // The italic angle, in the post table: a face with a slant and no
    // italic bit is still italic.
    let angle = post
        .get(4..8)
        .map(|bytes| i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .unwrap_or(0);
    let slanted = records.iter().any(|record| {
        (record.id == 2 || record.id == 17) && {
            let text = record.text.to_ascii_lowercase();
            text.contains("italic") || text.contains("oblique")
        }
    });
    let italic = leaning || (angle != 0 && (slanted || os2.is_empty()));
    // The ranking: a face off its style's width, and one off its style's
    // weight, are further back than the plain one.
    let narrow = matches!(width, 1..=9) && width != 5;
    let target = if bold { 700 } else { 400 };
    let light = (i32::from(weight) - target).abs() > 50;
    FontFaceFacts {
        families,
        word_family,
        bold,
        italic,
        postscript: pick(&records, &[6]),
        italic_bit: selection & (1 << 0) != 0,
        italic_angle: angle != 0,
        has_os2: !os2.is_empty(),
        slanted,
        pass_adjust: u8::from(narrow) * 2 + u8::from(light),
    }
}

/// One name record of a font's name table.
struct NameRecord {
    platform: u16,
    language: u16,
    id: u16,
    text: String,
}

/// The name records of a font's name table, decoded.
fn name_records(table: &[u8]) -> Vec<NameRecord> {
    let u16_at = |at: usize| -> Option<u16> {
        table
            .get(at..at + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let Some(count) = u16_at(2) else {
        return Vec::new();
    };
    let Some(strings) = u16_at(4) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for index in 0..usize::from(count) {
        let record = 6 + index * 12;
        let (Some(platform), Some(encoding), Some(language), Some(id)) = (
            u16_at(record),
            u16_at(record + 2),
            u16_at(record + 4),
            u16_at(record + 6),
        ) else {
            continue;
        };
        let (Some(length), Some(offset)) = (u16_at(record + 8), u16_at(record + 10)) else {
            continue;
        };
        let start = usize::from(strings) + usize::from(offset);
        let Some(raw) = table.get(start..start + usize::from(length)) else {
            continue;
        };
        let Some(text) = decode_name(platform, encoding, raw) else {
            continue;
        };
        out.push(NameRecord {
            platform,
            language,
            id,
            text,
        });
    }
    out
}

/// A name record's text, decoded as the native build decodes it: the
/// Unicode and Windows records as UTF-16BE, and a Macintosh record when
/// it is plain ASCII.
fn decode_name(platform: u16, encoding: u16, raw: &[u8]) -> Option<String> {
    if platform == 0 || (platform == 3 && (encoding == 0 || encoding == 1 || encoding == 10)) {
        let (pairs, _) = raw.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
        return String::from_utf16(&units).ok();
    }
    if platform == 1 && encoding == 0 && raw.is_ascii() {
        return Some(raw.iter().map(|&byte| char::from(byte)).collect());
    }
    None
}

/// The text of the first record with one of the name IDs: the Windows
/// English record first, as Word writes it.
fn pick(records: &[NameRecord], ids: &[u16]) -> Option<String> {
    let wanted = |record: &NameRecord| ids.contains(&record.id);
    records
        .iter()
        .filter(|record| wanted(record))
        .find(|record| record.platform == 3 && record.language == 0x0409)
        .or_else(|| {
            records
                .iter()
                .find(|record| wanted(record) && record.platform == 3)
        })
        .or_else(|| records.iter().find(|record| wanted(record)))
        .map(|record| record.text.clone())
}
