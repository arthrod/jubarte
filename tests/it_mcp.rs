// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Subprocess integration tests: deliberately independent of rmcp wire types.
//!
//! Gated here, not with a `[[test]]` entry in Cargo.toml: the Python sdist
//! ships the root manifest without `tests/`, and cargo refuses a manifest
//! whose named test file is missing (#298).

#![cfg(feature = "mcp")]

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Result<Value, String>>,
    _root: tempfile::TempDir,
    next_id: u64,
    response_timeout: Duration,
}

impl Server {
    fn start() -> Self {
        Self::with_timeout("1")
    }

    fn with_timeout(timeout: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_jubarte"))
            .args(["mcp", "--root"])
            .arg(root.path())
            .env("JUBARTE_TIMEOUT", timeout)
            .env("JUBARTE_FONT_INDEX", root.path().join("font-index"))
            .env("JUBARTE_SYSTEM_FONTS", "off")
            .env("JUBARTE_FONT_DIR", root.path().join("fonts"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let value = line.map_err(|e| e.to_string()).and_then(|line| {
                    serde_json::from_str(&line)
                        .map_err(|e| format!("non-JSON stdout: {line:?}: {e}"))
                });
                if sender.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            _root: root,
            next_id: 0,
            response_timeout: Duration::from_secs(10),
        }
    }

    fn send(&mut self, request: &Value) {
        writeln!(self.stdin.as_mut().unwrap(), "{request}").unwrap();
    }

    fn request(&mut self, request: &Value) -> Value {
        let mut request = request.clone();
        self.next_id += 1;
        request["id"] = json!(self.next_id);
        self.send(&request);
        let response = self
            .lines
            .recv_timeout(self.response_timeout)
            .expect("server must answer within the request deadline")
            .unwrap();
        assert_eq!(response["jsonrpc"], "2.0");
        assert_eq!(response["id"], request["id"]);
        response
    }

    fn eof(mut self) {
        let start = Instant::now();
        drop(self.stdin.take());
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(
                    start.elapsed() < Duration::from_secs(2),
                    "EOF must exit within 2 s"
                );
                assert!(status.success(), "server exited with {status}");
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "EOF must exit within 2 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        for line in self.lines.iter() {
            let message = line.expect("all stdout lines must be JSON");
            assert_eq!(message["jsonrpc"], "2.0");
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn modern(method: &str, version: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":1, "method":method, "params":{"_meta":{
        "io.modelcontextprotocol/protocolVersion":version,
        "io.modelcontextprotocol/clientInfo":{"name":"wire-test", "version":"1"},
        "io.modelcontextprotocol/clientCapabilities":{}
    }}})
}

fn assert_identity(result: &Value, modern: bool) {
    if modern {
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["ttlMs"], 0);
        assert_eq!(result["cacheScope"], "private");
    }
    let info = if modern {
        &result["_meta"]["io.modelcontextprotocol/serverInfo"]
    } else {
        &result["serverInfo"]
    };
    assert_eq!(info["name"], "jubarte", "{result}");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert!(!result["instructions"].as_str().unwrap().is_empty());
    assert!(result["capabilities"]["tools"].is_object());
    assert!(result["capabilities"]["resources"].is_object());
    assert!(result["capabilities"].get("prompts").is_none());
}

#[test]
fn mcp_protocol_discover_and_direct_requests() {
    let mut server = Server::start();
    let response = server.request(&modern("server/discover", "2026-07-28"));
    assert_identity(&response["result"], true);
    assert_eq!(
        response["result"]["supportedVersions"],
        json!(["2025-11-25", "2026-07-28"])
    );
    for (method, key) in [("tools/list", "tools"), ("resources/list", "resources")] {
        let response = server.request(&modern(method, "2026-07-28"));
        if key == "tools" {
            assert_eq!(response["result"][key].as_array().unwrap().len(), 17);
        } else {
            assert_eq!(
                response["result"][key][0]["uri"],
                "skill://jubarte/SKILL.md"
            );
        }
    }
    server.eof();
}

#[test]
fn mcp_protocol_legacy_initialize() {
    let mut server = Server::start();
    let response = server.request(
        &json!({"jsonrpc":"2.0", "id":2, "method":"initialize", "params":{
            "protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"wire-test", "version":"1"}
        }}),
    );
    assert_identity(&response["result"], false);
    assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
    server.send(&json!({"jsonrpc":"2.0", "method":"notifications/initialized"}));
    let response = server.request(&json!({"jsonrpc":"2.0", "id":3, "method":"tools/list"}));
    assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 17);
    server.eof();
}

#[test]
fn mcp_protocol_unknown_method() {
    let mut server = Server::start();
    let response = server.request(&modern("jubarte/unknown", "2026-07-28"));
    assert_eq!(response["error"]["code"], -32601);
    server.eof();
}

#[test]
fn mcp_protocol_bad_version() {
    let mut server = Server::start();
    for method in ["server/discover", "tools/list"] {
        let response = server.request(&modern(method, "1900-01-01"));
        assert_eq!(response["error"]["code"], -32022);
        assert_eq!(response["error"]["data"]["requested"], "1900-01-01");
        assert_eq!(
            response["error"]["data"]["supported"],
            json!(["2025-11-25", "2026-07-28"])
        );
    }
    server.eof();
}

#[test]
fn mcp_protocol_eof_before_request() {
    Server::start().eof();
}

#[test]
fn mcp_protocol_eof_after_discover() {
    let mut server = Server::start();
    assert_identity(
        &server.request(&modern("server/discover", "2026-07-28"))["result"],
        true,
    );
    server.eof();
}

#[test]
fn mcp_protocol_root_is_required() {
    let output = Command::new(env!("CARGO_BIN_EXE_jubarte"))
        .arg("mcp")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("required arguments were not provided")
    );
}

fn root_output(root: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jubarte"))
        .args(["mcp", "--root"])
        .arg(root)
        .env("JUBARTE_TIMEOUT", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn assert_root_refused(root: &std::path::Path, message: &str) {
    let output = root_output(root);
    assert!(!output.status.success(), "invalid root accepted: {root:?}");
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains(message));
}

#[test]
fn mcp_protocol_root_missing_directory_is_refused() {
    let root = tempfile::tempdir().unwrap();
    assert_root_refused(&root.path().join("missing"), "MCP root cannot be resolved");
}

#[test]
fn mcp_protocol_root_file_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("file");
    std::fs::write(&file, b"not a directory").unwrap();
    assert_root_refused(&file, "MCP root must be a directory");
}

#[test]
fn mcp_protocol_root_relative_directory_is_refused() {
    assert_root_refused(std::path::Path::new("."), "MCP root must be absolute");
}

#[test]
fn mcp_protocol_root_accepts_directory_alias() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("nested")).unwrap();
    let output = root_output(&root.path().join("nested/.."));
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn mcp_protocol_ignores_task_timeout() {
    let mut server = Server::start();
    std::thread::sleep(Duration::from_millis(1200));
    assert_identity(
        &server.request(&modern("server/discover", "2026-07-28"))["result"],
        true,
    );
    server.eof();
}

#[test]
fn mcp_protocol_direct_first_without_client_info() {
    let mut server = Server::start();
    let mut request = modern("tools/list", "2026-07-28");
    request["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("io.modelcontextprotocol/clientInfo");
    let response = server.request(&request);
    assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 17);
    assert_eq!(response["result"]["resultType"], "complete");
    assert_eq!(response["result"]["ttlMs"], 0);
    assert_eq!(response["result"]["cacheScope"], "private");
    server.eof();
}

#[test]
fn mcp_protocol_requires_metadata() {
    for method in ["tools/list", "server/discover"] {
        let mut server = Server::start();
        let response = server.request(&json!({"jsonrpc":"2.0", "id":1, "method":method}));
        assert_eq!(response["error"]["code"], -32602);
        server.eof();
    }
}

#[test]
fn mcp_protocol_usage_errors_keep_stdout_empty() {
    let root = tempfile::tempdir().unwrap();
    for args in [
        vec!["mcp", "--json"],
        vec!["mcp", "--root", root.path().to_str().unwrap(), "--json"],
        // Review of #287: a global option before `mcp` still routes to the
        // server, so its usage errors keep the protocol channel empty too.
        vec![
            "-q",
            "mcp",
            "--root",
            root.path().to_str().unwrap(),
            "--json",
        ],
        vec![
            "--json",
            "mcp",
            "--root",
            root.path().to_str().unwrap(),
            "--bogus",
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_jubarte"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(!output.stderr.is_empty());
    }
}

// Filesystem integration tests: observe the public resolved path, not merely
// successful startup. These need real OS canonicalization and symlink rules.
#[test]
fn mcp_protocol_resolve_root_normalizes_aliases() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("nested")).unwrap();
    let resolved = jubarte::mcp::resolve_root(&root.path().join("nested/..")).unwrap();
    assert_eq!(resolved, root.path().canonicalize().unwrap());
}

#[test]
fn mcp_protocol_resolve_root_refusal_kinds() {
    use std::io::{Error, ErrorKind};
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("file");
    std::fs::write(&file, b"data").unwrap();
    for (path, kind) in [
        (std::path::PathBuf::from("."), ErrorKind::InvalidInput),
        (root.path().join("missing"), ErrorKind::NotFound),
        (file, ErrorKind::InvalidInput),
    ] {
        let error = jubarte::mcp::resolve_root(&path).unwrap_err();
        assert_eq!(error.downcast_ref::<Error>().unwrap().kind(), kind);
    }
}

// Review of #327 (CodeRabbit): a session that fails to open its root
// changes nothing for the rest of the process; font-index writes stay on.
#[cfg(unix)]
#[test]
fn mcp_protocol_failed_startup_keeps_font_index_writes() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    // Mode 000: the root resolves, but `Root::open` cannot open it.
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = std::fs::read_dir(root.path()).is_err();
    let options = jubarte::mcp::ServeOptions {
        root: root.path().to_path_buf(),
    };
    let served = jubarte::mcp::serve_stdio(&options);
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    // A process that ignores directory modes (root) cannot run this case.
    if unreadable {
        assert!(served.is_err());
        assert!(!jubarte::convert::font_index_writes_disabled());
    }
}

#[cfg(unix)]
#[test]
fn mcp_protocol_resolve_root_symlink_and_loop() {
    let root = tempfile::tempdir().unwrap();
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    assert_eq!(
        jubarte::mcp::resolve_root(&alias).unwrap(),
        root.path().canonicalize().unwrap()
    );
    let cycle = root.path().join("cycle");
    std::os::unix::fs::symlink(&cycle, &cycle).unwrap();
    let expected = cycle.canonicalize().unwrap_err();
    let error = jubarte::mcp::resolve_root(&cycle).unwrap_err();
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        expected.kind()
    );
}

#[test]
fn mcp_protocol_timeout_still_rejects_bad_cli_limits() {
    let output = Command::new(env!("CARGO_BIN_EXE_jubarte"))
        .arg("--help")
        .env("JUBARTE_TIMEOUT", "soon")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("JUBARTE_TIMEOUT: 'soon'"));
    let mut server = Server::with_timeout("soon");
    assert_identity(
        &server.request(&modern("server/discover", "2026-07-28"))["result"],
        true,
    );
    server.eof();
}

#[path = "mcp/confinement.rs"]
mod confinement;

#[path = "mcp/tools.rs"]
mod tools;

#[path = "mcp/skills.rs"]
mod skills;

#[path = "mcp/ui.rs"]
mod ui;
