// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Black-box acceptance tests; the CLI is an independent process oracle.
use super::*;
const DATE: &str = "2026-01-01T00:00:00Z";
const NAMES: &[&str] = &[
    "docx_view",
    "docx_preview",
    "docx_image",
    "docx_read",
    "docx_edit_plan",
    "docx_compare",
    "docx_accept",
    "docx_reject",
    "docx_changes",
    "docx_comments",
    "docx_comments_list",
    "docx_validate",
    "docx_convert",
    "docx_diff",
    "docx_scrub",
    "docx_capabilities",
    "docx_doctor",
];

fn call(server: &mut Server, name: &str, args: Value) -> Value {
    let mut request = modern("tools/call", "2026-07-28");
    request["params"]["name"] = json!(name);
    request["params"]["arguments"] = args;
    let response = server.request(&request);
    assert!(response.get("error").is_none(), "{response}");
    let result = response["result"].clone();
    assert!(result["structuredContent"].is_object(), "{result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        result["structuredContent"]
    );
    if result["isError"] == true {
        let message = result["structuredContent"]["message"].as_str().unwrap();
        assert!(
            !message.contains("overwrite"),
            "MCP refusal offers unsupported option: {message}"
        );
        assert!(
            !message.contains("--force"),
            "MCP refusal offers unsupported option: {message}"
        );
    }
    let list = server.request(&modern("tools/list", "2026-07-28"));
    let tool = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap();
    jsonschema::validator_for(&tool["outputSchema"])
        .unwrap()
        .validate(&result["structuredContent"])
        .unwrap();
    result
}
fn ok(server: &mut Server, name: &str, args: Value) -> Value {
    let result = call(server, name, args);
    assert_eq!(result["isError"], false, "{result}");
    result["structuredContent"]["data"].clone()
}
fn refused(server: &mut Server, name: &str, args: Value, code: &str) {
    let result = call(server, name, args);
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(result["structuredContent"]["code"], code, "{result}");
}
fn cli(server: &Server, args: &[&str]) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_jubarte"))
        .current_dir(server._root.path())
        .args(args)
        .env("JUBARTE_FONT_INDEX", "off")
        .env("JUBARTE_SYSTEM_FONTS", "off")
        .env("JUBARTE_FONT_DIR", server._root.path().join("fonts"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn bytes(server: &Server, file: &str) -> Vec<u8> {
    std::fs::read(server._root.path().join(file)).unwrap()
}
fn fixture() -> Server {
    let server = Server::start();
    for (name, text) in [
        ("a.md", "Payment in 30 days.\n"),
        ("b.md", "Payment in 45 days.\n"),
    ] {
        std::fs::write(server._root.path().join(name), text).unwrap();
        cli(
            &server,
            &[
                "convert",
                name,
                "-o",
                &name.replace(".md", ".docx"),
                "--datetime",
                DATE,
            ],
        );
    }
    std::fs::write(server._root.path().join("bad.docx"), b"broken").unwrap();
    server
}
fn plan(server: &Server) -> Value {
    json!({"schema_version":1, "source_sha256":jubarte::inspect::source_sha256(&bytes(server,"a.docx")),
        "author":"Legal", "date":DATE, "operations":[{"kind":"replace","paragraph":"p0","find":"30","replacement":"45"}]})
}
fn jsonl(bytes: &[u8]) -> Value {
    json!(
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|s| !s.is_empty())
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    )
}
#[test]
fn mcp_tools_list_has_schemas_and_annotations() {
    let mut server = Server::start();
    let response = server.request(&modern("tools/list", "2026-07-28"));
    let tools = response["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), NAMES.len());
    for name in NAMES {
        let tool = tools.iter().find(|t| t["name"] == *name).unwrap();
        for key in ["inputSchema", "outputSchema"] {
            assert_eq!(
                tool[key]["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            );
            jsonschema::validator_for(&tool[key]).unwrap();
        }
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        let read_only = matches!(
            *name,
            "docx_read"
                | "docx_view"
                | "docx_preview"
                | "docx_image"
                | "docx_changes"
                | "docx_comments_list"
                | "docx_validate"
                | "docx_diff"
                | "docx_capabilities"
                | "docx_doctor"
        );
        assert_eq!(tool["annotations"]["readOnlyHint"], read_only);
        assert_eq!(tool["annotations"]["idempotentHint"], true);
    }
    server.eof();
}
#[test]
fn mcp_tools_stale_plan_writes_nothing() {
    let mut server = fixture();
    let mut plan = plan(&server);
    plan["source_sha256"] = json!("0".repeat(64));
    refused(
        &mut server,
        "docx_edit_plan",
        json!({"file":"a.docx","out":"new/out.docx","plan":plan}),
        "STALE_SOURCE",
    );
    assert!(!server._root.path().join("new").exists());
    server.eof();
}
#[test]
fn mcp_tools_valid_plan_round_trips() {
    let mut server = fixture();
    let plan = plan(&server);
    std::fs::write(server._root.path().join("plan.json"), plan.to_string()).unwrap();
    let dry = ok(
        &mut server,
        "docx_edit_plan",
        json!({"file":"a.docx","out":"dry.docx","plan":plan,"dry_run":true}),
    );
    assert_eq!(dry["dry_run"], true);
    assert!(!server._root.path().join("dry.docx").exists());
    ok(
        &mut server,
        "docx_edit_plan",
        json!({"file":"a.docx","out":"edit.docx","plan":plan}),
    );
    cli(
        &server,
        &["edit", "a.docx", "--plan", "plan.json", "-o", "cli.docx"],
    );
    assert_eq!(bytes(&server, "edit.docx"), bytes(&server, "cli.docx"));
    ok(
        &mut server,
        "docx_accept",
        json!({"file":"edit.docx","out":"clean.docx","all":true}),
    );
    let view = ok(&mut server, "docx_read", json!({"file":"clean.docx"}));
    assert!(
        view["markdown"]
            .as_str()
            .unwrap()
            .contains("Payment in 45 days.")
    );
    server.eof();
}
#[test]
fn mcp_tools_output_exists_refused() {
    let mut server = fixture();
    let original = bytes(&server, "a.docx");
    let plan = plan(&server);
    for (name, args) in [
        (
            "docx_accept",
            json!({"file":"b.docx","out":"a.docx","all":true}),
        ),
        (
            "docx_reject",
            json!({"file":"b.docx","out":"a.docx","all":true}),
        ),
        (
            "docx_compare",
            json!({"original":"a.docx","revised":"b.docx","out":"a.docx"}),
        ),
        (
            "docx_edit_plan",
            json!({"file":"a.docx","out":"a.docx","plan":plan}),
        ),
        (
            "docx_comments",
            json!({"file":"b.docx","out":"a.docx","action":"add","author":"Legal","paragraph":"p0","text":"Review"}),
        ),
        (
            "docx_convert",
            json!({"file":"b.md","out":"a.docx","to":"docx"}),
        ),
        ("docx_scrub", json!({"file":"b.docx","out":"a.docx"})),
    ] {
        let result = call(&mut server, name, args);
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(result["structuredContent"]["code"], "EXISTS");
        assert_eq!(
            result["structuredContent"]["message"],
            "a.docx exists; choose a new out path (this server never replaces files)"
        );
        assert_eq!(bytes(&server, "a.docx"), original);
    }
    server.eof();
}
#[test]
fn mcp_tools_escape_refused() {
    let mut server = fixture();
    refused(
        &mut server,
        "docx_read",
        json!({"file":"../a.docx"}),
        "PATH_REFUSED",
    );
    refused(
        &mut server,
        "docx_accept",
        json!({"file":"a.docx","out":"../escape.docx","all":true}),
        "PATH_REFUSED",
    );
    server.eof();
}
#[test]
fn mcp_tools_read_cli_parity() {
    let mut server = fixture();
    for (view, track) in [
        ("tracked", "all"),
        ("clean", "accept"),
        ("original", "reject"),
    ] {
        let got = ok(
            &mut server,
            "docx_read",
            json!({"file":"a.docx","view":view,"range":"p0"}),
        );
        assert_eq!(
            got["markdown"].as_str().unwrap().as_bytes(),
            cli(
                &server,
                &["read", "a.docx", "--track-changes", track, "-p", "p0"]
            )
        );
    }
    refused(
        &mut server,
        "docx_read",
        json!({"file":"bad.docx"}),
        "INVALID_DOCX",
    );
    server.eof();
}
#[test]
fn mcp_tools_compare_cli_parity() {
    let mut server = fixture();
    for mode in ["word", "word-windows"] {
        let out = format!("{mode}.docx");
        let oracle = format!("cli-{mode}.docx");
        ok(
            &mut server,
            "docx_compare",
            json!({"original":"a.docx","revised":"b.docx","out":out,"author":"Legal","datetime":DATE,"mode":mode}),
        );
        cli(
            &server,
            &[
                "compare",
                "a.docx",
                "b.docx",
                "-o",
                &oracle,
                "--author",
                "Legal",
                "--datetime",
                DATE,
                "--mode",
                mode,
            ],
        );
        assert_eq!(bytes(&server, &out), bytes(&server, &oracle));
    }
    refused(
        &mut server,
        "docx_compare",
        json!({"original":"bad.docx","revised":"b.docx","out":"bad-out.docx"}),
        "INVALID_DOCX",
    );
    server.eof();
}
#[test]
fn mcp_tools_resolution_and_lists_cli_parity() {
    let mut server = fixture();
    cli(
        &server,
        &[
            "compare",
            "a.docx",
            "b.docx",
            "-o",
            "r.docx",
            "--datetime",
            DATE,
        ],
    );
    for command in ["changes", "comments", "validate"] {
        let name = if command == "comments" {
            "docx_comments_list".to_string()
        } else {
            format!("docx_{command}")
        };
        let got = ok(&mut server, &name, json!({"file":"r.docx"}));
        assert_eq!(got, jsonl(&cli(&server, &[command, "r.docx", "--json"])));
        refused(
            &mut server,
            &name,
            json!({"file":"bad.docx"}),
            "INVALID_DOCX",
        );
    }
    for command in ["accept", "reject", "scrub"] {
        let name = format!("docx_{command}");
        let out = format!("{command}.docx");
        let oracle = format!("cli-{out}");
        ok(&mut server, &name, json!({"file":"r.docx","out":out}));
        cli(&server, &[command, "r.docx", "-o", &oracle]);
        assert_eq!(bytes(&server, &out), bytes(&server, &oracle));
        refused(
            &mut server,
            &name,
            json!({"file":"bad.docx","out":"bad-out.docx"}),
            "INVALID_DOCX",
        );
    }
    server.eof();
}
#[test]
fn mcp_tools_convert_cli_parity() {
    let mut server = fixture();
    // The harness turns the system fonts off: without the embedded faces a
    // render has no source, so only a build with them compares PDF and PNG.
    let formats: &[&str] = if cfg!(feature = "embedded-fonts") {
        &["pdf", "png", "md", "docx"]
    } else {
        &["md", "docx"]
    };
    for &to in formats {
        let out = format!("out.{to}");
        let oracle = format!("cli.{to}");
        let file = if to == "docx" { "a.md" } else { "a.docx" };
        let render = to == "pdf" || to == "png";
        let mut args = json!({"file":file,"out":out,"to":to,"datetime":DATE});
        if render {
            args["revisions"] = json!("word");
        }
        ok(&mut server, "docx_convert", args);
        let mut args = vec!["convert", file, "-o", &oracle, "--datetime", DATE];
        if render {
            args.extend(["--revisions", "word"]);
        }
        cli(&server, &args);
        let (out, oracle) = if to == "png" {
            ("out-page-01.png".to_string(), "cli-page-01.png".to_string())
        } else {
            (out, oracle)
        };
        assert_eq!(bytes(&server, &out), bytes(&server, &oracle), "{to}");
    }
    refused(
        &mut server,
        "docx_convert",
        json!({"file":"bad.docx","out":"bad.pdf","to":"pdf"}),
        "INVALID_DOCX",
    );
    server.eof();
}
#[test]
fn mcp_tools_diff_cli_parity() {
    let mut server = fixture();
    let got = ok(
        &mut server,
        "docx_diff",
        json!({"old":"a.docx","new":"b.docx","datetime":DATE}),
    );
    assert_eq!(
        got["diff"].as_str().unwrap().as_bytes(),
        cli(&server, &["diff", "a.docx", "b.docx", "--datetime", DATE])
    );
    refused(
        &mut server,
        "docx_diff",
        json!({"old":"bad.docx","new":"b.docx"}),
        "INVALID_DOCX",
    );
    server.eof();
}
#[test]
fn mcp_tools_capabilities_and_doctor_cli_parity() {
    let mut server = Server::start();
    for command in ["capabilities", "doctor"] {
        let name = format!("docx_{command}");
        let got = ok(&mut server, &name, json!({}));
        let expected: Value = serde_json::from_slice(&cli(&server, &[command, "--json"])).unwrap();
        assert_eq!(got, expected);
        refused(
            &mut server,
            &name,
            json!({"unexpected":true}),
            "INVALID_ARGUMENT",
        );
    }
    server.eof();
}
#[test]
fn mcp_tools_consulting_letter_end_to_end() {
    let mut server = Server::start();
    for file in ["original.docx", "revised.docx"] {
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples/adoption/08-accept-reject")
                .join(file),
            server._root.path().join(file),
        )
        .unwrap();
    }
    ok(
        &mut server,
        "docx_compare",
        json!({"original":"original.docx","revised":"revised.docx","out":"redline.docx","datetime":DATE}),
    );
    cli(
        &server,
        &[
            "compare",
            "original.docx",
            "revised.docx",
            "-o",
            "oracle.docx",
            "--datetime",
            DATE,
        ],
    );
    assert_eq!(
        bytes(&server, "redline.docx"),
        bytes(&server, "oracle.docx")
    );
    let changes = ok(&mut server, "docx_changes", json!({"file":"redline.docx"}));
    assert_eq!(
        changes,
        jsonl(&cli(&server, &["changes", "redline.docx", "--json"]))
    );
    ok(
        &mut server,
        "docx_accept",
        json!({"file":"redline.docx","out":"accepted.docx"}),
    );
    cli(
        &server,
        &["accept", "redline.docx", "-o", "cli-accepted.docx"],
    );
    assert_eq!(
        bytes(&server, "accepted.docx"),
        bytes(&server, "cli-accepted.docx")
    );
    assert_eq!(
        ok(
            &mut server,
            "docx_validate",
            json!({"file":"accepted.docx"})
        ),
        jsonl(&cli(&server, &["validate", "accepted.docx", "--json"]))
    );
    // The harness turns the system fonts off: only a build with the
    // embedded faces can draw the PDF (review of #327, CodeRabbit).
    #[cfg(feature = "embedded-fonts")]
    {
        ok(
            &mut server,
            "docx_convert",
            json!({"file":"accepted.docx","out":"accepted.pdf","to":"pdf","revisions":"word"}),
        );
        cli(
            &server,
            &[
                "convert",
                "accepted.docx",
                "-o",
                "cli-accepted.pdf",
                "--revisions",
                "word",
            ],
        );
        assert_eq!(
            bytes(&server, "accepted.pdf"),
            bytes(&server, "cli-accepted.pdf")
        );
    }
    server.eof();
}
#[test]
fn mcp_tools_comments_mutations_cli_parity() {
    let mut server = fixture();
    for (action, input, out, operation) in [
        (
            "add",
            "a.docx",
            "comment.docx",
            json!({"kind":"comment","paragraph":"p0","find":"30","text":"Review"}),
        ),
        (
            "reply",
            "comment.docx",
            "reply.docx",
            json!({"kind":"reply_comment","comment_id":"c0","text":"Agreed"}),
        ),
        (
            "resolve",
            "reply.docx",
            "resolved.docx",
            json!({"kind":"resolve_comment","comment_id":"c0"}),
        ),
    ] {
        let mut args =
            json!({"file":input,"out":out,"action":action,"author":"Legal","datetime":DATE});
        for (key, value) in operation.as_object().unwrap() {
            if key != "kind" {
                args[key] = value.clone();
            }
        }
        ok(&mut server, "docx_comments", args);
        let p = json!({"schema_version":1,"source_sha256":jubarte::inspect::source_sha256(&bytes(&server,input)),"author":"Legal","date":DATE,"existing_revisions":"keep","operations":[operation]});
        std::fs::write(server._root.path().join("comment-plan.json"), p.to_string()).unwrap();
        let oracle = format!("cli-{out}");
        cli(
            &server,
            &["edit", input, "--plan", "comment-plan.json", "-o", &oracle],
        );
        assert_eq!(bytes(&server, out), bytes(&server, &oracle));
    }
    let got = ok(
        &mut server,
        "docx_comments_list",
        json!({"file":"resolved.docx"}),
    );
    assert_eq!(
        got,
        jsonl(&cli(&server, &["comments", "resolved.docx", "--json"]))
    );
    refused(
        &mut server,
        "docx_comments",
        json!({"file":"a.docx","action":"reply","out":"bad-comment.docx","author":"Legal","comment_id":"c999","text":"Reply"}),
        "UNKNOWN_COMMENT",
    );
    server.eof();
}
#[test]
fn mcp_tools_font_index_is_never_written() {
    let mut server = fixture();
    ok(&mut server, "docx_doctor", json!({}));
    ok(&mut server, "docx_read", json!({"file":"a.docx"}));
    assert!(!server._root.path().join("font-index").exists());
    server.eof();
}
#[cfg(not(feature = "embedded-fonts"))]
#[test]
fn mcp_tools_slim_font_unavailable_writes_nothing() {
    let mut server = fixture();
    for to in ["pdf", "png"] {
        refused(
            &mut server,
            "docx_convert",
            json!({"file":"a.docx","out":format!("new/out.{to}"),"to":to}),
            "FONT_UNAVAILABLE",
        );
        assert!(!server._root.path().join("new").exists());
    }
    server.eof();
}
#[test]
fn mcp_tools_custom_palette_cli_parity() {
    let mut server = fixture();
    cli(
        &server,
        &[
            "compare",
            "a.docx",
            "b.docx",
            "-o",
            "tracked.docx",
            "--datetime",
            DATE,
        ],
    );
    refused(
        &mut server,
        "docx_convert",
        json!({"file":"tracked.docx","out":"missing.pdf","to":"pdf","revisions":"custom"}),
        "INVALID_ARGUMENT",
    );
    // Only a build with the embedded faces draws the PDF here; both
    // refusals above and below run in every build (review of #327).
    #[cfg(feature = "embedded-fonts")]
    {
        let palette = "inserted=#00FF00:double-underline";
        ok(
            &mut server,
            "docx_convert",
            json!({"file":"tracked.docx","out":"custom.pdf","to":"pdf","revisions":"custom","revision_palette":palette}),
        );
        cli(
            &server,
            &[
                "convert",
                "tracked.docx",
                "-o",
                "cli-custom.pdf",
                "--revisions",
                "custom",
                "--revision-palette",
                palette,
            ],
        );
        assert_eq!(
            bytes(&server, "custom.pdf"),
            bytes(&server, "cli-custom.pdf")
        );
    }
    refused(
        &mut server,
        "docx_convert",
        json!({"file":"tracked.docx","out":"bad.md","to":"md","revisions":"word"}),
        "INVALID_ARGUMENT",
    );
    server.eof();
}
// These are integration tests: the live clock and subprocess are intentional.
fn date_window() -> (String, String) {
    use jubarte::util::datetime::{civil_from_unix_secs, iso8601};
    let seconds = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    (
        iso8601(civil_from_unix_secs(seconds - 120)),
        iso8601(civil_from_unix_secs(seconds + 120)),
    )
}
fn assert_current_date(date: &str, window: &(String, String)) {
    assert_eq!(date.len(), 20, "whole-second UTC date: {date}");
    assert!(date.ends_with('Z'), "UTC date: {date}");
    assert!(
        date >= window.0.as_str() && date <= window.1.as_str(),
        "date {date} is outside call window {window:?}"
    );
}
fn assert_current_revisions(docx: &[u8], window: &(String, String)) {
    let changes = jubarte::changes::list_logical_changes(docx).unwrap();
    assert!(!changes.is_empty(), "fixture must produce revisions");
    for change in changes {
        assert_current_date(change.date.as_deref().expect("revision date"), window);
    }
}
#[test]
fn mcp_tools_compare_omitted_datetime_is_now() {
    let mut server = fixture();
    let window = date_window();
    ok(
        &mut server,
        "docx_compare",
        json!({"original":"a.docx","revised":"b.docx","out":"now.docx"}),
    );
    let output = bytes(&server, "now.docx");
    ok(
        &mut server,
        "docx_scrub",
        json!({"file":"now.docx","out":"scrubbed.docx"}),
    );
    let scrubbed = bytes(&server, "scrubbed.docx");
    server.eof();
    assert_current_revisions(&output, &window);
    assert_current_revisions(&scrubbed, &window);
    let dates = |docx: &[u8]| {
        jubarte::changes::list_logical_changes(docx)
            .unwrap()
            .into_iter()
            .map(|change| change.date)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        dates(&output),
        dates(&scrubbed),
        "scrub preserves revision dates"
    );
}
#[test]
fn mcp_tools_null_and_omitted_plan_date_is_now() {
    for null in [false, true] {
        let mut server = fixture();
        let mut plan = plan(&server);
        if null {
            plan["date"] = Value::Null;
        } else {
            plan.as_object_mut().unwrap().remove("date");
        }
        let window = date_window();
        ok(
            &mut server,
            "docx_edit_plan",
            json!({"file":"a.docx","out":"now.docx","plan":plan}),
        );
        let output = bytes(&server, "now.docx");
        server.eof();
        assert_current_revisions(&output, &window);
    }
}
#[test]
fn mcp_tools_comments_omitted_datetime_is_now() {
    let mut server = fixture();
    let window = date_window();
    ok(
        &mut server,
        "docx_comments",
        json!({"file":"a.docx","out":"comment.docx",
        "action":"add","author":"Legal","paragraph":"p0","text":"Review"}),
    );
    ok(
        &mut server,
        "docx_comments",
        json!({"file":"comment.docx","out":"reply.docx",
        "action":"reply","author":"Legal","comment_id":"c0","text":"Agreed"}),
    );
    let comments = ok(
        &mut server,
        "docx_comments_list",
        json!({"file":"reply.docx"}),
    );
    server.eof();
    let comments = comments.as_array().unwrap();
    assert_eq!(comments.len(), 2);
    for comment in comments {
        assert_current_date(comment["date"].as_str().unwrap(), &window);
    }
}
#[test]
fn mcp_tools_convert_omitted_datetime_is_now() {
    let mut server = fixture();
    std::fs::write(
        server._root.path().join("tracked.md"),
        "Payment in {~~30~>45~~} days.\n",
    )
    .unwrap();
    let window = date_window();
    ok(
        &mut server,
        "docx_convert",
        json!({"file":"tracked.md","out":"now.docx","to":"docx"}),
    );
    let output = bytes(&server, "now.docx");
    server.eof();
    assert_current_revisions(&output, &window);
}
#[test]
fn mcp_tools_diff_omitted_datetime_is_now() {
    let mut server = fixture();
    let window = date_window();
    let result = ok(
        &mut server,
        "docx_diff",
        json!({"old":"a.docx","new":"b.docx"}),
    );
    server.eof();
    let patch = result["diff"].as_str().unwrap();
    let dates: Vec<_> = patch
        .as_bytes()
        .windows(20)
        .filter_map(|bytes| {
            let date = std::str::from_utf8(bytes).ok()?;
            (date.ends_with('Z') && jubarte::util::datetime::parse_datetime(date).is_ok())
                .then_some(date)
        })
        .collect();
    assert!(
        !dates.is_empty(),
        "patch must contain attribution dates: {patch}"
    );
    for date in dates {
        assert_current_date(date, &window);
    }
}
#[test]
fn mcp_tools_markdown_images_stay_confined_and_match_cli() {
    use base64::Engine;
    let mut server = fixture();
    let png=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==").unwrap();
    std::fs::write(server._root.path().join("pixel.png"), png).unwrap();
    std::fs::write(
        server._root.path().join("image.md"),
        "![pixel](pixel.png)\n",
    )
    .unwrap();
    ok(
        &mut server,
        "docx_convert",
        json!({"file":"image.md","out":"image.docx","to":"docx","datetime":DATE}),
    );
    cli(
        &server,
        &[
            "convert",
            "image.md",
            "-o",
            "cli-image.docx",
            "--datetime",
            DATE,
        ],
    );
    assert!(
        bytes(&server, "image.docx") == bytes(&server, "cli-image.docx"),
        "local images must be loaded through Root"
    );
    std::fs::write(
        server._root.path().join("escape.md"),
        "![secret](../secret.png)\n",
    )
    .unwrap();
    refused(
        &mut server,
        "docx_convert",
        json!({"file":"escape.md","out":"escaped.docx","to":"docx"}),
        "PATH_REFUSED",
    );
    assert!(!server._root.path().join("escaped.docx").exists());
    server.eof();
}
#[test]
fn mcp_tools_tracked_projections_match_cli() {
    let mut server = fixture();
    cli(
        &server,
        &[
            "compare",
            "a.docx",
            "b.docx",
            "-o",
            "tracked.docx",
            "--datetime",
            DATE,
        ],
    );
    for (view, track) in [
        ("tracked", "all"),
        ("clean", "accept"),
        ("original", "reject"),
    ] {
        let got = ok(
            &mut server,
            "docx_read",
            json!({"file":"tracked.docx","view":view}),
        );
        assert_eq!(
            got["markdown"].as_str().unwrap().as_bytes(),
            cli(&server, &["read", "tracked.docx", "--track-changes", track])
        );
        let out = format!("{track}.md");
        let oracle = format!("cli-{out}");
        ok(
            &mut server,
            "docx_convert",
            json!({"file":"tracked.docx","to":"md","out":out,"track_changes":track}),
        );
        cli(
            &server,
            &[
                "convert",
                "tracked.docx",
                "-o",
                &oracle,
                "--track-changes",
                track,
            ],
        );
        assert!(
            bytes(&server, &out) == bytes(&server, &oracle),
            "{track} conversion must keep the original hash and revision clauses"
        );
    }
    server.eof();
}
#[test]
fn mcp_tools_bad_datetime_writes_nothing() {
    let mut server = fixture();
    for (name, args) in [
        (
            "docx_compare",
            json!({"original":"a.docx","revised":"b.docx","out":"date.docx","datetime":"nope"}),
        ),
        (
            "docx_diff",
            json!({"old":"a.docx","new":"b.docx","datetime":"nope"}),
        ),
        (
            "docx_convert",
            json!({"file":"a.md","out":"date.docx","to":"docx","datetime":"nope"}),
        ),
    ] {
        refused(&mut server, name, args, "INVALID_ARGUMENT");
    }
    assert!(!server._root.path().join("date.docx").exists());
    server.eof();
}
// The collision is found after rendering, so the slim harness, which has
// no face to render with, refuses with FONT_UNAVAILABLE first
// (`mcp_tools_slim_font_unavailable_writes_nothing` covers that).
#[cfg(feature = "embedded-fonts")]
#[test]
fn mcp_tools_png_existing_page_writes_nothing() {
    let mut server = fixture();
    std::fs::write(
        server._root.path().join("long.md"),
        "A paragraph for a multi-page document.\n\n".repeat(100),
    )
    .unwrap();
    cli(
        &server,
        &["convert", "long.md", "-o", "long.docx", "--datetime", DATE],
    );
    std::fs::write(server._root.path().join("pages-page-02.png"), b"preserved").unwrap();
    refused(
        &mut server,
        "docx_convert",
        json!({"file":"long.docx","out":"pages.png","to":"png","dpi":20}),
        "EXISTS",
    );
    assert!(!server._root.path().join("pages-page-01.png").exists());
    assert_eq!(bytes(&server, "pages-page-02.png"), b"preserved");
    server.eof();
}
#[test]
fn mcp_tools_large_input_refused() {
    let mut server = fixture();
    std::fs::File::create(server._root.path().join("large.docx"))
        .unwrap()
        .set_len(512 * 1024 * 1024 + 1)
        .unwrap();
    refused(
        &mut server,
        "docx_read",
        json!({"file":"large.docx"}),
        "TOO_LARGE",
    );
    server.eof();
}
#[test]
fn mcp_tools_markdown_to_markdown_cli_parity() {
    let mut server = fixture();
    ok(
        &mut server,
        "docx_convert",
        json!({"file":"a.md","out":"copy.md","to":"md"}),
    );
    cli(&server, &["convert", "a.md", "-o", "cli-copy.md"]);
    assert_eq!(bytes(&server, "copy.md"), bytes(&server, "cli-copy.md"));
    server.eof();
}
#[test]
fn mcp_tools_selected_ids_cli_parity() {
    let mut server = fixture();
    cli(
        &server,
        &[
            "compare",
            "a.docx",
            "b.docx",
            "-o",
            "tracked.docx",
            "--datetime",
            DATE,
        ],
    );
    let changes = ok(&mut server, "docx_changes", json!({"file":"tracked.docx"}));
    let id = changes[0]["id"].as_str().unwrap();
    for command in ["accept", "reject"] {
        let out = format!("selected-{command}.docx");
        let oracle = format!("cli-{out}");
        ok(
            &mut server,
            &format!("docx_{command}"),
            json!({"file":"tracked.docx","out":out,"ids":[id]}),
        );
        cli(
            &server,
            &[command, "tracked.docx", "-o", &oracle, "--id", id],
        );
        assert_eq!(bytes(&server, &out), bytes(&server, &oracle));
    }
    server.eof();
}
#[test]
fn mcp_tools_schemas_require_tool_specific_data() {
    let mut server = Server::start();
    let list = server.request(&modern("tools/list", "2026-07-28"));
    for tool in list["result"]["tools"].as_array().unwrap() {
        let invalid = json!({"ok":true,"code":"OK","message":"Completed","data":{},"outputs":[],"warnings":[],"durability_uncertain":false});
        assert!(
            !jsonschema::validator_for(&tool["outputSchema"])
                .unwrap()
                .is_valid(&invalid),
            "{} must describe success data",
            tool["name"]
        );
    }
    server.eof();
}
#[test]
fn mcp_tools_markdown_compare_images_match_cli() {
    use base64::Engine;
    let mut server = fixture();
    let png=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==").unwrap();
    std::fs::write(server._root.path().join("pixel.png"), png).unwrap();
    std::fs::write(
        server._root.path().join("before.md"),
        "Before\n\n![pixel](pixel.png)\n",
    )
    .unwrap();
    std::fs::write(
        server._root.path().join("after.md"),
        "After\n\n![pixel](pixel.png)\n",
    )
    .unwrap();
    ok(
        &mut server,
        "docx_compare",
        json!({"original":"before.md","revised":"after.md","out":"images.docx","datetime":DATE}),
    );
    cli(
        &server,
        &[
            "compare",
            "before.md",
            "after.md",
            "-o",
            "cli-images.docx",
            "--datetime",
            DATE,
        ],
    );
    assert!(
        bytes(&server, "images.docx") == bytes(&server, "cli-images.docx"),
        "comparison must retain local images"
    );
    server.eof();
}
#[test]
fn mcp_tools_invalid_options_write_nothing() {
    let mut server = fixture();
    for (name, args) in [
        ("docx_read", json!({"file":"a.docx","range":"not-an-id"})),
        (
            "docx_edit_plan",
            json!({"file":"a.docx","out":"refused.docx","plan":{"schema_version":1,"author":"Legal","operations":[]}}),
        ),
        ("docx_edit_plan", json!({"file":"a.docx","plan":{}})),
        (
            "docx_accept",
            json!({"file":"a.docx","out":"refused.docx","ids":[]}),
        ),
        (
            "docx_accept",
            json!({"file":"a.docx","out":"refused.docx","ids":["r0"],"all":true}),
        ),
        (
            "docx_reject",
            json!({"file":"a.docx","out":"refused.docx","all":false}),
        ),
        (
            "docx_reject",
            json!({"file":"a.docx","out":"refused.docx","ids":["not-a-change"]}),
        ),
        (
            "docx_comments",
            json!({"file":"a.docx","action":"list","text":"ignored?"}),
        ),
        (
            "docx_comments",
            json!({"file":"a.docx","action":"add","author":"Legal","paragraph":"p0","text":"hello"}),
        ),
        (
            "docx_comments",
            json!({"file":"a.docx","action":"add","out":"refused.docx","paragraph":"p0","text":"hello"}),
        ),
        (
            "docx_comments",
            json!({"file":"a.docx","action":"resolve","out":"refused.docx","author":"Legal"}),
        ),
        (
            "docx_convert",
            json!({"file":"a.docx","out":"refused.pdf","to":"pdf","dpi":0}),
        ),
        (
            "docx_convert",
            json!({"file":"a.docx","out":"refused.pdf","to":"pdf","dpi":1201}),
        ),
        (
            "docx_convert",
            json!({"file":"a.docx","out":"refused.pdf","to":"pdf","revision_palette":"inserted=#FFFFFF"}),
        ),
        (
            "docx_compare",
            json!({"original":"a.docx","revised":"b.docx","out":"refused.docx","mode":"unknown"}),
        ),
    ] {
        refused(&mut server, name, args, "INVALID_ARGUMENT");
    }
    for out in ["refused.docx", "refused.pdf"] {
        assert!(!server._root.path().join(out).exists());
    }
    server.eof();
}

#[test]
fn mcp_tools_changes_author_cli_parity() {
    let mut server = fixture();
    for (input, output, author, find, replacement) in [
        ("a.docx", "ann.docx", "Ann", "30", "45"),
        ("ann.docx", "both.docx", "Bob", "Payment", "Invoice"),
    ] {
        let p = json!({"schema_version":1,"source_sha256":jubarte::inspect::source_sha256(&bytes(&server,input)),"author":author,"date":DATE,"existing_revisions":"keep","operations":[{"kind":"replace","paragraph":"p0","find":find,"replacement":replacement}]});
        std::fs::write(server._root.path().join("authors.json"), p.to_string()).unwrap();
        cli(
            &server,
            &["edit", input, "--plan", "authors.json", "-o", output],
        );
    }
    let all = jsonl(&cli(&server, &["changes", "both.docx", "--json"]));
    for author in ["Ann", "Bob"] {
        assert!(
            all.as_array()
                .unwrap()
                .iter()
                .any(|r| r["author"] == author)
        );
    }
    for authors in [
        vec!["Ann"],
        vec!["Bob"],
        vec!["Ann", "Bob"],
        vec!["Missing"],
        vec!["ann"],
        vec![],
    ] {
        let mut args = vec!["changes", "both.docx", "--json"];
        for author in &authors {
            args.extend(["--author", author]);
        }
        let expected = jsonl(&cli(&server, &args));
        let got = ok(
            &mut server,
            "docx_changes",
            json!({"file":"both.docx","author":authors}),
        );
        assert_eq!(got, expected, "{authors:?}");
    }
    assert_eq!(
        ok(&mut server, "docx_changes", json!({"file":"both.docx"})),
        all
    );
    let list = server.request(&modern("tools/list", "2026-07-28"));
    let tool = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "docx_changes")
        .unwrap();
    let validator = jsonschema::validator_for(&tool["inputSchema"]).unwrap();
    assert!(validator.is_valid(&json!({"file":"both.docx","author":["Ann","Bob"]})));
    assert!(!validator.is_valid(&json!({"file":"both.docx","author":"Ann"})));
    server.eof();
}

fn comment_thread(server: &Server) {
    for (input, output, author, date, operation) in [
        (
            "a.docx",
            "comment.docx",
            "Ann",
            DATE,
            json!({"kind":"comment","paragraph":"p0","find":"30","text":"Review"}),
        ),
        (
            "comment.docx",
            "thread.docx",
            "Bob",
            "2026-01-02T00:00:00Z",
            json!({"kind":"reply_comment","comment_id":"c0","text":"Agreed"}),
        ),
    ] {
        let p = json!({"schema_version":1,"source_sha256":jubarte::inspect::source_sha256(&bytes(server,input)),"author":author,"date":date,"existing_revisions":"keep","operations":[operation]});
        std::fs::write(server._root.path().join("thread.json"), p.to_string()).unwrap();
        cli(
            server,
            &["edit", input, "--plan", "thread.json", "-o", output],
        );
    }
}

#[test]
fn mcp_tools_comments_latest_cli_parity() {
    let mut server = fixture();
    comment_thread(&server);
    let all = jsonl(&cli(&server, &["comments", "thread.docx", "--json"]));
    assert_eq!(all.as_array().unwrap().len(), 2);
    for latest in [true, false] {
        for author in [None, Some("Ann"), Some("Bob"), Some("Missing")] {
            let mut args = vec!["comments", "thread.docx", "--json"];
            if latest {
                args.push("--latest");
            }
            if let Some(author) = author {
                args.extend(["--author", author]);
            }
            let expected = jsonl(&cli(&server, &args));
            if latest && author.is_none() {
                assert_eq!(expected.as_array().unwrap().len(), 1);
                assert_eq!(expected[0]["author"], "Bob");
            }
            let got = ok(
                &mut server,
                "docx_comments_list",
                json!({"file":"thread.docx","latest":latest,"author":author}),
            );
            assert_eq!(got, expected, "latest={latest} author={author:?}");
        }
    }
    assert_eq!(
        ok(
            &mut server,
            "docx_comments_list",
            json!({"file":"thread.docx"})
        ),
        all
    );
    server.eof();
}

#[test]
fn mcp_tools_comment_ids_cli_parity() {
    let mut server = fixture();
    comment_thread(&server);
    let listed = ok(
        &mut server,
        "docx_comments_list",
        json!({"file":"thread.docx"}),
    );
    assert_eq!(
        listed,
        jsonl(&cli(&server, &["comments", "thread.docx", "--json"]))
    );
    for record in listed.as_array().unwrap() {
        for (index, id) in [
            record["id"].clone(),
            json!(record["id"].to_string()),
            record["ref"].clone(),
        ]
        .into_iter()
        .enumerate()
        {
            for action in ["reply", "resolve"] {
                let out = format!("{action}-{}-{index}.docx", record["id"]);
                let oracle = format!("cli-{out}");
                let mut operation =
                    json!({"kind":format!("{action}_comment"),"comment_id":record["ref"]});
                if action == "reply" {
                    operation["text"] = json!("Agreed");
                }
                let p = json!({"schema_version":1,"source_sha256":jubarte::inspect::source_sha256(&bytes(&server,"thread.docx")),"author":"Legal","date":DATE,"existing_revisions":"keep","operations":[operation]});
                std::fs::write(server._root.path().join("id-plan.json"), p.to_string()).unwrap();
                cli(
                    &server,
                    &[
                        "edit",
                        "thread.docx",
                        "--plan",
                        "id-plan.json",
                        "-o",
                        &oracle,
                    ],
                );
                let mut args = json!({"file":"thread.docx","out":out,"action":action,"author":"Legal","datetime":DATE,"comment_id":id});
                if action == "reply" {
                    args["text"] = json!("Agreed");
                }
                ok(&mut server, "docx_comments", args);
                assert_eq!(bytes(&server, &out), bytes(&server, &oracle));
            }
        }
    }
    for id in [json!(-1), json!(4294967296_u64), json!(0.5), json!(true)] {
        refused(
            &mut server,
            "docx_comments",
            json!({"file":"thread.docx","action":"resolve","out":"invalid-id.docx","author":"Legal","comment_id":id}),
            "INVALID_ARGUMENT",
        );
        assert!(!server._root.path().join("invalid-id.docx").exists());
    }
    server.eof();
}

#[test]
fn mcp_tools_comment_list_schema_requires_ref() {
    let mut server = fixture();
    comment_thread(&server);
    let result = call(
        &mut server,
        "docx_comments_list",
        json!({"file":"thread.docx"}),
    );
    let list = server.request(&modern("tools/list", "2026-07-28"));
    let tool = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "docx_comments_list")
        .unwrap();
    let mut missing_ref = result["structuredContent"].clone();
    missing_ref["data"][0]
        .as_object_mut()
        .unwrap()
        .remove("ref");
    assert!(
        !jsonschema::validator_for(&tool["outputSchema"])
            .unwrap()
            .is_valid(&missing_ref),
        "comment records must require ref"
    );
    assert!(tool["description"].as_str().unwrap().contains("cN"));
    server.eof();
}

#[test]
fn mcp_tools_comments_list_is_read_only_cli_parity() {
    let mut server = fixture();
    comment_thread(&server);
    let before = bytes(&server, "thread.docx");
    let expected = jsonl(&cli(
        &server,
        &[
            "comments",
            "thread.docx",
            "--json",
            "--author",
            "Ann",
            "--latest",
        ],
    ));
    for _ in 0..2 {
        let result = call(
            &mut server,
            "docx_comments_list",
            json!({"file":"thread.docx","author":"Ann","latest":true}),
        );
        assert_eq!(result["isError"], false);
        assert_eq!(result["structuredContent"]["outputs"], json!([]));
        assert_eq!(result["structuredContent"]["data"], expected);
        assert_eq!(bytes(&server, "thread.docx"), before);
    }
    let list = server.request(&modern("tools/list", "2026-07-28"));
    let tools = list["result"]["tools"].as_array().unwrap();
    let reader = tools
        .iter()
        .find(|t| t["name"] == "docx_comments_list")
        .unwrap();
    let writer = tools.iter().find(|t| t["name"] == "docx_comments").unwrap();
    assert_eq!(reader["annotations"]["readOnlyHint"], true);
    assert_eq!(reader["annotations"]["idempotentHint"], true);
    assert_eq!(writer["annotations"]["readOnlyHint"], false);
    let reader_schema = jsonschema::validator_for(&reader["inputSchema"]).unwrap();
    let writer_schema = jsonschema::validator_for(&writer["inputSchema"]).unwrap();
    for args in [
        json!({"file":"thread.docx","out":"no.docx"}),
        json!({"file":"thread.docx","action":"add","text":"Review"}),
    ] {
        assert!(!reader_schema.is_valid(&args));
        refused(&mut server, "docx_comments_list", args, "INVALID_ARGUMENT");
    }
    for args in [
        json!({"file":"thread.docx"}),
        json!({"file":"thread.docx","action":"list"}),
        json!({"file":"thread.docx","action":"resolve","out":"no.docx","author":"Ann","comment_id":0,"latest":true}),
    ] {
        assert!(!writer_schema.is_valid(&args));
        refused(&mut server, "docx_comments", args, "INVALID_ARGUMENT");
    }
    assert!(!server._root.path().join("no.docx").exists());
    server.eof();
}

// Review of #291 (CodeAnt): MCP reads a file as Markdown by the CLI's
// extension set, case-insensitively, so `Draft.MD` and `.mkd` are text.
#[test]
fn mcp_tools_markdown_extensions_match_the_cli() {
    let mut server = fixture();
    std::fs::write(
        server._root.path().join("Draft.MD"),
        "Payment in 30 days.\n",
    )
    .unwrap();
    std::fs::write(
        server._root.path().join("next.mkd"),
        "Payment in 45 days.\n",
    )
    .unwrap();
    let got = ok(
        &mut server,
        "docx_diff",
        json!({"old":"Draft.MD","new":"next.mkd","datetime":DATE}),
    );
    assert_eq!(
        got["diff"].as_str().unwrap().as_bytes(),
        cli(
            &server,
            &["diff", "Draft.MD", "next.mkd", "--datetime", DATE]
        )
    );
}

// Review of #291 (CodeAnt): docx_comments checks its datetime up front,
// as docx_convert and docx_settings do.
#[test]
fn mcp_tools_comments_refuse_a_malformed_datetime() {
    let mut server = fixture();
    refused(
        &mut server,
        "docx_comments",
        json!({"file":"a.docx","out":"c.docx","action":"add","author":"Legal","paragraph":"p0","text":"Review","datetime":"yesterday"}),
        "INVALID_ARGUMENT",
    );
    assert!(!server._root.path().join("c.docx").exists());
}

// Review of #291 (CodeAnt): every docx_comments action needs out and
// author, so the schema says so.
#[test]
fn mcp_tools_comments_schema_requires_out_and_author() {
    let mut server = Server::start();
    let tools = server.request(&modern("tools/list", "2026-07-28"));
    let tool = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "docx_comments")
        .expect("docx_comments is listed")
        .clone();
    let required: Vec<&str> = tool["inputSchema"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for field in ["file", "action", "out", "author"] {
        assert!(
            required.contains(&field),
            "{field} is required: {required:?}"
        );
    }
}

/// `docx` with every `w:author` attribute of `word/document.xml` removed.
fn without_authors(docx: &[u8]) -> Vec<u8> {
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name == "word/document.xml" {
            let mut xml = String::from_utf8(data).unwrap();
            while let Some(at) = xml.find(" w:author=\"") {
                let end = xml[at + 11..].find('"').unwrap() + at + 12;
                xml.replace_range(at..end, "");
            }
            data = xml.into_bytes();
        }
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

// Review of #327 (CodeRabbit): a revision without `w:author` lists with no
// author, and the success schema accepts that listing.
#[test]
fn mcp_tools_changes_without_an_author_match_the_schema() {
    let mut server = fixture();
    cli(
        &server,
        &[
            "compare",
            "a.docx",
            "b.docx",
            "-o",
            "tracked.docx",
            "--datetime",
            DATE,
        ],
    );
    std::fs::write(
        server._root.path().join("anonymous.docx"),
        without_authors(&bytes(&server, "tracked.docx")),
    )
    .unwrap();
    let changes = ok(
        &mut server,
        "docx_changes",
        json!({"file":"anonymous.docx"}),
    );
    let changes = changes.as_array().unwrap();
    assert!(!changes.is_empty());
    assert!(
        changes.iter().all(|c| c.get("author").is_none()),
        "{changes:?}"
    );
    server.eof();
}

// Review of #327 (CodeRabbit): a picture the Markdown writer cannot decode
// is written as its alt text, and the result says so, as the CLI does.
#[test]
fn mcp_tools_markdown_image_fallback_warns() {
    let mut server = fixture();
    std::fs::write(server._root.path().join("broken.png"), b"not a picture").unwrap();
    std::fs::write(
        server._root.path().join("broken.md"),
        "![logo](broken.png)\n",
    )
    .unwrap();
    let result = call(
        &mut server,
        "docx_convert",
        json!({"file":"broken.md","out":"broken.docx","to":"docx","datetime":DATE}),
    );
    assert_eq!(result["isError"], false, "{result}");
    let warnings = result["structuredContent"]["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains("broken.png")),
        "{result}"
    );
    server.eof();
}
