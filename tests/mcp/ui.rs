// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Actual stdio contract for the unchanged MCP Apps card.
use super::{Server, modern};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const URI: &str = "ui://jubarte/document.html";
const PIN: &str = "1962218428215a16eaf1ca874c1d930a2e53f47a2cd3884d6aa17dfcd879b8b0";

fn start(legacy: bool) -> Server {
    let mut server = Server::start();
    if legacy {
        let response = server.request(&json!({"jsonrpc":"2.0","method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"ui-test","version":"1"}
        }}));
        assert!(response.get("error").is_none(), "{response}");
        server.send(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    }
    server
}
fn request(server: &mut Server, legacy: bool, method: &str, params: Value) -> Value {
    let mut message = if legacy {
        json!({"jsonrpc":"2.0","method":method,"params":{}})
    } else {
        modern(method, "2026-07-28")
    };
    let Value::Object(params) = params else {
        panic!("object parameters required")
    };
    message["params"].as_object_mut().unwrap().extend(params);
    server.request(&message)
}

#[test]
fn mcp_ui_resource_pin_both_protocols() {
    for legacy in [false, true] {
        let mut server = start(legacy);
        let response = request(&mut server, legacy, "resources/read", json!({"uri":URI}));
        assert!(
            response.get("error").is_none(),
            "card resource missing: {response}"
        );
        let content = &response["result"]["contents"][0];
        assert_eq!(content["mimeType"], "text/html;profile=mcp-app");
        let bytes = content["text"].as_str().unwrap().as_bytes();
        assert_eq!(bytes.len(), 3_504_444);
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(digest, PIN);
        assert_eq!(content["_meta"]["ui"]["prefersBorder"], true);
        let list = request(&mut server, legacy, "resources/list", json!({}));
        assert!(
            list["result"]["resources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["uri"] == URI && r["mimeType"] == "text/html;profile=mcp-app")
        );
        let skill = request(
            &mut server,
            legacy,
            "skills/get",
            json!({"uri":"skill://jubarte/SKILL.md"}),
        );
        assert!(!skill.to_string().contains("ui://"));
        server.eof();
    }
}
