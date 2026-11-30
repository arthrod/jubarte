// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Word's `w14:paraId` / `w14:textId` stamps, shared by every layer that
//! writes paragraphs: the comments writer and the comparer's output (#310).
//!
//! Word keeps paraIds unique across the package and below `0x80000000`
//! ([MS-DOCX] 2.6.2.4 ST_LongHexNumber, "less than 0x80000000"), and writes
//! the prefix into `mc:Ignorable` on the part root.

use std::collections::HashSet;

use crate::namespaces::{MC, W, W14};
use crate::opc::PartFs;
use crate::xmllinq::{Dom, NodeId, XNamespace};

/// The `w14:textId` Word writes on a paragraph whose text it has not
/// tracked since the last save: every unchanged paragraph and row in both
/// Words' redlines (Mac Word 16, Windows Word 2024; #310).
pub const UNCHANGED_TEXT_ID: &str = "77777777";

/// Whether `value` is eight hex digits.
pub fn is_hex8(value: &str) -> bool {
    value.len() == 8 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A paraId (or durable id) below `0x80000000`, nonzero, not in `used`,
/// from `seed` on; it is added to `used`.
pub fn allocate_hex8(used: &mut HashSet<String>, seed: u32) -> String {
    let mut next = seed & 0x7FFF_FFFF;
    loop {
        if next == 0 {
            next = 1;
        }
        let candidate = format!("{next:08X}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        next = (next + 1) & 0x7FFF_FFFF;
    }
}

/// Every `paraId="XXXXXXXX"` value in the package's XML parts other than
/// `skip`, uppercased, however the attribute is quoted and spaced: Word
/// wants paraIds unique across the document.
pub fn package_para_ids(pkg: &PartFs, skip: &str) -> HashSet<String> {
    let mut used = HashSet::new();
    for name in pkg.parts() {
        // Part names keep their stored spelling: `.XML` is an XML part too.
        let xml_part = name
            .len()
            .checked_sub(4)
            .and_then(|at| name.get(at..))
            .is_some_and(|ext| ext.eq_ignore_ascii_case(".xml"));
        if name == skip || !xml_part {
            continue;
        }
        let Some(xml) = pkg.part_string(&name) else {
            continue;
        };
        let mut rest = xml.as_str();
        while let Some(at) = rest.find("paraId") {
            rest = &rest[at + "paraId".len()..];
            if let Some(value) = attribute_value(rest)
                && let Some(value) = value.get(..8)
                && is_hex8(value)
            {
                used.insert(value.to_ascii_uppercase());
            }
        }
    }
    used
}

/// The value of the attribute whose name `rest` follows: XML allows
/// whitespace around `=` and either quote. `None` when `rest` is no
/// `= "…"` (`paraIdParent`, or text).
fn attribute_value(rest: &str) -> Option<&str> {
    const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];
    rest.trim_start_matches(SPACE)
        .strip_prefix('=')?
        .trim_start_matches(SPACE)
        .strip_prefix(['"', '\''])
}

/// Declare `prefix` on `root` and list it in `mc:Ignorable`, declaring `mc`
/// too, unless already done.
pub fn declare_ignorable(dom: &mut Dom, root: NodeId, prefix: &str, uri: &str) {
    let xmlns = XNamespace::xmlns();
    if dom.attribute(root, &xmlns.name(prefix)).is_none() {
        dom.set_attribute_value(root, &xmlns.name(prefix), Some(uri));
    }
    if dom.attribute(root, &xmlns.name("mc")).is_none() {
        dom.set_attribute_value(root, &xmlns.name("mc"), Some(MC::URI));
    }
    let key = MC::name("Ignorable");
    let current = dom.attribute(root, &key).unwrap_or("").to_string();
    if !current.split_whitespace().any(|p| p == prefix) {
        let value = if current.trim().is_empty() {
            prefix.to_string()
        } else {
            format!("{} {prefix}", current.trim())
        };
        dom.set_attribute_value(root, &key, Some(&value));
    }
}

/// Give every `w:p` and `w:tr` of the story part `part` that lacks one a
/// `w14:paraId` unique in the package and a `w14:textId`, as Word's saves
/// do (#310). Stamps already there are kept. The ids are a function of the
/// package alone, so the same input stamps the same ids. Returns whether
/// the part changed.
pub fn stamp_story_para_ids(pkg: &mut PartFs, part: &str) -> bool {
    let Some(xml) = pkg.part_string(part) else {
        return false;
    };
    let mut dom = Dom::new();
    let document = dom.parse_xdocument(&xml);
    let Some(root) = dom.root(document) else {
        return false;
    };
    let para_key = W14::name("paraId");
    let text_key = W14::name("textId");
    let row = W::name("tr");
    let mut nodes: Vec<NodeId> = dom
        .descendants(root, None)
        .into_iter()
        .filter(|&n| {
            dom.name(n)
                .is_some_and(|name| name == W::p() || name == row)
        })
        .collect();
    nodes.retain(|&n| {
        dom.attribute(n, &para_key).is_none() || dom.attribute(n, &text_key).is_none()
    });
    if nodes.is_empty() {
        return false;
    }
    let mut used = package_para_ids(pkg, part);
    for n in dom.descendants(root, None) {
        if let Some(v) = dom.attribute(n, &para_key) {
            used.insert(v.to_ascii_uppercase());
        }
    }
    for (index, node) in nodes.into_iter().enumerate() {
        if dom.attribute(node, &para_key).is_none() {
            let seed = 0x0100_0000u32.wrapping_add((index as u32).wrapping_mul(0x0001_0F3B));
            let para = allocate_hex8(&mut used, seed);
            dom.set_attribute_value(node, &para_key, Some(&para));
        }
        if dom.attribute(node, &text_key).is_none() {
            dom.set_attribute_value(node, &text_key, Some(UNCHANGED_TEXT_ID));
        }
    }
    declare_ignorable(&mut dom, root, "w14", W14::URI);
    pkg.set_part(part, dom.serialize_element(root).into_bytes());
    true
}

#[cfg(test)]
#[cfg_attr(all(coverage_nightly, test), coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn para_ids_stay_below_the_word_bound_and_skip_used_ones() {
        let mut used = HashSet::new();
        used.insert("10000000".to_string());
        assert_eq!(allocate_hex8(&mut used, 0x1000_0000), "10000001");
        assert_eq!(allocate_hex8(&mut used, 0xFFFF_FFFF), "7FFFFFFF");
        assert_eq!(allocate_hex8(&mut used, 0x8000_0000), "00000001");
    }

    // Review of #294 (CodeRabbit): a part whose name ends in `.XML` is an
    // XML part too; its paraIds count, or a stamped body paragraph could
    // take one a header already holds.
    #[test]
    fn para_ids_of_a_part_named_in_upper_case_count() {
        let mut pkg = PartFs::open(include_bytes!(
            "../../../tests/fixtures/redline/original.docx"
        ))
        .unwrap();
        pkg.set_part(
            "word/header9.XML",
            format!(
                r#"<w:hdr xmlns:w="{}" xmlns:w14="{}"><w:p w14:paraId="01000000"/></w:hdr>"#,
                W::URI,
                W14::URI
            )
            .into_bytes(),
        );
        let used = package_para_ids(&pkg, "word/document.xml");
        assert!(used.contains("01000000"), "{used:?}");
    }

    // Review of #327 (CodeRabbit): XML may quote an attribute with `'` and
    // space its `=`; such a paraId is taken all the same.
    #[test]
    fn para_ids_in_any_attribute_spelling_count() {
        let mut pkg = PartFs::open(include_bytes!(
            "../../../tests/fixtures/redline/original.docx"
        ))
        .unwrap();
        pkg.set_part(
            "word/header8.xml",
            format!(
                r#"<w:hdr xmlns:w="{}" xmlns:w14="{}"><w:p w14:paraId='0100000A'/><w:p w14:paraId = "0100000b"/><w:p w14:paraId	=
'0100000C'/><w:p w14:paraIdParent="0100000D"/></w:hdr>"#,
                W::URI,
                W14::URI
            )
            .into_bytes(),
        );
        let used = package_para_ids(&pkg, "word/document.xml");
        for id in ["0100000A", "0100000B", "0100000C"] {
            assert!(used.contains(id), "{id}: {used:?}");
        }
        assert!(!used.contains("0100000D"), "{used:?}");
    }

    #[test]
    fn ignorable_prefixes_are_appended_once() {
        let mut dom = Dom::new();
        let doc = dom.parse_xdocument(&format!(
            r#"<w:comments xmlns:w="{}" xmlns:mc="{}" mc:Ignorable="w15"/>"#,
            W::URI,
            MC::URI
        ));
        let root = dom.root(doc).unwrap();
        declare_ignorable(&mut dom, root, "w14", W14::URI);
        declare_ignorable(&mut dom, root, "w14", W14::URI);
        assert_eq!(dom.attribute(root, &MC::name("Ignorable")), Some("w15 w14"));
    }
}
