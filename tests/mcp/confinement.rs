// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Filesystem integration tests: actual kernel handles, no filesystem mocks.

use jubarte_mcp::confinement::Root;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Sandbox {
    _temp: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(outside.join("nested")).unwrap();
        fs::write(outside.join("sentinel"), b"do not change").unwrap();
        fs::write(outside.join("nested/second"), b"keep this too").unwrap();
        Self {
            _temp: temp,
            root,
            outside,
        }
    }

    fn digest(&self) -> Vec<u8> {
        fn walk(path: &Path, hash: &mut Sha256) {
            let mut entries: Vec<_> = fs::read_dir(path).unwrap().map(Result::unwrap).collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                hash.update(entry.file_name().as_encoded_bytes());
                let meta = entry.metadata().unwrap();
                if meta.is_dir() {
                    hash.update(b"dir");
                    walk(&entry.path(), hash);
                } else {
                    hash.update(b"file");
                    hash.update(fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut hash = Sha256::new();
        walk(&self.outside, &mut hash);
        hash.finalize().to_vec()
    }
}

#[cfg(unix)]
#[test]
fn mcp_confinement_symlink_swap_after_root_open() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    fs::write(sandbox.root.join("input"), b"safe input").unwrap();
    assert_eq!(root.read("input").unwrap(), b"safe input");
    // Replace the root pathname after opening the capability. Operations must
    // keep using the original directory, not join/canonicalize the old name.
    let held = sandbox.root.with_file_name("held");
    fs::rename(&sandbox.root, &held).unwrap();
    symlink(&sandbox.outside, &sandbox.root).unwrap();
    root.publish_new("result", b"new output").unwrap();
    assert_eq!(fs::read(held.join("result")).unwrap(), b"new output");
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_traversal_absolute_windows_and_nul() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let absolute = sandbox.outside.join("sentinel");
    for path in [
        "../outside/sentinel",
        "a/../../outside/sentinel",
        absolute.to_str().unwrap(),
        "C:\\outside\\sentinel",
        "C:sentinel",
        "\\\\server\\share",
        "a\\..\\sentinel",
        "sentinel\0tail",
        "NUL",
        "file:stream",
    ] {
        let read = root.read(path);
        let write = root.publish_new(path, b"attack");
        assert_eq!(sandbox.digest(), before, "outside changed for {path:?}");
        assert!(read.is_err(), "read accepted {path:?}");
        assert!(write.is_err(), "write accepted {path:?}");
    }
}

#[test]
fn mcp_confinement_existing_output_and_input_aliases() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    fs::write(sandbox.root.join("input"), b"input bytes").unwrap();
    fs::create_dir(sandbox.root.join("sub")).unwrap();
    for name in ["input", "./input", "sub/../input", "sub//../input"] {
        let result = root.publish_new(name, b"replace");
        assert_eq!(sandbox.digest(), before);
        assert!(result.is_err(), "overwrote {name}");
        assert_eq!(root.read("input").unwrap(), b"input bytes");
    }
    root.publish_new("sub/new", b"new bytes").unwrap();
    assert_eq!(root.read("sub/new").unwrap(), b"new bytes");
    assert!(root.publish_new("sub/new", b"replace").is_err());
    assert_eq!(root.read("sub/new").unwrap(), b"new bytes");
    assert_eq!(sandbox.digest(), before);
}

#[cfg(unix)]
#[test]
fn mcp_confinement_escaping_file_and_directory_symlinks() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    symlink(sandbox.outside.join("sentinel"), sandbox.root.join("file")).unwrap();
    symlink(&sandbox.outside, sandbox.root.join("dir")).unwrap();
    for path in ["file", "dir/sentinel", "dir/nested/second"] {
        let read = root.read(path);
        let write = root.publish_new(path, b"attack");
        assert_eq!(sandbox.digest(), before);
        assert!(read.is_err());
        assert!(write.is_err());
    }
    assert!(root.publish_new("dir/new", b"attack").is_err());
    assert_eq!(sandbox.digest(), before);
}

#[cfg(unix)]
#[test]
fn mcp_confinement_hard_links_and_symlink_aliases() {
    use std::os::unix::fs::{MetadataExt, symlink};
    let sandbox = Sandbox::new();
    fs::hard_link(sandbox.outside.join("sentinel"), sandbox.root.join("hard")).unwrap();
    fs::write(sandbox.root.join("input"), b"input bytes").unwrap();
    fs::hard_link(sandbox.root.join("input"), sandbox.root.join("alias")).unwrap();
    symlink("input", sandbox.root.join("link")).unwrap();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    assert!(fs::metadata(sandbox.root.join("hard")).unwrap().nlink() > 1);
    for path in ["hard", "alias", "link"] {
        let result = root.publish_new(path, b"replace");
        assert_eq!(sandbox.digest(), before);
        assert!(result.is_err());
    }
    assert_eq!(root.read("input").unwrap(), b"input bytes");
}

#[cfg(unix)]
#[test]
fn mcp_confinement_fifo_device_and_directory_are_not_inputs() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(sandbox.root.join("pipe"))
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir(sandbox.root.join("directory")).unwrap();
    for path in ["pipe", "directory"] {
        let read = root.read(path);
        let write = root.publish_new(path, b"attack");
        assert_eq!(sandbox.digest(), before);
        assert!(read.is_err());
        assert!(write.is_err());
    }
    // A real character device, not merely a symlink which could be rejected
    // for a different reason. Never read device bytes.
    let devices = Root::open(Path::new("/dev")).unwrap();
    assert!(devices.read("null").is_err());
    assert!(devices.publish_new("null", b"attack").is_err());
    assert_eq!(sandbox.digest(), before);
}
