// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Black-box acceptance tests; the CLI is an independent process oracle.
use super::*;
const DATE: &str = "2026-01-01T00:00:00Z";
const NAMES: &[&str] = &[
    "docx_read", "docx_edit_plan", "docx_compare", "docx_accept", "docx_reject",
    "docx_changes", "docx_comments", "docx_validate", "docx_convert", "docx_diff",
    "docx_scrub", "docx_capabilities", "docx_doctor",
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
    assert!(!text.is_empty());
    let list = server.request(&modern("tools/list", "2026-07-28"));
    let tool = list["result"]["tools"].as_array().unwrap().iter()
        .find(|t| t["name"] == name).unwrap();
    jsonschema::validator_for(&tool["outputSchema"]).unwrap()
        .validate(&result["structuredContent"]).unwrap();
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
        .current_dir(server._root.path()).args(args)
        .env("JUBARTE_FONT_INDEX", "off")
        .env("JUBARTE_SYSTEM_FONTS", "off")
        .env("JUBARTE_FONT_DIR", server._root.path().join("fonts")).output().unwrap();
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}
fn bytes(server: &Server, file: &str) -> Vec<u8> {
    std::fs::read(server._root.path().join(file)).unwrap()
}
fn fixture() -> Server {
    let server = Server::start();
    for (name, text) in [("a.md", "Payment in 30 days.\n"), ("b.md", "Payment in 45 days.\n")] {
        std::fs::write(server._root.path().join(name), text).unwrap();
        cli(&server, &["convert", name, "-o", &name.replace(".md", ".docx"), "--datetime", DATE]);
    }
    std::fs::write(server._root.path().join("bad.docx"), b"broken").unwrap();
    server
}
fn plan(server: &Server) -> Value {
    json!({"schema_version":1, "source_sha256":jubarte::inspect::source_sha256(&bytes(server,"a.docx")),
        "author":"Legal", "date":DATE, "operations":[{"kind":"replace","paragraph":"p0","find":"30","replacement":"45"}]})
}
fn jsonl(bytes: &[u8]) -> Value {
    json!(String::from_utf8_lossy(bytes).lines().filter(|s| !s.is_empty())
        .map(|line| serde_json::from_str::<Value>(line).unwrap()).collect::<Vec<_>>())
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
            assert_eq!(tool[key]["$schema"], "https://json-schema.org/draft/2020-12/schema");
            jsonschema::validator_for(&tool[key]).unwrap();
        }
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        let read_only = matches!(*name, "docx_read"|"docx_changes"|"docx_validate"|"docx_diff"|"docx_capabilities"|"docx_doctor");
        assert_eq!(tool["annotations"]["readOnlyHint"], read_only);
        assert!(tool["annotations"]["idempotentHint"].is_boolean());
    }
}
#[test]
fn mcp_tools_stale_plan_writes_nothing() {
    let mut server = fixture();
    let mut plan = plan(&server); plan["source_sha256"] = json!("0".repeat(64));
    refused(&mut server,"docx_edit_plan",json!({"file":"a.docx","out":"new/out.docx","plan":plan}),"STALE_SOURCE");
    assert!(!server._root.path().join("new").exists());
}
#[test]
fn mcp_tools_valid_plan_round_trips() {
    let mut server = fixture(); let plan = plan(&server);
    std::fs::write(server._root.path().join("plan.json"),plan.to_string()).unwrap();
    let dry = ok(&mut server,"docx_edit_plan",json!({"file":"a.docx","out":"dry.docx","plan":plan,"dry_run":true}));
    assert_eq!(dry["dry_run"],true); assert!(!server._root.path().join("dry.docx").exists());
    ok(&mut server,"docx_edit_plan",json!({"file":"a.docx","out":"edit.docx","plan":plan}));
    cli(&server,&["edit","a.docx","--plan","plan.json","-o","cli.docx"]);
    assert_eq!(bytes(&server,"edit.docx"),bytes(&server,"cli.docx"));
    ok(&mut server,"docx_accept",json!({"file":"edit.docx","out":"clean.docx","all":true}));
    let view=ok(&mut server,"docx_read",json!({"file":"clean.docx"}));
    assert!(view["markdown"].as_str().unwrap().contains("Payment in 45 days."));
}
#[test]
fn mcp_tools_output_exists_refused() {
    let mut server=fixture(); let original=bytes(&server,"a.docx");
    refused(&mut server,"docx_accept",json!({"file":"b.docx","out":"a.docx","all":true}),"EXISTS");
    assert_eq!(bytes(&server,"a.docx"),original);
}
#[test]
fn mcp_tools_escape_refused() {
    let mut server=fixture();
    refused(&mut server,"docx_read",json!({"file":"../a.docx"}),"PATH_REFUSED");
    refused(&mut server,"docx_accept",json!({"file":"a.docx","out":"../escape.docx","all":true}),"PATH_REFUSED");
}
#[test]
fn mcp_tools_read_cli_parity() {
    let mut server=fixture();
    for (view,track) in [("tracked","all"),("clean","accept"),("original","reject")] {
        let got=ok(&mut server,"docx_read",json!({"file":"a.docx","view":view,"range":"p0"}));
        assert_eq!(got["markdown"].as_str().unwrap().as_bytes(),cli(&server,&["read","a.docx","--track-changes",track,"-p","p0"]));
    }
    refused(&mut server,"docx_read",json!({"file":"bad.docx"}),"INVALID_DOCX");
}
#[test]
fn mcp_tools_compare_cli_parity() {
    let mut server=fixture();
    for mode in ["word","word-windows"] {
        let out=format!("{mode}.docx"); let oracle=format!("cli-{mode}.docx");
        ok(&mut server,"docx_compare",json!({"original":"a.docx","revised":"b.docx","out":out,"author":"Legal","datetime":DATE,"mode":mode}));
        cli(&server,&["compare","a.docx","b.docx","-o",&oracle,"--author","Legal","--datetime",DATE,"--mode",mode]);
        assert_eq!(bytes(&server,&out),bytes(&server,&oracle));
    }
    refused(&mut server,"docx_compare",json!({"original":"bad.docx","revised":"b.docx","out":"bad-out.docx"}),"INVALID_DOCX");
}
#[test]
fn mcp_tools_resolution_and_lists_cli_parity() {
    let mut server=fixture();
    cli(&server,&["compare","a.docx","b.docx","-o","r.docx","--datetime",DATE]);
    for command in ["changes","comments","validate"] {
        let name=format!("docx_{command}");
        let got=ok(&mut server,&name,json!({"file":"r.docx"}));
        assert_eq!(got,jsonl(&cli(&server,&[command,"r.docx","--json"])));
        refused(&mut server,&name,json!({"file":"bad.docx"}),"INVALID_DOCX");
    }
    for command in ["accept","reject","scrub"] {
        let name=format!("docx_{command}"); let out=format!("{command}.docx"); let oracle=format!("cli-{out}");
        ok(&mut server,&name,json!({"file":"r.docx","out":out}));
        cli(&server,&[command,"r.docx","-o",&oracle]);
        assert_eq!(bytes(&server,&out),bytes(&server,&oracle));
        refused(&mut server,&name,json!({"file":"bad.docx","out":"bad-out.docx"}),"INVALID_DOCX");
    }
}
#[test]
fn mcp_tools_convert_cli_parity() {
    let mut server=fixture();
    for to in ["pdf","png","md","docx"] {
        let out=format!("out.{to}"); let oracle=format!("cli.{to}");
        let file=if to=="docx" {"a.md"} else {"a.docx"};
        ok(&mut server,"docx_convert",json!({"file":file,"out":out,"to":to,"revisions":"word","datetime":DATE}));
        cli(&server,&["convert",file,"-o",&oracle,"--revisions","word","--datetime",DATE]);
        let (out,oracle)=if to=="png" {("out-page-01.png".to_string(),"cli-page-01.png".to_string())} else {(out,oracle)};
        assert_eq!(bytes(&server,&out),bytes(&server,&oracle),"{to}");
    }
    refused(&mut server,"docx_convert",json!({"file":"bad.docx","out":"bad.pdf","to":"pdf"}),"INVALID_DOCX");
}
#[test]
fn mcp_tools_diff_cli_parity() {
    let mut server=fixture();
    let got=ok(&mut server,"docx_diff",json!({"old":"a.docx","new":"b.docx","datetime":DATE}));
    assert_eq!(got["diff"].as_str().unwrap().as_bytes(),cli(&server,&["diff","a.docx","b.docx","--datetime",DATE]));
    refused(&mut server,"docx_diff",json!({"old":"bad.docx","new":"b.docx"}),"INVALID_DOCX");
}
#[test]
fn mcp_tools_capabilities_and_doctor_cli_parity() {
    let mut server=Server::start();
    for command in ["capabilities","doctor"] {
        let name=format!("docx_{command}");
        let got=ok(&mut server,&name,json!({}));
        let expected:Value=serde_json::from_slice(&cli(&server,&[command,"--json"])).unwrap();
        assert_eq!(got,expected);
        refused(&mut server,&name,json!({"unexpected":true}),"INVALID_ARGUMENT");
    }
}
#[test]
fn mcp_tools_consulting_letter_end_to_end() {
    let mut server=Server::start();
    for file in ["original.docx","revised.docx"] {
        std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/adoption/08-accept-reject").join(file),server._root.path().join(file)).unwrap();
    }
    ok(&mut server,"docx_compare",json!({"original":"original.docx","revised":"revised.docx","out":"redline.docx","datetime":DATE}));
    cli(&server,&["compare","original.docx","revised.docx","-o","oracle.docx","--datetime",DATE]);
    assert_eq!(bytes(&server,"redline.docx"),bytes(&server,"oracle.docx"));
    let changes=ok(&mut server,"docx_changes",json!({"file":"redline.docx"}));
    assert_eq!(changes,jsonl(&cli(&server,&["changes","redline.docx","--json"])));
    ok(&mut server,"docx_accept",json!({"file":"redline.docx","out":"accepted.docx"}));
    cli(&server,&["accept","redline.docx","-o","cli-accepted.docx"]);
    assert_eq!(bytes(&server,"accepted.docx"),bytes(&server,"cli-accepted.docx"));
    assert_eq!(ok(&mut server,"docx_validate",json!({"file":"accepted.docx"})),jsonl(&cli(&server,&["validate","accepted.docx","--json"])));
    ok(&mut server,"docx_convert",json!({"file":"accepted.docx","out":"accepted.pdf","to":"pdf","revisions":"word"}));
    cli(&server,&["convert","accepted.docx","-o","cli-accepted.pdf","--revisions","word"]);
    assert_eq!(bytes(&server,"accepted.pdf"),bytes(&server,"cli-accepted.pdf"));
}
#[test]
fn mcp_tools_comments_mutations_cli_parity() {
    let mut server=fixture();
    for (action,input,out,operation) in [
        ("add","a.docx","comment.docx",json!({"kind":"comment","paragraph":"p0","find":"30","text":"Review"})),
        ("reply","comment.docx","reply.docx",json!({"kind":"reply_comment","comment_id":"c0","text":"Agreed"})),
        ("resolve","reply.docx","resolved.docx",json!({"kind":"resolve_comment","comment_id":"c0"})),
    ] {
        let mut args=json!({"file":input,"out":out,"action":action,"author":"Legal","datetime":DATE});
        for (key,value) in operation.as_object().unwrap() { if key!="kind" {args[key]=value.clone();} }
        ok(&mut server,"docx_comments",args);
        let p=json!({"schema_version":1,"source_sha256":jubarte::inspect::source_sha256(&bytes(&server,input)),"author":"Legal","date":DATE,"existing_revisions":"keep","operations":[operation]});
        std::fs::write(server._root.path().join("comment-plan.json"),p.to_string()).unwrap();
        let oracle=format!("cli-{out}");
        cli(&server,&["edit",input,"--plan","comment-plan.json","-o",&oracle]);
        assert_eq!(bytes(&server,out),bytes(&server,&oracle));
    }
    let got=ok(&mut server,"docx_comments",json!({"file":"resolved.docx","action":"list"}));
    assert_eq!(got,jsonl(&cli(&server,&["comments","resolved.docx","--json"])));
    refused(&mut server,"docx_comments",json!({"file":"a.docx","action":"reply","out":"bad-comment.docx","author":"Legal","comment_id":"c999","text":"Reply"}),"UNKNOWN_COMMENT");
}
#[test]
fn mcp_tools_font_index_is_never_written() {
    let mut server=fixture();
    ok(&mut server,"docx_doctor",json!({}));
    ok(&mut server,"docx_read",json!({"file":"a.docx"}));
    assert!(!server._root.path().join("font-index").exists());
}
#[cfg(not(feature="embedded-fonts"))]
#[test]
fn mcp_tools_slim_font_unavailable_writes_nothing() {
    let mut server=fixture();
    for to in ["pdf","png"] {
        refused(&mut server,"docx_convert",json!({"file":"a.docx","out":format!("new/out.{to}"),"to":to}),"FONT_UNAVAILABLE");
        assert!(!server._root.path().join("new").exists());
    }
}
