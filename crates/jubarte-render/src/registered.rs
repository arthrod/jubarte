// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! A runtime font source: font programs a caller registers under the Word
//! family names they stand in for (#436).
//!
//! The renderer consults a registered face where it consults an installed
//! one: when no file on this machine has the family, the registered
//! program answers. A file on disk keeps priority, so a build with
//! nothing registered draws exactly what it drew before.
//!
//! The registry is process-wide and thread-safe: a caller registers a
//! program once and every conversion that follows sees it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

/// One registered program: the family it answers for, the style, and
/// the program itself.
struct Registered {
    /// The family name as the caller wrote it. The engine's own tables
    /// name a family the way Word does, and a name folded into another
    /// spelling names no row of them: the stand-in kept its own line,
    /// and a line on a grid doubled (#438).
    family: String,
    bytes: Arc<[u8]>,
}

/// The registry's key: the family's name in lower case, so a caller and
/// a document may name a family in any case.
type Registry = HashMap<(String, bool, bool), Registered>;

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    &REGISTRY
}

/// How many times the registry has changed in this process: 0 while
/// nothing was ever registered. The catalogue keeps a slot's face while
/// it stays the same (`Catalogue::get`).
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The registry's generation ([`GENERATION`]).
pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn lock() -> std::sync::MutexGuard<'static, Registry> {
    registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The lock every test that changes the registry holds from its first
/// change to its last assertion: the registry is process-wide, and
/// `cargo test` runs tests as threads of one process. A test that
/// panicked leaves it poisoned; the next one takes it all the same.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Register the bytes as the face of the family in the given style.
///
/// The family name is the Word family the program stands in for ("MS
/// Mincho"), matched case-insensitively. The bytes must be a TrueType
/// font program (`glyf` outlines); anything else, a CFF program
/// included, is refused with a message.
pub fn register_font(family: &str, bold: bool, italic: bool, bytes: Vec<u8>) -> Result<(), String> {
    let name = family.trim();
    if name.is_empty() {
        return Err("a font family name is required".to_string());
    }
    // A program without TrueType outlines (CFF) parses, but the PDF
    // writer cannot embed it and a conversion drops it: refuse it here,
    // where the caller hears why.
    let usable = ttf_parser::Face::parse(&bytes, 0).is_ok_and(|face| face.tables().glyf.is_some());
    if !usable {
        return Err(format!(
            "the bytes registered for {name} are not a TrueType font program"
        ));
    }
    let mut registry = lock();
    registry.insert(
        (name.to_lowercase(), bold, italic),
        Registered {
            family: name.to_string(),
            bytes: Arc::from(bytes),
        },
    );
    GENERATION.fetch_add(1, Ordering::AcqRel);
    Ok(())
}

/// Drop every registered face.
pub fn clear_registered_fonts() {
    let mut registry = lock();
    if !registry.is_empty() {
        registry.clear();
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
}

/// How many faces are registered.
#[must_use]
pub fn registered_font_count() -> usize {
    lock().len()
}

/// The faces of one family, by style: the style and the program.
pub(crate) type FamilyFaces = Vec<((bool, bool), Arc<[u8]>)>;

/// The registry holds a face of the family (case-insensitively).
pub(crate) fn has_family(family: &str) -> bool {
    let name = family.trim().to_lowercase();
    lock().keys().any(|(registered, _, _)| *registered == name)
}

/// The registered faces of the family (case-insensitively), by style.
pub(crate) fn registered_faces(family: &str) -> FamilyFaces {
    let name = family.trim().to_lowercase();
    lock()
        .iter()
        .filter(|((registered, _, _), _)| *registered == name)
        .map(|((_, bold, italic), entry)| ((*bold, *italic), Arc::clone(&entry.bytes)))
        .collect()
}

/// The family name and style the bytes were registered under, when they
/// are a registered program's own bytes: the renderer knows a face it
/// holds came from the registry by the program itself.
///
/// The name is the one the caller wrote: the engine's tables of a
/// family's line and advances are keyed by the way Word spells the
/// family, and a name folded into another spelling names no row (#438).
pub(crate) fn family_of(bytes: &Arc<[u8]>) -> Option<(String, bool, bool)> {
    lock()
        .iter()
        .find(|(_, entry)| Arc::ptr_eq(&entry.bytes, bytes))
        .map(|((_, bold, italic), entry)| (entry.family.clone(), *bold, *italic))
}
