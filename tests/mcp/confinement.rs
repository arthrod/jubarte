// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Filesystem integration tests: actual kernel handles, no filesystem mocks.

use jubarte_mcp::confinement::{CancellationToken, JobPermit, Root};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn permit(root: &Root) -> JobPermit {
    permit_with_token(root, &CancellationToken::new())
}

fn permit_with_token(root: &Root, token: &CancellationToken) -> JobPermit {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    match Box::pin(root.jobs().acquire(token))
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(Ok(permit)) => permit,
        _ => panic!("test job was not admitted"),
    }
}

fn staging_path(root: &Path) -> PathBuf {
    let mut dirs = vec![root.join(".jubarte-staging")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
            if entry.file_type().unwrap().is_dir() {
                if entry.file_name().to_string_lossy().ends_with(".partial") {
                    return entry.path();
                }
                dirs.push(entry.path());
            }
        }
    }
    panic!("no staged output");
}

fn user_entry_count(root: &Path) -> usize {
    fs::read_dir(root)
        .unwrap()
        .map(Result::unwrap)
        .filter(|e| e.file_name() != ".jubarte-staging")
        .count()
}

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
    let permit = permit(&root);
    fs::write(sandbox.root.join("input"), b"safe input").unwrap();
    assert_eq!(root.read(&permit, "input").unwrap(), b"safe input");
    // Replace the root pathname after opening the capability. Operations must
    // keep using the original directory, not join/canonicalize the old name.
    let held = sandbox.root.with_file_name("held");
    fs::rename(&sandbox.root, &held).unwrap();
    symlink(&sandbox.outside, &sandbox.root).unwrap();
    root.publish_new(&permit, "result", b"new output", &CancellationToken::new())
        .unwrap();
    assert_eq!(fs::read(held.join("result")).unwrap(), b"new output");
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_traversal_absolute_windows_and_nul() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    assert_eq!(
        Root::open(Path::new(".")).err().unwrap().kind(),
        std::io::ErrorKind::InvalidInput
    );
    assert_eq!(sandbox.digest(), before);
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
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
        let read = root.read(&permit, path);
        let write = root.publish_new(&permit, path, b"attack", &CancellationToken::new());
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
    let permit = permit(&root);
    fs::write(sandbox.root.join("input"), b"input bytes").unwrap();
    fs::create_dir(sandbox.root.join("sub")).unwrap();
    for name in ["input", "./input", "sub/../input", "sub//../input"] {
        let result = root.publish_new(&permit, name, b"replace", &CancellationToken::new());
        assert_eq!(sandbox.digest(), before);
        assert!(result.is_err(), "overwrote {name}");
        assert_eq!(root.read(&permit, "input").unwrap(), b"input bytes");
    }
    root.publish_new(&permit, "sub/new", b"new bytes", &CancellationToken::new())
        .unwrap();
    assert_eq!(root.read(&permit, "sub/new").unwrap(), b"new bytes");
    assert!(
        root.publish_new(&permit, "sub/new", b"replace", &CancellationToken::new())
            .is_err()
    );
    assert_eq!(root.read(&permit, "sub/new").unwrap(), b"new bytes");
    assert_eq!(sandbox.digest(), before);
}

#[cfg(unix)]
#[test]
fn mcp_confinement_escaping_file_and_directory_symlinks() {
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    symlink(sandbox.outside.join("sentinel"), sandbox.root.join("file")).unwrap();
    symlink(&sandbox.outside, sandbox.root.join("dir")).unwrap();
    for path in ["file", "dir/sentinel", "dir/nested/second"] {
        let read = root.read(&permit, path);
        let write = root.publish_new(&permit, path, b"attack", &CancellationToken::new());
        assert_eq!(sandbox.digest(), before);
        assert!(read.is_err());
        assert!(write.is_err());
    }
    assert!(
        root.publish_new(&permit, "dir/new", b"attack", &CancellationToken::new())
            .is_err()
    );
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
    let permit = permit(&root);
    assert!(fs::metadata(sandbox.root.join("hard")).unwrap().nlink() > 1);
    for path in ["hard", "alias", "link"] {
        let result = root.publish_new(&permit, path, b"replace", &CancellationToken::new());
        assert_eq!(sandbox.digest(), before);
        assert!(result.is_err());
    }
    assert_eq!(root.read(&permit, "input").unwrap(), b"input bytes");
}

#[cfg(unix)]
#[test]
fn mcp_confinement_fifo_device_and_directory_are_not_inputs() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    assert!(
        std::process::Command::new("mkfifo")
            .arg(sandbox.root.join("pipe"))
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir(sandbox.root.join("directory")).unwrap();
    for path in ["pipe", "directory"] {
        let read = root.read(&permit, path);
        let write = root.publish_new(&permit, path, b"attack", &CancellationToken::new());
        assert_eq!(sandbox.digest(), before);
        assert!(read.is_err());
        assert!(write.is_err());
    }
    // A real character device, not merely a symlink which could be rejected
    // for a different reason. Never read device bytes.
    let devices = Root::open(Path::new("/dev")).unwrap();
    let device_permit = self::permit(&devices);
    assert!(devices.read(&device_permit, "null").is_err());
    assert!(
        devices
            .publish_new(&device_permit, "null", b"attack", &CancellationToken::new())
            .is_err()
    );
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_cancelled_permit_cannot_commit_with_fresh_token() {
    use jubarte_mcp::confinement::Error;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let request = CancellationToken::new();
    let admitted = permit_with_token(&root, &request);
    let pending = root
        .prepare_new(&admitted, "new/nested/out.docx", b"edited bytes")
        .unwrap();
    let staged = staging_path(&sandbox.root);
    request.cancel();

    let result = pending.commit(&CancellationToken::new());
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(
        !sandbox.root.join("new").exists(),
        "cancelled output or parents survived"
    );
    assert!(!staged.exists(), "cancelled staging survived");
    assert_eq!(sandbox.digest(), before);

    drop(admitted);
    let next = permit(&root);
    root.publish_new(&next, "saved.docx", b"next job", &CancellationToken::new())
        .unwrap();
    assert_eq!(root.read(&next, "saved.docx").unwrap(), b"next job");
}

#[test]
fn mcp_confinement_cancelled_permit_cannot_stage_or_publish_with_fresh_token() {
    use jubarte_mcp::confinement::Error;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let request = CancellationToken::new();
    let admitted = permit_with_token(&root, &request);
    request.cancel();

    let prepared = root.prepare_new(&admitted, "stage/nested/out.docx", b"bytes");
    assert!(
        matches!(prepared, Err(Error::Cancelled)),
        "cancelled permit staged output"
    );
    let published = root.publish_new(
        &admitted,
        "publish/nested/out.docx",
        b"bytes",
        &CancellationToken::new(),
    );
    assert!(matches!(published, Err(Error::Cancelled)), "{published:?}");
    assert_eq!(user_entry_count(&sandbox.root), 0);
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_cancelled_edit_publishes_nothing() {
    use jubarte_mcp::confinement::{CancellationToken, Error};
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root
        .prepare_new(&permit, "cancelled.docx", b"edited bytes")
        .unwrap();
    assert!(!sandbox.root.join("cancelled.docx").exists());
    let token = CancellationToken::new();
    token.cancel();
    let result = pending.commit(&token);
    assert_eq!(sandbox.digest(), before);
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(
        user_entry_count(&sandbox.root),
        0,
        "no output or staging remains"
    );
    root.prepare_new(&permit, "saved.docx", b"edited bytes")
        .unwrap()
        .commit(&CancellationToken::new())
        .unwrap();
    assert_eq!(root.read(&permit, "saved.docx").unwrap(), b"edited bytes");
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_cancelled_nested_output_removes_only_created_parents() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let token = CancellationToken::new();
    token.cancel();
    let pending = root
        .prepare_new(&permit, "cancelled/a/b/out.docx", b"bytes")
        .unwrap();
    assert!(pending.commit(&token).is_err());
    assert_eq!(user_entry_count(&sandbox.root), 0);
    fs::create_dir(sandbox.root.join("existing")).unwrap();
    drop(
        root.prepare_new(&permit, "existing/a/b/out.docx", b"bytes")
            .unwrap(),
    );
    assert!(sandbox.root.join("existing").is_dir());
    assert_eq!(
        fs::read_dir(sandbox.root.join("existing")).unwrap().count(),
        0
    );
    root.publish_new(
        &permit,
        "existing/a/b/saved",
        b"bytes",
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(root.read(&permit, "existing/a/b/saved").unwrap(), b"bytes");
}

#[cfg(unix)]
#[test]
fn mcp_confinement_cancelled_parent_replacement_is_preserved() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "new/a/out", b"bytes").unwrap();
    fs::rename(sandbox.root.join("new"), sandbox.root.join("owned")).unwrap();
    fs::create_dir(sandbox.root.join("new")).unwrap();
    drop(pending);
    assert!(
        sandbox.root.join("new").is_dir(),
        "foreign empty parent removed"
    );
    assert!(!sandbox.root.join("owned").exists(), "owned chain leaked");
}

#[cfg(unix)]
#[test]
fn mcp_confinement_symlink_swap_between_check_and_commit() {
    use jubarte_mcp::confinement::{CancellationToken, Error};
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "new", b"safe bytes").unwrap();
    symlink(sandbox.outside.join("sentinel"), sandbox.root.join("new")).unwrap();
    let result = pending.commit(&CancellationToken::new());
    assert_eq!(sandbox.digest(), before);
    let Err(Error::Publication(error)) = result else {
        panic!("raced target was not refused")
    };
    assert!(error.committed.is_empty());
    assert_eq!(error.source.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(
        fs::symlink_metadata(sandbox.root.join("new"))
            .unwrap()
            .is_symlink()
    );
}

#[cfg(unix)]
#[test]
fn mcp_confinement_parent_swap_after_staging_uses_held_handle() {
    use jubarte_mcp::confinement::CancellationToken;
    use std::os::unix::fs::symlink;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "sub/new", b"safe bytes").unwrap();
    fs::rename(sandbox.root.join("sub"), sandbox.root.join("held")).unwrap();
    symlink(&sandbox.outside, sandbox.root.join("sub")).unwrap();
    pending.commit(&CancellationToken::new()).unwrap();
    assert_eq!(sandbox.digest(), before);
    assert_eq!(root.read(&permit, "held/new").unwrap(), b"safe bytes");
    assert_eq!(fs::read_dir(sandbox.root.join("held")).unwrap().count(), 1);
}

#[test]
fn mcp_confinement_cancelled_before_staging_creates_nothing() {
    use jubarte_mcp::confinement::Error;
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let token = CancellationToken::new();
    token.cancel();
    let result = root.publish_new(&permit, "new_dir/cancelled.docx", b"edited bytes", &token);
    assert_eq!(sandbox.digest(), before);
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(user_entry_count(&sandbox.root), 0);
}

#[cfg(unix)]
#[test]
fn mcp_confinement_cleanup_never_deletes_a_substituted_directory() {
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "new", b"bytes").unwrap();
    let scratch = staging_path(&sandbox.root);
    fs::rename(&scratch, sandbox.root.join("original-staging")).unwrap();
    fs::create_dir(&scratch).unwrap();
    fs::write(scratch.join("victim"), b"keep this file").unwrap();
    drop(pending);
    assert_eq!(sandbox.digest(), before);
    assert_eq!(fs::read(scratch.join("victim")).unwrap(), b"keep this file");
    assert!(!sandbox.root.join("new").exists());
}

#[cfg(unix)]
#[test]
fn mcp_confinement_cleanup_preserves_foreign_empty_directory() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "new", b"bytes").unwrap();
    let scratch = staging_path(&sandbox.root);
    fs::rename(&scratch, sandbox.root.join("owned-staging")).unwrap();
    fs::create_dir(&scratch).unwrap();
    drop(pending);
    assert!(
        scratch.is_dir(),
        "cleanup removed a foreign empty directory"
    );
}

#[cfg(unix)]
#[test]
fn mcp_confinement_input_symlink_swap_never_reads_outside_bytes() {
    use std::{os::unix::fs::symlink, sync::Barrier};
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    fs::write(sandbox.root.join("input"), b"safe").unwrap();
    let barrier = Barrier::new(2);
    let reads = std::thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            for _ in 0..256 {
                let replacement = sandbox.root.join("replacement");
                symlink(sandbox.outside.join("sentinel"), &replacement).unwrap();
                fs::rename(&replacement, sandbox.root.join("input")).unwrap();
                fs::write(&replacement, b"safe").unwrap();
                fs::rename(&replacement, sandbox.root.join("input")).unwrap();
            }
        });
        barrier.wait();
        (0..256)
            .map(|_| root.read(&permit, "input"))
            .collect::<Vec<_>>()
    });
    assert_eq!(sandbox.digest(), before);
    for bytes in reads.into_iter().flatten() {
        assert_eq!(bytes, b"safe");
    }
    // Deterministic check/open schedule at the public boundary as well.
    assert_eq!(root.read(&permit, "input").unwrap(), b"safe");
    fs::remove_file(sandbox.root.join("input")).unwrap();
    symlink(sandbox.outside.join("sentinel"), sandbox.root.join("input")).unwrap();
    assert!(root.read(&permit, "input").is_err());
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_shared_root_gate_bounds_admission() {
    use jubarte_mcp::confinement::Error;
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    let sandbox = Sandbox::new();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let token = CancellationToken::new();
    let mut cx = Context::from_waker(Waker::noop());
    let Poll::Ready(Ok(active)) = Box::pin(root.jobs().acquire(&token)).as_mut().poll(&mut cx)
    else {
        panic!("first job was not admitted")
    };
    let mut waiting: Vec<_> = (0..4)
        .map(|_| Box::pin(root.jobs().acquire(&token)))
        .collect();
    for future in &mut waiting {
        assert!(future.as_mut().poll(&mut cx).is_pending());
    }
    let busy = Box::pin(root.jobs().acquire(&token)).as_mut().poll(&mut cx);
    assert!(matches!(busy, Poll::Ready(Err(Error::Busy))));
    drop(active);
    assert_eq!(sandbox.digest(), before);
}

#[test]
fn mcp_confinement_startup_sweeps_only_stale_private_staging() {
    use std::time::{Duration, SystemTime};
    let sandbox = Sandbox::new();
    let stale = sandbox
        .root
        .join("nested/.jubarte-0123456789abcdef0123456789abcdef.partial");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("bytes"), b"unpublished").unwrap();
    fs::write(
        stale.join(".jubarte-owner-v1"),
        b"jubarte private staging v1\n",
    )
    .unwrap();
    let future = sandbox
        .root
        .join(".jubarte-ffffffffffffffffffffffffffffffff.partial");
    fs::create_dir(&future).unwrap();
    fs::write(future.join("bytes"), b"active").unwrap();
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000).access_mode(0x0100); // BACKUP_SEMANTICS, WRITE_ATTRIBUTES
    }
    options
        .open(&future)
        .unwrap()
        .set_times(
            fs::FileTimes::new().set_modified(SystemTime::now() + Duration::from_secs(86400)),
        )
        .unwrap();
    let foreign = sandbox.root.join(".jubarte-not-our-staging.partial");
    fs::create_dir(&foreign).unwrap();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    assert_eq!(
        fs::read(stale.join("bytes")).unwrap(),
        b"unpublished",
        "legacy staging without owner locks must be preserved"
    );
    assert_eq!(fs::read(future.join("bytes")).unwrap(), b"active");
    assert!(foreign.is_dir());
    assert!(
        root.read(
            &permit,
            ".jubarte-ffffffffffffffffffffffffffffffff.partial/bytes"
        )
        .is_err()
    );
    assert!(
        root.prepare_new(
            &permit,
            ".jubarte-ffffffffffffffffffffffffffffffff.partial/out",
            b"x"
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn mcp_confinement_staging_is_private_and_sweep_never_follows_links() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let sandbox = Sandbox::new();
    let name = ".jubarte-0123456789abcdef0123456789abcdef.partial";
    let external = sandbox.outside.join(name);
    fs::create_dir(&external).unwrap();
    fs::write(external.join("bytes"), b"outside private bytes").unwrap();
    symlink(&sandbox.outside, sandbox.root.join("link")).unwrap();
    symlink(&external, sandbox.root.join(name)).unwrap();
    // Review of #292 (CodeRabbit): recovery scans .jubarte-staging, so a
    // staging-named link inside it must be left alone too, target and all.
    let container = sandbox.root.join(".jubarte-staging");
    fs::create_dir(&container).unwrap();
    fs::set_permissions(&container, fs::Permissions::from_mode(0o700)).unwrap();
    let inner = sandbox.outside.join("inner");
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("bytes"), b"outside inner bytes").unwrap();
    symlink(&inner, container.join(name)).unwrap();
    let before = sandbox.digest();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    assert_eq!(sandbox.digest(), before);
    assert!(
        sandbox
            .root
            .join(name)
            .symlink_metadata()
            .unwrap()
            .is_symlink()
    );
    let pending = root.prepare_new(&permit, "new/out", b"private").unwrap();
    let scratch = staging_path(&sandbox.root);
    assert_eq!(
        fs::metadata(&scratch).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(scratch.join("bytes"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    drop(pending);
    assert!(
        container
            .join(name)
            .symlink_metadata()
            .unwrap()
            .is_symlink()
    );
    assert_eq!(
        fs::read(inner.join("bytes")).unwrap(),
        b"outside inner bytes"
    );
}

#[test]
fn mcp_confinement_read_rejects_oversized_input() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let file = fs::File::create(sandbox.root.join("large.docx")).unwrap();
    file.set_len(jubarte_mcp::confinement::MAX_INPUT_BYTES + 1)
        .unwrap();
    let error = root
        .read(&permit, "large.docx")
        .expect_err("oversized input admitted");
    assert!(error.to_string().starts_with("INPUT_TOO_LARGE:"));
    assert!(matches!(
        error,
        jubarte_mcp::confinement::Error::InputTooLarge
    ));
}

#[test]
fn mcp_confinement_read_accepts_ordinary_host_names() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    for name in ["Q3 report (final).docx", "100%.docx", "合同 résumé.docx"] {
        fs::write(sandbox.root.join(name), name).unwrap();
        assert_eq!(root.read(&permit, name).unwrap(), name.as_bytes());
    }
    #[cfg(unix)]
    {
        let name = "Report: Q3.docx";
        fs::write(sandbox.root.join(name), b"report").unwrap();
        assert_eq!(root.read(&permit, name).unwrap(), b"report");
    }
    assert!(root.prepare_new(&permit, "new%.docx", b"export").is_err());
}

#[test]
fn mcp_confinement_permit_cannot_authorize_another_root() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let other = Root::open(&sandbox.outside).unwrap();
    let permit = permit(&other);
    fs::write(sandbox.root.join("input"), b"input").unwrap();
    assert!(root.read(&permit, "input").is_err());
    assert!(root.prepare_new(&permit, "out", b"bytes").is_err());
    assert!(
        root.publish_new(&permit, "out", b"bytes", &CancellationToken::new())
            .is_err()
    );
    assert!(!sandbox.root.join("out").exists());
}

#[test]
fn mcp_confinement_dependencies_use_workspace_versions() {
    let workspace = include_str!("../../Cargo.toml")
        .split("[workspace.dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    for (name, manifest) in [
        (
            "tokio-util",
            include_str!("../../crates/jubarte-mcp/Cargo.toml"),
        ),
        ("libc", include_str!("../../crates/jubarte-edit/Cargo.toml")),
        (
            "cap-primitives",
            include_str!("../../crates/jubarte-edit/Cargo.toml"),
        ),
    ] {
        assert!(
            manifest
                .lines()
                .any(|line| line == format!("{name} = {{ workspace = true }}")),
            "{name} bypasses workspace versions"
        );
        assert!(
            workspace
                .lines()
                .any(|line| line.starts_with(&format!("{name} = "))),
            "workspace omits {name}"
        );
    }
}

#[cfg(windows)]
#[path = "confinement_windows.rs"]
mod windows;

// Runtime integration: admission precedes blocking work and outlives its
// caller. Moved from `crates/jubarte-mcp/tests` so `it_mcp` runs it (review
// of #327, CodeRabbit).
#[test]
fn mcp_confinement_aborted_request_does_not_release_running_worker() {
    use jubarte_mcp::confinement::JobGate;
    use std::{
        future::Future,
        sync::{Arc, mpsc},
        task::{Context, Waker},
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(async {
            let gate = Arc::new(JobGate::default());
            let worker_gate = gate.clone();
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let (finish_tx, finish_rx) = mpsc::channel();
            let request = tokio::spawn(async move {
                let permit = worker_gate
                    .acquire(&CancellationToken::new())
                    .await
                    .unwrap();
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    started_tx.send(()).unwrap();
                    finish_rx.recv().unwrap();
                })
                .await
                .unwrap();
            });
            started_rx.await.unwrap();
            request.abort();
            assert!(request.await.unwrap_err().is_cancelled());
            let token = CancellationToken::new();
            let mut next = Box::pin(gate.acquire(&token));
            assert!(
                next.as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            finish_tx.send(()).unwrap();
            // A leaked permit or a lost wake fails here, not as a hang.
            let permit = tokio::time::timeout(std::time::Duration::from_secs(5), next)
                .await
                .expect("gate did not reopen after the worker exited")
                .unwrap();
            drop(permit);
        });
}

#[test]
fn mcp_confinement_cleanup_preserves_unowned_names_directory() {
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let pending = root.prepare_new(&permit, "out", b"bytes").unwrap();
    let scratch = staging_path(&sandbox.root);
    fs::create_dir(scratch.join("names")).unwrap();
    drop(pending);
    assert!(
        scratch.join("names").is_dir(),
        "cleanup removed an unowned directory inside staging"
    );
}

#[test]
fn mcp_confinement_existing_output_guidance_before_and_after_staging() {
    use jubarte_mcp::confinement::Error;
    let sandbox = Sandbox::new();
    let root = Root::open(&sandbox.root).unwrap();
    let permit = permit(&root);
    let expected = "out.docx exists; choose a new out path (this server never replaces files)";
    let pending = root.prepare_new(&permit, "out.docx", b"new").unwrap();
    fs::write(sandbox.root.join("out.docx"), b"existing").unwrap();
    let error = pending.commit(&CancellationToken::new()).unwrap_err();
    let Error::Publication(error) = error else {
        panic!("expected publication error")
    };
    assert_eq!(error.source.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(error.committed.is_empty());
    assert!(!error.durability_uncertain);
    assert!(error.warnings.is_empty());
    assert_eq!(error.source.to_string(), expected);
    let Err(Error::Io(error)) = root.prepare_new(&permit, "out.docx", b"new") else {
        panic!("expected preflight refusal")
    };
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(error.to_string(), expected);
    assert_eq!(
        fs::read(sandbox.root.join("out.docx")).unwrap(),
        b"existing"
    );
}
