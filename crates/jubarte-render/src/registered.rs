// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A runtime font source: font programs a caller registers under the Word
//! family names they stand in for (#436).
//!
//! The renderer consults a registered face where it consults an
//! installed one: when no file on this machine has the family, the
//! registered program answers. A file on disk keeps priority, so a build
//! with nothing registered draws exactly what it drew before.
//!
//! A registered program carries the source it came from (#439): the
//! machine's own font (Node reads the operating system's font folders;
//! the browser asks for Local Font Access) or the `jubarte-fonts` pack.
//! For one family the machine's own face wins, whatever order the two
//! were registered in: the pack stands in for a family the machine does
//! not have.
//!
//! The registry is process-wide and thread-safe: a caller registers a
//! program once and every conversion that follows sees it.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

/// Where a registered program came from (#439).
///
/// The machine's own face answers for the family before the pack's: the
/// pack stands in for a family the machine does not have, and the
/// machine's own face is the one Word draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FontSource {
    /// The machine's own font: the folders Node reads, or the browser's
    /// Local Font Access.
    System,
    /// The `jubarte-fonts` pack.
    Pack,
}

/// One registered program: the family it answers for, the style, the
/// program itself and the face of a collection it is.
struct Registered {
    /// The family name as the caller wrote it. The engine's own tables
    /// name a family the way Word does, and a name folded into another
    /// spelling names no row of them: the stand-in kept its own line,
    /// and a line on a grid doubled (#438).
    family: String,
    bytes: Arc<[u8]>,
    /// The face of a collection the program is: face 0 of a plain file,
    /// another face of a `.ttc` (#439).
    face_index: u32,
    /// The program carries the family itself: it is that family's own
    /// face, not another family's program standing in for it (#439).
    own_family: bool,
    /// The face of a collection, extracted into a standalone program: the
    /// PDF writer embeds one program and not a collection (#439).
    face: OnceLock<Option<Arc<[u8]>>>,
}

/// The registry's key: the family's name in lower case, so a caller and
/// a document may name a family in any case.
type RegistryKey = (String, bool, bool);

/// The faces registered for one family and style: the machine's own and
/// the pack's, kept apart, so the machine's wins whatever order the two
/// were registered in (#439).
#[derive(Default)]
struct Sources {
    system: Option<Registered>,
    pack: Option<Registered>,
}

type Registry = HashMap<RegistryKey, Sources>;

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    &REGISTRY
}

fn lock() -> std::sync::MutexGuard<'static, Registry> {
    registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Register the bytes as the face of the family in the given style.
///
/// The family name is the Word family the program stands in for ("MS
/// Mincho"), matched case-insensitively. The bytes must be a font
/// program; anything else is refused with a message. The program counts
/// as the pack's: the machine's own font is registered with
/// [`register_font_at`] and its [`FontSource::System`].
pub fn register_font(family: &str, bold: bool, italic: bool, bytes: Vec<u8>) -> Result<(), String> {
    register_font_at(family, bold, italic, Arc::from(bytes), FontSource::Pack, 0)
}

/// Register the bytes as the face of the family in the given style, from
/// the given source (#439).
///
/// `face_index` picks the face of a collection the bytes hold: face 0 of
/// a plain font file, another face of a `.ttc` (#439). Several faces of
/// one collection share one `Arc`, so the program is held once.
pub fn register_font_at(
    family: &str,
    bold: bool,
    italic: bool,
    bytes: Arc<[u8]>,
    source: FontSource,
    face_index: u32,
) -> Result<(), String> {
    let name = family.trim();
    if name.is_empty() {
        return Err("a font family name is required".to_string());
    }
    if ttf_parser::Face::parse(&bytes, face_index).is_err() {
        return Err(format!(
            "the bytes registered for {name} are not a font program"
        ));
    }
    // The machine's own face of the family is that family's face, and it
    // is measured on its own program (#439). So is a pack's face whose
    // program is the family (the pack's Lato for Lato). A pack's face of
    // another family stands in for the family, and it takes the family's
    // line and advances (#436).
    let own_family = match source {
        FontSource::System => {
            program_carries_family(name, &bytes, face_index)
                || !crate::convert::font::cjk_file_stems(name).is_empty()
        }
        FontSource::Pack => program_carries_family(name, &bytes, face_index),
    };
    let entry = Registered {
        family: name.to_string(),
        own_family,
        bytes,
        face_index,
        face: OnceLock::new(),
    };
    let mut registry = lock();
    let sources = registry
        .entry((name.to_lowercase(), bold, italic))
        .or_default();
    match source {
        FontSource::System => sources.system = Some(entry),
        FontSource::Pack => sources.pack = Some(entry),
    }
    Ok(())
}

/// The program carries the family itself: its name table names it, and
/// names it as the family and not as a metric twin of it.
fn program_carries_family(family: &str, bytes: &[u8], face_index: u32) -> bool {
    let Ok(face) = ttf_parser::Face::parse(bytes, face_index) else {
        return false;
    };
    let want = crate::convert::font::squash_family(family);
    face.names()
        .into_iter()
        .filter(|n| {
            matches!(
                n.name_id,
                ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY
            )
        })
        .filter_map(|n| crate::convert::font::name_text(&n))
        .any(|own| crate::convert::font::squash_family(&own) == want)
}

/// Drop every registered face.
pub fn clear_registered_fonts() {
    let mut registry = lock();
    registry.clear();
}

/// How many faces are registered.
#[must_use]
pub fn registered_font_count() -> usize {
    lock()
        .values()
        .map(|sources| usize::from(sources.system.is_some()) + usize::from(sources.pack.is_some()))
        .sum()
}

/// One registered face of a family: its style, its program, the face of
/// a collection it is, and where the program came from.
pub(crate) struct RegisteredFace {
    /// The family name the caller wrote.
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// The face's own program: a collection's face is extracted into a
    /// standalone program, as the PDF writer embeds one (#439).
    pub bytes: Arc<[u8]>,
    pub source: FontSource,
    /// The program is the family's own face, not a stand-in for it.
    pub own_family: bool,
}

/// The face's own program: a collection's face is extracted into a
/// standalone program, as the PDF writer embeds one and not a collection
/// (#439). The extraction is kept, so the faces of one collection share
/// one buffer and one extraction.
fn face_program(entry: &Registered) -> Option<Arc<[u8]>> {
    entry
        .face
        .get_or_init(|| {
            if entry.face_index == 0 {
                Some(Arc::clone(&entry.bytes))
            } else {
                crate::convert::font::ttc_face_bytes(&entry.bytes, entry.face_index)
                    .map(|data| Arc::from(data.into_boxed_slice()))
            }
        })
        .clone()
}

/// The registered faces of the family (case-insensitively), by style.
///
/// The machine's own face answers for a family and style the pack also
/// registered: one face per style, the machine's own (#439).
pub(crate) fn registered_faces(family: &str) -> Vec<RegisteredFace> {
    let name = family.trim().to_lowercase();
    let registry = lock();
    let mut out = Vec::new();
    for ((registered, bold, italic), sources) in registry.iter() {
        if *registered != name {
            continue;
        }
        let (entry, source) = match (&sources.system, &sources.pack) {
            (Some(system), _) => (system, FontSource::System),
            (None, Some(pack)) => (pack, FontSource::Pack),
            (None, None) => continue,
        };
        let Some(bytes) = face_program(entry) else {
            continue;
        };
        out.push(RegisteredFace {
            family: entry.family.clone(),
            bold: *bold,
            italic: *italic,
            bytes,
            source,
            own_family: entry.own_family,
        });
    }
    out
}

/// Whether the machine's own face of the family is registered (#439).
pub(crate) fn system_face(family: &str) -> bool {
    registered_faces(family)
        .iter()
        .any(|entry| entry.source == FontSource::System)
}

/// The face a registered program's own bytes belong to: the renderer
/// knows a face it holds came from the registry by the program itself.
///
/// The name is the one the caller wrote: the engine's tables of a
/// family's line and advances are keyed by the way Word spells the
/// family, and a name folded into another spelling names no row (#438).
pub(crate) fn family_of(bytes: &Arc<[u8]>) -> Option<RegisteredFace> {
    let registry = lock();
    for sources in registry.values() {
        for (entry, source) in [
            (&sources.system, FontSource::System),
            (&sources.pack, FontSource::Pack),
        ] {
            if let Some(entry) = entry
                && let Some(program) = face_program(entry)
                && Arc::ptr_eq(&program, bytes)
            {
                return Some(RegisteredFace {
                    family: entry.family.clone(),
                    bold: false,
                    italic: false,
                    bytes: program,
                    source,
                    own_family: entry.own_family,
                });
            }
        }
    }
    None
}
