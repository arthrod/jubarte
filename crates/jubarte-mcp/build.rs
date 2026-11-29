// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

use saphyr::{LoadableYamlNode, Yaml};
use std::{env, fmt::Write, fs, path::Path};

// Frontmatter is JSON-compatible YAML. Preserve optional fields as well as
// name/description, with a build error for unsupported YAML values.
fn json(value: &Yaml<'_>) -> serde_json::Value {
    if let Some(text) = value.as_str() {
        text.into()
    } else if let Some(map) = value.as_mapping() {
        map.iter()
            .map(|(key, value)| {
                (
                    key.as_str().expect("frontmatter string key").into(),
                    json(value),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    } else if let Some(items) = value.as_vec() {
        items.iter().map(json).collect::<Vec<_>>().into()
    } else if let Some(boolean) = value.as_bool() {
        boolean.into()
    } else if let Some(integer) = value.as_integer() {
        integer.into()
    } else {
        panic!("unsupported skill frontmatter value: {value:?}");
    }
}

fn walk(root: &Path, directory: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("read packaged skill") {
        let entry = entry.expect("skill entry");
        let kind = entry.file_type().expect("skill entry type");
        let path = entry.path();
        if kind.is_dir() {
            walk(root, &path, files);
        } else {
            assert!(
                kind.is_file(),
                "skill symlinks and special files are forbidden"
            );
            assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("md"));
            fs::read_to_string(&path).expect("skill files must be UTF-8 text");
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            assert!(
                name.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)),
                "skill URI needs escaping: {name}"
            );
            files.push(name);
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=skill/jubarte");
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("skill/jubarte");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    let skill = fs::read_to_string(root.join("SKILL.md")).expect("packaged SKILL.md");
    let (_, rest) = skill.split_once("---\n").expect("skill frontmatter start");
    let (frontmatter, _) = rest.split_once("\n---").expect("skill frontmatter end");
    let documents = Yaml::load_from_str(frontmatter).expect("valid skill YAML");
    assert_eq!(documents.len(), 1);
    let frontmatter = json(&documents[0]);
    assert_eq!(frontmatter["name"], "jubarte");
    assert!(
        !frontmatter["description"]
            .as_str()
            .expect("skill description")
            .is_empty()
    );
    let mut output = format!("const FRONTMATTER: &str = {:?};\n", frontmatter.to_string());
    output.push_str("const FILES: &[(&str, &[u8])] = &[\n");
    for name in files {
        writeln!(
            output,
            "({name:?}, include_bytes!({:?})),",
            root.join(&name)
        )
        .unwrap();
    }
    output.push_str("];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("skill.rs"),
        output,
    )
    .unwrap();
}
