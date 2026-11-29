// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

mod build_support;
use std::{env, fmt::Write, fs, path::Path};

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
    // read_dir follows a link, so the root's own type is checked first: a
    // linked skill/jubarte could embed files from outside the package.
    assert!(
        fs::symlink_metadata(&root)
            .expect("packaged skill")
            .file_type()
            .is_dir(),
        "skill/jubarte must be a real directory, not a symlink"
    );
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort();
    let total = files
        .iter()
        .try_fold(0u64, |total, name| {
            total.checked_add(
                fs::metadata(root.join(name))
                    .expect("skill file size")
                    .len(),
            )
        })
        .expect("skill size overflow");
    build_support::validate_limits(files.len(), total);
    for name in &files {
        fs::read_to_string(root.join(name)).expect("skill files must be UTF-8 text");
    }
    let skill = fs::read_to_string(root.join("SKILL.md")).expect("packaged SKILL.md");
    let frontmatter = build_support::parse_frontmatter(&skill);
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
