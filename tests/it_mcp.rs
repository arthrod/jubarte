// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Subprocess integration tests: deliberately independent of rmcp wire types.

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
}

impl Server {
    fn start() -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_jubarte"))
            .args(["mcp", "--root"])
            .arg(root.path())
            .env_remove("JUBARTE_TIMEOUT")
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
        }
    }

    fn send(&mut self, request: &Value) {
        writeln!(self.stdin.as_mut().unwrap(), "{request}").unwrap();
    }

    fn request(&mut self, request: &Value) -> Value {
        self.send(request);
        let response = self
            .lines
            .recv_timeout(Duration::from_secs(10))
            .expect("server must answer within 10 s")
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
        assert_eq!(response["result"][key], json!([]));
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
    assert_eq!(response["result"]["tools"], json!([]));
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
    assert!(String::from_utf8_lossy(&output.stderr).contains("--root"));
}

fn root_output(root: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jubarte"))
        .args(["mcp", "--root"])
        .arg(root)
        .env_remove("JUBARTE_TIMEOUT")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn assert_root_refused(root: &std::path::Path) {
    let output = root_output(root);
    assert!(!output.status.success(), "invalid root accepted: {root:?}");
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("MCP root"));
}

#[test]
fn mcp_protocol_root_missing_directory_is_refused() {
    let root = tempfile::tempdir().unwrap();
    assert_root_refused(&root.path().join("missing"));
}

#[test]
fn mcp_protocol_root_file_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("file");
    std::fs::write(&file, b"not a directory").unwrap();
    assert_root_refused(&file);
}

#[test]
fn mcp_protocol_root_relative_directory_is_refused() {
    assert_root_refused(std::path::Path::new("."));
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
