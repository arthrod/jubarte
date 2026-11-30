// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Integration checks against the actual stdio binary, independent of rmcp types.
use super::{Server, modern};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

const ROOT: &str = "skill://jubarte";
const SKILL: &str = "skill://jubarte/SKILL.md";

fn digest(bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("sha256:{hex}")
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, result: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            assert!(!entry.file_type().unwrap().is_symlink(), "skill symlink");
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, result);
            } else {
                result.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace('\\', "/"),
                    std::fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}

fn source_files() -> BTreeMap<String, Vec<u8>> {
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("skills/jubarte"))
}

/// The `description` of SKILL.md's frontmatter as a YAML parser reads it:
/// a quoted scalar compares by its value (review of #327, CodeRabbit).
fn frontmatter_description(skill: &[u8]) -> String {
    use saphyr::LoadableYamlNode;
    let text = std::str::from_utf8(skill).unwrap().replace("\r\n", "\n");
    let frontmatter = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(yaml, _)| yaml)
        .expect("SKILL.md frontmatter");
    let documents = saphyr::Yaml::load_from_str(frontmatter).expect("frontmatter is YAML");
    documents[0]["description"]
        .as_str()
        .expect("a string description")
        .to_string()
}

/// The entries `resources/directory/read` lists for `references`: each
/// Markdown file directly in it, and one folder entry for each folder
/// under it, in URI order (review of #327, CodeRabbit).
fn references_listing() -> Vec<Value> {
    let mut entries = BTreeMap::new();
    for (path, bytes) in source_files() {
        let Some(rest) = path.strip_prefix("references/") else {
            continue;
        };
        match rest.split_once('/') {
            Some((folder, _)) => {
                let uri = format!("{ROOT}/references/{folder}");
                entries.insert(
                    uri.clone(),
                    json!({"uri":uri,"name":folder,"mimeType":"inode/directory"}),
                );
            }
            None => {
                let uri = format!("{ROOT}/{path}");
                entries.insert(
                    uri.clone(),
                    json!({"uri":uri,"name":rest,"mimeType":"text/markdown","size":bytes.len()}),
                );
            }
        }
    }
    entries.into_values().collect()
}

fn call(server: &mut Server, legacy: bool, method: &str, params: Value) -> Value {
    let Value::Object(params) = params else {
        panic!("test request params must be an object");
    };
    let mut request = if legacy {
        json!({"jsonrpc":"2.0", "method":method, "params":{}})
    } else {
        modern(method, "2026-07-28")
    };
    request["params"].as_object_mut().unwrap().extend(params);
    server.request(&request)
}

fn start(legacy: bool) -> Server {
    let mut server = Server::start();
    if legacy {
        let response = server.request(&json!({"jsonrpc":"2.0", "method":"initialize", "params":{
            "protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"skill-test", "version":"1"}
        }}));
        assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
        server.send(&json!({"jsonrpc":"2.0", "method":"notifications/initialized"}));
    }
    server
}

fn cache(result: &Value, legacy: bool) {
    if legacy {
        for key in ["resultType", "ttlMs", "cacheScope"] {
            assert!(result.get(key).is_none(), "{result}");
        }
    } else {
        assert_eq!(result["resultType"], "complete", "{result}");
        assert_eq!(result["ttlMs"], 300000, "{result}");
        assert_eq!(result["cacheScope"], "public", "{result}");
    }
    assert!(result.get("nextCursor").is_none());
}

fn manifests(legacy: bool) {
    let mut server = start(legacy);
    // On modern peers skills/list is deliberately the first (direct) request.
    let listed = call(&mut server, legacy, "skills/list", json!({}));
    let skills = listed["result"]["skills"]
        .as_array()
        .expect("skills/list must succeed");
    assert_eq!(skills.len(), 1);
    cache(&listed["result"], legacy);
    let skill = &skills[0];
    assert_eq!(skill["uri"], SKILL);
    assert_eq!(
        skill["frontmatter"]["metadata"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(skill["frontmatter"]["name"], "jubarte");
    let resources = call(&mut server, legacy, "resources/list", json!({}));
    let entries = resources["result"]["resources"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["uri"], SKILL);
    assert_eq!(entries[0]["name"], skill["frontmatter"]["name"]);
    assert_eq!(
        entries[0]["description"],
        skill["frontmatter"]["description"]
    );
    assert_eq!(entries[0]["mimeType"], "text/markdown");
    assert_eq!(entries[0]["size"], source_files()["SKILL.md"].len());
    cache(&resources["result"], legacy);
    let disk = source_files();
    assert_eq!(
        skill["frontmatter"]["description"],
        frontmatter_description(&disk["SKILL.md"])
    );
    let entries = skill["resources"].as_array().unwrap();
    assert_eq!(entries.len(), disk.len());
    for (entry, (path, bytes)) in entries.iter().zip(&disk) {
        assert_eq!(entry["uri"], format!("{ROOT}/{path}"));
        assert!(path == "SKILL.md" || path.starts_with("references/"));
        assert!(path.ends_with(".md"), "executable or non-text file: {path}");
        assert!(!entry["uri"].as_str().unwrap().starts_with("ui://"));
        assert_eq!(entry["size"], bytes.len());
        assert_eq!(entry["digest"], digest(bytes));
    }
    let got = call(&mut server, legacy, "skills/get", json!({"uri":SKILL}));
    assert_eq!(got["result"]["skill"], *skill);
    cache(&got["result"], legacy);
    assert_eq!(
        call(&mut server, legacy, "skills/list", json!({}))["result"],
        listed["result"]
    );
    server.eof();
}

fn resources(legacy: bool) {
    let mut server = start(legacy);
    for (path, bytes) in source_files() {
        let uri = format!("{ROOT}/{path}");
        let read = call(&mut server, legacy, "resources/read", json!({"uri":uri}));
        let contents = read["result"]["contents"]
            .as_array()
            .expect("resource must exist");
        assert_eq!(contents.len(), 1);
        assert_eq!(contents[0]["uri"], uri);
        assert_eq!(contents[0]["mimeType"], "text/markdown");
        let actual = contents[0]["text"].as_str().unwrap().as_bytes();
        assert_eq!(actual, bytes);
        let got = call(&mut server, legacy, "skills/get", json!({"uri":SKILL}));
        let listed = call(&mut server, legacy, "skills/list", json!({}));
        for manifest in [&got["result"]["skill"], &listed["result"]["skills"][0]] {
            let entry = manifest["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["uri"] == uri)
                .unwrap();
            assert_eq!(entry["digest"], digest(actual));
            assert_eq!(entry["size"], actual.len());
        }
        cache(&read["result"], legacy);
    }
    server.eof();
}

fn directories(legacy: bool) {
    let mut server = start(legacy);
    let skill = call(&mut server, legacy, "skills/get", json!({"uri":SKILL}));
    {
        let read = call(
            &mut server,
            legacy,
            "resources/directory/read",
            json!({"uri":ROOT}),
        );
        assert_eq!(
            read["result"]["resources"],
            json!([
                {"uri":SKILL,"name":"jubarte","description":skill["result"]["skill"]["frontmatter"]["description"],"mimeType":"text/markdown","size":source_files()["SKILL.md"].len()},
                {"uri":"skill://jubarte/references","name":"references","mimeType":"inode/directory"}
            ])
        );
        cache(&read["result"], legacy);
        let read = call(
            &mut server,
            legacy,
            "resources/directory/read",
            json!({"uri":format!("{ROOT}/references")}),
        );
        assert_eq!(read["result"]["resources"], json!(references_listing()));
        cache(&read["result"], legacy);
    }
    server.eof();
}

fn unknown(legacy: bool) {
    let mut server = start(legacy);
    for method in ["skills/get", "resources/read", "resources/directory/read"] {
        for uri in [
            "skill://jubarte/",
            "skill://jubarte/references/",
            "skill://missing/SKILL.md",
            "skill://jubarte/missing.md",
            "ui://jubarte/missing.html",
            "skill://jubarte/../SKILL.md",
            "skill://jubarte/%2e%2e/SKILL.md",
            "file:///etc/passwd",
            "skill://jubarte/SKILL.md?x",
            "skill://jubarte/SKILL.md#x",
        ] {
            let result = call(&mut server, legacy, method, json!({"uri":uri}));
            assert_eq!(result["error"]["code"], -32602, "{method} {uri}: {result}");
        }
    }
    for (method, uri) in [
        ("resources/read", ROOT),
        ("skills/get", "ui://jubarte/document.html"),
        ("resources/directory/read", "ui://jubarte/document.html"),
        ("resources/directory/read", SKILL),
        ("skills/get", "skill://jubarte/references/commands.md"),
    ] {
        let result = call(&mut server, legacy, method, json!({"uri":uri}));
        assert_eq!(result["error"]["code"], -32602, "{result}");
    }
    server.eof();
}

fn capabilities(legacy: bool) {
    let mut server = Server::start();
    let response = if legacy {
        server.request(&json!({"jsonrpc":"2.0", "method":"initialize", "params":{
            "protocolVersion":"2025-11-25", "capabilities":{}, "clientInfo":{"name":"skill-test","version":"1"}
        }}))
    } else {
        server.request(&modern("server/discover", "2026-07-28"))
    };
    assert_eq!(
        response["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/skills"]["directoryRead"],
        true
    );
    assert!(response["result"]["capabilities"]["resources"].is_object());
    if legacy {
        server.send(&json!({"jsonrpc":"2.0", "method":"notifications/initialized"}));
    }
    let response = call(&mut server, legacy, "skills/list", json!({}));
    assert_eq!(response["result"]["skills"][0]["uri"], SKILL);
    server.eof();
}

#[test]
fn mcp_skills_package_copy_matches_source() {
    let copy = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/jubarte-mcp/skill/jubarte");
    assert!(
        copy.is_dir(),
        "published crate needs an embedded skill copy"
    );
    assert_eq!(files(&copy), source_files());
}

#[test]
fn mcp_skills_modern_manifests() {
    manifests(false);
}
#[test]
fn mcp_skills_legacy_manifests() {
    manifests(true);
}
#[test]
fn mcp_skills_modern_resources() {
    resources(false);
}
#[test]
fn mcp_skills_legacy_resources() {
    resources(true);
}
#[test]
fn mcp_skills_modern_directories() {
    directories(false);
}
#[test]
fn mcp_skills_legacy_directories() {
    directories(true);
}
#[test]
fn mcp_skills_modern_unknown() {
    unknown(false);
}
#[test]
fn mcp_skills_legacy_unknown() {
    unknown(true);
}
#[test]
fn mcp_skills_modern_capabilities() {
    capabilities(false);
}
#[test]
fn mcp_skills_legacy_capabilities() {
    capabilities(true);
}

#[test]
fn mcp_skills_malformed_params_are_invalid_params() {
    for legacy in [false, true] {
        let mut server = start(legacy);
        for method in ["skills/get", "resources/read", "resources/directory/read"] {
            for params in [json!({}), json!({"uri":5}), json!({"uri":null})] {
                let response = call(&mut server, legacy, method, params);
                assert_eq!(response["error"]["code"], -32602, "{method}: {response}");
            }
        }
        let response = call(&mut server, legacy, "unknown/method", json!({}));
        assert_eq!(response["error"]["code"], -32601);
        server.eof();
    }
}
