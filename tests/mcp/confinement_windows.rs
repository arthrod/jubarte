// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Windows filesystem integration. Directory symlinks exercise reparse-point
//! traversal without mklink or a child process. CI must permit symlink creation.

use super::*;
use std::{
    io::ErrorKind,
    os::windows::fs::{symlink_dir, symlink_file},
};

/// Windows refuses a rename over a name another handle holds open without
/// `FILE_SHARE_DELETE`: `ERROR_ACCESS_DENIED`, which std reads as
/// `PermissionDenied`, or `ERROR_SHARING_VIOLATION` (32), which it does
/// not map. Every refusal assertion below accepts the same set.
fn assert_rename_refused(error: &std::io::Error) {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    assert!(
        error.kind() == ErrorKind::PermissionDenied
            || error.raw_os_error() == Some(ERROR_SHARING_VIOLATION),
        "{error:?}"
    );
}

#[test]
fn mcp_confinement_windows_escape_and_namespace_matrix() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    symlink_dir(&sandbox.outside, sandbox.root.join("dir")).unwrap();
    symlink_file(sandbox.outside.join("sentinel"), sandbox.root.join("file")).unwrap();
    fs::create_dir(sandbox.root.join("directory")).unwrap();
    let absolute = sandbox.outside.join("sentinel");
    for path in [
        "dir/sentinel",
        "dir/nested/second",
        "file",
        "directory",
        absolute.to_str().unwrap(),
        r"C:\outside\sentinel",
        "C:/outside/sentinel",
        "C:sentinel",
        r"\\server\share\sentinel",
        r"\\?\C:\outside\sentinel",
        r"\\.\NUL",
        "NUL",
        "CON.txt",
        "COM1",
        "file:stream",
        "file::$DATA",
    ] {
        assert!(root.read(&permit, path).is_err(), "read accepted {path:?}");
        assert!(
            root.publish_new(&permit, path, b"attack", &CancellationToken::new())
                .is_err(),
            "write accepted {path:?}"
        );
        assert_eq!(sandbox.digest(), before);
    }
    assert!(
        root.publish_new(&permit, "dir/new", b"attack", &CancellationToken::new())
            .is_err()
    );
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_windows_hard_links_and_commit_toctou() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    fs::write(sandbox.root.join("input"), b"input").unwrap();
    fs::hard_link(sandbox.root.join("input"), sandbox.root.join("alias")).unwrap();
    fs::hard_link(sandbox.outside.join("sentinel"), sandbox.root.join("hard")).unwrap();
    symlink_file("input", sandbox.root.join("link")).unwrap();
    for name in ["input", "alias", "hard", "link"] {
        assert!(
            root.publish_new(&permit, name, b"replace", &CancellationToken::new())
                .is_err()
        );
    }
    for name in ["raced-hard", "raced-file", "raced-symlink"] {
        let pending = root.prepare_new(&permit, name, b"bytes").unwrap();
        let path = sandbox.root.join(name);
        match name {
            "raced-hard" => fs::hard_link(sandbox.outside.join("sentinel"), &path).unwrap(),
            "raced-symlink" => symlink_file(sandbox.outside.join("sentinel"), &path).unwrap(),
            _ => fs::write(&path, b"foreign").unwrap(),
        }
        assert!(pending.commit(&CancellationToken::new()).is_err());
        assert_eq!(sandbox.digest(), before);
        if name == "raced-file" {
            assert_eq!(fs::read(path).unwrap(), b"foreign");
        }
    }
    assert_eq!(root.read(&permit, "input").unwrap(), b"input");
}

#[test]
fn mcp_confinement_windows_root_rename_is_held_or_refused() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let held = sandbox.root.with_file_name("held");
    let output_parent = match fs::rename(&sandbox.root, &held) {
        Ok(()) => {
            symlink_dir(&sandbox.outside, &sandbox.root).unwrap();
            held
        }
        Err(error) => {
            // cap-std directory handles deny FILE_SHARE_DELETE on Windows.
            assert_rename_refused(&error);
            sandbox.root.clone()
        }
    };
    root.publish_new(&permit, "out", b"safe", &CancellationToken::new())
        .unwrap();
    assert_eq!(fs::read(output_parent.join("out")).unwrap(), b"safe");
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_windows_parent_swap_is_held_or_refused() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "sub/out", b"safe").unwrap();
    let parent = match fs::rename(sandbox.root.join("sub"), sandbox.root.join("held")) {
        Ok(()) => {
            symlink_dir(&sandbox.outside, sandbox.root.join("sub")).unwrap();
            sandbox.root.join("held")
        }
        Err(error) => {
            assert_rename_refused(&error);
            sandbox.root.join("sub")
        }
    };
    pending.commit(&CancellationToken::new()).unwrap();
    assert_eq!(fs::read(parent.join("out")).unwrap(), b"safe");
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_windows_staging_substitution_is_preserved_or_refused() {
    for empty in [true, false] {
        let sandbox = Sandbox::new();
        let root = Root::open(&sandbox.root).unwrap();
        let permit = permit(&root);
        let pending = root.prepare_new(&permit, "out", b"bytes").unwrap();
        let scratch = super::staging_path(&sandbox.root);
        match fs::rename(&scratch, sandbox.root.join("held")) {
            Ok(()) => {
                fs::create_dir(&scratch).unwrap();
                if !empty {
                    fs::write(scratch.join("victim"), b"keep").unwrap();
                }
                drop(pending);
                assert!(scratch.is_dir());
                if !empty {
                    assert_eq!(fs::read(scratch.join("victim")).unwrap(), b"keep");
                }
            }
            Err(error) => {
                assert_rename_refused(&error);
                drop(pending);
                assert!(!scratch.exists());
            }
        }
    }
}

#[test]
fn mcp_confinement_windows_input_swap_never_reads_outside() {
    use std::sync::Barrier;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let input = sandbox.root.join("input");
    fs::write(&input, b"safe").unwrap();
    // The control: an ordinary regular file reads.
    assert_eq!(root.read(&permit, "input").unwrap(), b"safe");
    // A read while the replacement is in place, with no race: refused.
    let replacement = sandbox.root.join("replacement");
    symlink_file(sandbox.outside.join("sentinel"), &replacement).unwrap();
    fs::rename(&replacement, &input).unwrap();
    assert!(root.read(&permit, "input").is_err());
    fs::remove_file(&input).unwrap();
    fs::write(&input, b"safe").unwrap();
    assert_eq!(root.read(&permit, "input").unwrap(), b"safe");
    let barrier = Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            for _ in 0..256 {
                let replacement = sandbox.root.join("replacement");
                symlink_file(sandbox.outside.join("sentinel"), &replacement).unwrap();
                match fs::rename(&replacement, sandbox.root.join("input")) {
                    Ok(()) => (),
                    Err(error) => {
                        assert_rename_refused(&error);
                        fs::remove_file(&replacement).unwrap();
                    }
                }
                fs::write(&replacement, b"safe").unwrap();
                match fs::rename(&replacement, sandbox.root.join("input")) {
                    Ok(()) => (),
                    Err(error) => {
                        assert_rename_refused(&error);
                        fs::remove_file(&replacement).unwrap();
                    }
                }
            }
        });
        barrier.wait();
        for _ in 0..256 {
            if let Ok(bytes) = root.read(&permit, "input") {
                assert_eq!(bytes, b"safe");
            }
        }
    });
    assert_eq!(sandbox.digest(), before);
}
