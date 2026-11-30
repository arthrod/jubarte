// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Byte-oriented tool adapter. Filesystem authority stays in Root and JobPermit.
mod params;
mod ui;

use crate::confinement::{self, CancellationToken, JobPermit, Root};
use jubarte_edit::{
    changes,
    comparer::{CompareMode, WmlComparerSettings},
    edit, inspect, markdown,
    util::datetime::utc_now_iso8601,
};
use jubarte_render::convert;
use params::*;
use rmcp::{
    model::{CallToolResult, Tool, ToolAnnotations},
    schemars,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};

pub(crate) fn catalog() -> Vec<Tool> {
    vec![
        tool::<UiOpen>("docx_view", "Show a document card, or list up to 200 DOCX files under the root.", true),
        tool::<UiPreview>("docx_preview", "The card's Markdown preview with image stand-ins and source hash.", true),
        tool::<UiImage>("docx_image", "Fetch a card image by id, optionally guarded by the preview source hash.", true),
        tool::<Read>(
            "docx_read",
            "Read Markdown with paragraph, revision and comment ids; select a view and paragraph range.",
            true,
        ),
        tool::<Plan>(
            "docx_edit_plan",
            "Apply a source-hash-bound edit plan; dry_run validates without publication. out is a new redline DOCX.",
            false,
        ),
        tool::<Compare>(
            "docx_compare",
            "Compare original and revised documents into a new tracked DOCX.",
            false,
        ),
        tool::<Resolve>(
            "docx_accept",
            "Accept selected change ids or all changes into a new DOCX.",
            false,
        ),
        tool::<Resolve>(
            "docx_reject",
            "Reject selected change ids or all changes into a new DOCX.",
            false,
        ),
        tool::<Changes>(
            "docx_changes",
            "List logical tracked changes; optional author is an array of exact names, like repeatable CLI --author. Empty selects all.",
            true,
        ),
        tool::<CommentsList>(
            "docx_comments_list",
            "List comments with ref (cN), numeric id and thread data. Optional author and latest select the last matching comment per thread, like CLI --author and --latest.",
            true,
        ),
        tool::<Comments>(
            "docx_comments",
            "Add, reply or resolve comments into an explicit new output. Requires author; comment_id accepts the listing ref (cN), numeric id, or numeric string, normalized to cN.",
            false,
        ),
        tool::<File>(
            "docx_validate",
            "Report structured Ring-1 Word validity findings.",
            true,
        ),
        tool::<Convert>(
            "docx_convert",
            "Convert to pdf, png, md or docx. PNG out names a stem; publishes STEM-page-NN.png. No fonts means FONT_UNAVAILABLE.",
            false,
        ),
        tool::<Diff>(
            "docx_diff",
            "Return the CLI paragraph patch between two documents.",
            true,
        ),
        tool::<Scrub>(
            "docx_scrub",
            "Remove selected metadata into a new DOCX; no selectors scrubs all metadata.",
            false,
        ),
        tool::<Empty>(
            "docx_capabilities",
            "Return the engine capability manifest, identical to CLI capabilities --json.",
            true,
        ),
        tool::<Empty>(
            "docx_doctor",
            "Report embedded and host fonts and missing families and styles.",
            true,
        ),
    ].into_iter().map(ui::metadata).collect()
}

fn tool<T: schemars::JsonSchema>(
    name: &'static str,
    description: &'static str,
    read_only: bool,
) -> Tool {
    let schema = schemars::schema_for!(T);
    Tool::new(
        name,
        description,
        schema.as_object().expect("object input schema").clone(),
    )
    .with_raw_output_schema(Arc::new(
        json!({
            "$schema":"https://json-schema.org/draft/2020-12/schema",
            "type":"object", "additionalProperties":false,
            "allOf":[{"if":{"properties":{"ok":{"const":true}}},"then":{"properties":{"code":{"const":"OK"},"data":success_schema(name)}}}],
            "required":["ok","code","message","data","outputs","warnings","durability_uncertain"],
            "properties":{
                "ok":{"type":"boolean"}, "code":{"type":"string"},
                "message":{"type":"string"}, "data":{"type":["object","array","null"]},
                "outputs":{"type":"array","items":{"type":"string"}},
                "warnings":{"type":"array","items":{"type":"string"}},
                "durability_uncertain":{"type":"boolean"}
            }
        })
        .as_object()
        .expect("object schema")
        .clone(),
    ))
    .with_annotations(
        ToolAnnotations::new()
            .read_only(read_only)
            .destructive(false)
            .idempotent(true)
            .open_world(false),
    )
}

fn success_schema(name: &str) -> Value {
    let path = json!({"type":"object","required":["out"],"properties":{"out":{"type":"string"}}});
    let records =
        |required: &[&str]| json!({"type":"array","items":{"type":"object","required":required}});
    match name {
        "docx_view" => {
            json!({"anyOf":[{"type":"object","required":["files","truncated"]},{"type":"object","required":["path","counts"]},{"type":"object","required":["paths","documents"]}]})
        }
        "docx_preview" => {
            json!({"type":"object","required":["path","name","sha256","view","markdown","warnings","revision_kinds","counts"]})
        }
        "docx_image" => json!({"type":"object","required":["path","id"]}),
        "docx_read" => {
            json!({"type":"object","required":["markdown","source_sha256"],"properties":{"markdown":{"type":"string"},"source_sha256":{"type":"string","pattern":"^[0-9a-f]{64}$"}}})
        }
        "docx_edit_plan" => {
            json!({"type":"object","required":["dry_run","report"],"properties":{"dry_run":{"type":"boolean"},"report":{"type":"object"}}})
        }
        // A revision without `w:author` lists with no author.
        "docx_changes" => records(&["id", "kind"]),
        "docx_comments_list" => records(&["id", "ref", "text", "author", "done"]),
        "docx_validate" => records(&["code", "message", "severity", "part", "location"]),
        "docx_diff" => {
            json!({"type":"object","required":["diff"],"properties":{"diff":{"type":"string"}}})
        }
        "docx_capabilities" => {
            json!({"type":"object","required":["schema_version","engine_version","runtime","operations","edit_plan_versions","edit_operations"]})
        }
        "docx_doctor" => {
            json!({"type":"object","required":["schema_version","embedded","families","missing","search_directories"]})
        }
        "docx_convert" => {
            json!({"anyOf":[path,{"type":"object","required":["page_count","document_pages","pages","fonts"],"properties":{"page_count":{"type":"integer","minimum":0},"document_pages":{"type":"integer","minimum":0},"pages":{"type":"array"},"fonts":{"type":"array"}}}]})
        }
        _ => path,
    }
}

#[derive(Debug)]
struct Failure {
    code: String,
    message: String,
    data: Value,
}
type Result<T> = std::result::Result<T, Failure>;
impl Failure {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            data: Value::Null,
        }
    }
    fn result(self) -> CallToolResult {
        let outputs = self.data.get("committed").cloned().unwrap_or(json!([]));
        let warnings = self.data.get("warnings").cloned().unwrap_or(json!([]));
        let uncertain = self
            .data
            .get("durability_uncertain")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        CallToolResult::structured_error(json!({"ok":false,"code":self.code,"message":self.message,
            "data":self.data,"outputs":outputs,"warnings":warnings,"durability_uncertain":uncertain}))
    }
}
impl From<confinement::Error> for Failure {
    fn from(error: confinement::Error) -> Self {
        let io_code = |e: &std::io::Error| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "EXISTS"
            } else {
                "PATH_REFUSED"
            }
        };
        let code = match &error {
            confinement::Error::Busy => "BUSY",
            confinement::Error::Stalled => "STALLED",
            confinement::Error::Cancelled => "CANCELLED",
            confinement::Error::InputTooLarge => "TOO_LARGE",
            confinement::Error::Io(e) => io_code(e),
            confinement::Error::Publication(e) => io_code(&e.source),
        };
        let mut failure = Self::new(code, error.to_string());
        if let confinement::Error::Publication(e) = error {
            failure.data = json!({"committed":e.committed,"warnings":e.warnings,"durability_uncertain":e.durability_uncertain});
        }
        failure
    }
}
impl From<edit::EditError> for Failure {
    fn from(error: edit::EditError) -> Self {
        Self {
            code: error.code.clone(),
            message: error.to_string(),
            data: json!(error),
        }
    }
}
fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Failure {
    Failure::new("INVALID_ARGUMENT", error.into().to_string())
}
fn engine(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Failure {
    Failure::new("INVALID_DOCX", error.into().to_string())
}
fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(invalid)
}
fn required<'a>(value: Option<&'a str>, name: &str) -> Result<&'a str> {
    value
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid(format!("{name} is required")))
}
struct Work {
    data: Value,
    files: Vec<(String, Vec<u8>)>,
    warnings: Vec<String>,
}
impl Work {
    fn data(data: Value) -> Self {
        Self {
            data,
            files: vec![],
            warnings: vec![],
        }
    }
    fn file(out: String, bytes: Vec<u8>) -> Self {
        Self {
            data: json!({"out":out}),
            files: vec![(out, bytes)],
            warnings: vec![],
        }
    }
}

pub(crate) async fn call(
    root: Arc<Root>,
    name: String,
    args: Value,
    cancel: CancellationToken,
) -> CallToolResult {
    let permit = match root.jobs().acquire(&cancel).await {
        Ok(permit) => permit,
        Err(error) => return Failure::from(error).result(),
    };
    match tokio::task::spawn_blocking(move || execute(&root, &permit, &name, args, &cancel)).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => error.result(),
        Err(error) => Failure::new("INTERNAL", format!("engine worker failed: {error}")).result(),
    }
}

fn execute(
    root: &Root,
    permit: &JobPermit,
    name: &str,
    args: Value,
    cancel: &CancellationToken,
) -> Result<CallToolResult> {
    if cancel.is_cancelled() {
        return Err(confinement::Error::Cancelled.into());
    }
    if matches!(name, "docx_view" | "docx_preview" | "docx_image") {
        let result = ui::compute(root, permit, name, args, cancel)?;
        if cancel.is_cancelled() {
            return Err(confinement::Error::Cancelled.into());
        }
        return Ok(result);
    }
    let work = compute(root, permit, name, args.clone())?;
    if cancel.is_cancelled() {
        return Err(confinement::Error::Cancelled.into());
    }
    // Stage every output before committing any: existing PNG pages refuse the
    // whole set. A raced commit can still partially publish; retain its receipt.
    let mut pending = Vec::new();
    for (path, bytes) in &work.files {
        if cancel.is_cancelled() {
            return Err(confinement::Error::Cancelled.into());
        }
        pending.push((path, root.prepare_new(permit, path, bytes)?));
    }
    let mut outputs = Vec::new();
    let mut warnings = work.warnings;
    for (path, output) in pending {
        match output.commit(cancel) {
            Ok(report) => {
                outputs.push(path.clone());
                warnings.extend(report.warnings);
            }
            Err(error) => {
                let mut failure = Failure::from(error);
                let committed = failure
                    .data
                    .get("committed")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let uncertain = failure
                    .data
                    .get("durability_uncertain")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let extra = failure
                    .data
                    .get("warnings")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                outputs.extend(
                    committed
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string),
                );
                warnings.extend(extra.iter().filter_map(Value::as_str).map(str::to_string));
                failure.data = json!({"committed":outputs,"warnings":warnings,"durability_uncertain":uncertain});
                return Err(failure);
            }
        }
    }
    let mut result = json!({"ok":true,"code":"OK","message":"Completed",
        "data":work.data,"outputs":outputs,"warnings":warnings,"durability_uncertain":false});
    // The unchanged card picks a root-level path/out, not Layer 4's data field.
    match name {
        "docx_read" => result["path"] = args["file"].clone(),
        "docx_compare" | "docx_edit_plan" => {
            if let Some(out) = outputs.first() {
                result["out"] = json!(out);
            }
        }
        _ => {}
    }
    Ok(CallToolResult::structured(result))
}
fn basename(file: &str) -> Option<String> {
    Path::new(file)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
}
fn settings(author: Option<&str>, date: Option<&str>, mode: Mode) -> Result<WmlComparerSettings> {
    let date = date.map_or_else(utc_now_iso8601, str::to_owned);
    let date = jubarte_edit::util::datetime::parse_datetime(&date).map_err(invalid)?;
    Ok(WmlComparerSettings::new(match mode {
        Mode::Word => CompareMode::Word,
        Mode::WordWindows => CompareMode::WordWindows,
    })
    .with_author(author.unwrap_or("Jubarte"))
    .with_date(date))
}
fn source<'a>(file: &str, bytes: &'a [u8]) -> Result<markdown::Source<'a>> {
    if Path::new(file)
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(markdown::is_markdown_extension)
    {
        Ok(markdown::Source::Markdown(
            std::str::from_utf8(bytes).map_err(invalid)?,
        ))
    } else {
        Ok(markdown::Source::Docx(bytes))
    }
}
fn read_view(
    bytes: &[u8],
    file: &str,
    track_changes: markdown::TrackChanges,
    select: Option<markdown::Select>,
    dates: bool,
) -> Result<markdown::ReadView> {
    markdown::read(
        bytes,
        &markdown::ReadOptions {
            source: basename(file),
            track_changes,
            select,
            dates,
            ..Default::default()
        },
    )
    .map_err(engine)
}
fn compute(root: &Root, permit: &JobPermit, name: &str, args: Value) -> Result<Work> {
    let read = |file: &str| root.read(permit, file).map_err(Failure::from);
    let read_within =
        |file: &str, limit: u64| root.read_within(permit, file, limit).map_err(Failure::from);
    match name {
        "docx_read" => {
            let p: Read = decode(args)?;
            let bytes = read(&p.file)?;
            let track = match p.view {
                View::Tracked => markdown::TrackChanges::All,
                View::Clean => markdown::TrackChanges::Accept,
                View::Original => markdown::TrackChanges::Reject,
            };
            let select = p
                .range
                .as_deref()
                .map(markdown::Select::parse)
                .transpose()
                .map_err(invalid)?;
            let view = read_view(&bytes, &p.file, track, select, false)?;
            let mut work = Work::data(
                json!({"markdown":view.markdown,"source_sha256":inspect::source_sha256(&bytes)}),
            );
            work.warnings = view.warnings;
            Ok(work)
        }
        "docx_edit_plan" => {
            let p: Plan = decode(args)?;
            if !p.dry_run {
                required(p.out.as_deref(), "out")?;
            }
            let bytes = read(&p.file)?;
            let mut plan = p.plan;
            required(
                plan.get("source_sha256").and_then(Value::as_str),
                "plan.source_sha256",
            )?;
            if plan.get("date").is_none_or(Value::is_null) {
                plan["date"] = json!(utc_now_iso8601());
            }
            let parsed = edit::EditPlan::from_json(&plan.to_string())?;
            if p.dry_run {
                return Ok(Work::data(
                    json!({"dry_run":true,"report":edit::preview_plan(&bytes,&parsed)?}),
                ));
            }
            let result = edit::apply_plan_json(&bytes, &plan.to_string())?;
            let mut work = Work::file(p.out.expect("required out"), result.redline);
            work.data = json!({"dry_run":false,"report":result.report});
            Ok(work)
        }
        "docx_compare" => {
            let p: Compare = decode(args)?;
            let a = read(&p.original)?;
            let b = read(&p.revised)?;
            let original = source(&p.original, &a)?;
            let revised = source(&p.revised, &b)?;
            // CLI compare resolves both Markdown sides' images next to the
            // first Markdown input, unless an explicit resource root is given.
            let base = if matches!(original, markdown::Source::Markdown(_)) {
                &p.original
            } else {
                &p.revised
            };
            let mut images = std::collections::BTreeMap::new();
            let mut budget = confinement::MAX_INPUT_BYTES;
            load_images(&read_within, base, original, &mut images, &mut budget)?;
            load_images(&read_within, base, revised, &mut images, &mut budget)?;
            let loader = |name: &str| images.get(name).cloned();
            let options = markdown::RedlineOptions {
                settings: settings(p.author.as_deref(), p.datetime.as_deref(), p.mode)?,
                images: Some(&loader),
                ..Default::default()
            };
            let bytes = markdown::redline(original, revised, &options).map_err(engine)?;
            Ok(Work::file(p.out, bytes))
        }
        "docx_accept" | "docx_reject" => {
            let p: Resolve = decode(args)?;
            if p.ids.as_ref().is_some_and(Vec::is_empty)
                || (p.ids.is_some() && p.all == Some(true))
                || (p.ids.is_none() && p.all == Some(false))
            {
                return Err(invalid("choose nonempty ids or all"));
            }
            let filter = changes::ChangeFilter {
                ids: p.ids,
                ..Default::default()
            }
            .normalized()
            .map_err(invalid)?;
            let bytes = read(&p.file)?;
            let result = if name == "docx_accept" {
                changes::accept_changes_with_report(&bytes, &filter)
            } else {
                changes::reject_changes_with_report(&bytes, &filter)
            }
            .map_err(engine)?;
            Ok(Work::file(p.out, result.document))
        }
        "docx_changes" => {
            let p: Changes = decode(args)?;
            Ok(Work::data(json!(changes::by_authors(
                changes::list_logical_changes(&read(&p.file)?).map_err(engine)?,
                p.author.as_deref().unwrap_or(&[])
            ))))
        }
        "docx_comments_list" => {
            let p: CommentsList = decode(args)?;
            let comments =
                jubarte_edit::comments::list_comments(&read(&p.file)?).map_err(engine)?;
            Ok(Work::data(json!(jubarte_edit::comments::select_comments(
                comments,
                p.author.as_deref(),
                p.latest
            ))))
        }
        "docx_comments" => comments(&read, &decode(args)?),
        "docx_validate" => {
            let p: File = decode(args)?;
            let findings = jubarte_edit::validate::validate(&read(&p.file)?).map_err(engine)?;
            if !findings.is_empty() {
                return Err(Failure {
                    code: "INVALID_DOCX".into(),
                    message: "Word validity findings".into(),
                    data: json!(findings),
                });
            }
            Ok(Work::data(json!(findings)))
        }
        "docx_convert" => convert_document(&read_within, decode(args)?),
        "docx_diff" => {
            let p: Diff = decode(args)?;
            let a = read(&p.old)?;
            let b = read(&p.new)?;
            let settings = settings(p.author.as_deref(), p.datetime.as_deref(), Mode::Word)?;
            let owner = markdown::Attribution {
                author: settings.author_for_revisions.clone(),
                date: settings.date_time_for_revisions.clone(),
            };
            let patch = markdown::patch_documents(
                source(&p.old, &a)?,
                source(&p.new, &b)?,
                &markdown::RedlineOptions {
                    settings,
                    ..Default::default()
                },
                &markdown::PatchOptions {
                    old_name: p.old,
                    new_name: p.new,
                    owner,
                },
            )
            .map_err(engine)?;
            Ok(Work::data(
                json!({"diff":patch.render(p.columns.unwrap_or(72))}),
            ))
        }
        "docx_scrub" => {
            let p: Scrub = decode(args)?;
            let options = if p.author_alias.is_none() && !p.rsids && !p.docprops && !p.comments {
                jubarte_doc::scrub::ScrubOptions::default()
            } else {
                jubarte_doc::scrub::ScrubOptions {
                    author_alias: p.author_alias,
                    rsids: p.rsids,
                    docprops: p.docprops,
                    comments: p.comments,
                }
            };
            Ok(Work::file(
                p.out,
                jubarte_doc::scrub::scrub(&read(&p.file)?, &options).map_err(engine)?,
            ))
        }
        "docx_capabilities" => {
            let _: Empty = decode(args)?;
            Ok(Work::data(json!(jubarte_edit::capabilities::capabilities(
                "cli"
            ))))
        }
        "docx_doctor" => {
            let _: Empty = decode(args)?;
            Ok(Work::data(json!(convert::font_doctor())))
        }
        _ => Err(invalid("unknown tool")),
    }
}

fn comments(read: &impl Fn(&str) -> Result<Vec<u8>>, p: &Comments) -> Result<Work> {
    if let Some(date) = &p.datetime {
        jubarte_edit::util::datetime::parse_datetime(date).map_err(invalid)?;
    }
    let bytes = read(&p.file)?;
    let out = required(Some(&p.out), "out")?;
    let author = required(Some(&p.author), "author")?;
    let comment_id = p.comment_id.as_ref().map(CommentId::normalized);
    let operation = match p.action {
        Action::Add => {
            json!({"kind":"comment","paragraph":required(p.paragraph.as_deref(),"paragraph")?,"find":p.find,"text":required(p.text.as_deref(),"text")?})
        }
        Action::Reply => {
            json!({"kind":"reply_comment","comment_id":required(comment_id.as_deref(),"comment_id")?,"text":required(p.text.as_deref(),"text")?})
        }
        Action::Resolve => {
            json!({"kind":"resolve_comment","comment_id":required(comment_id.as_deref(),"comment_id")?,"done":p.done.unwrap_or(true)})
        }
    };
    let plan = json!({"schema_version":1,"source_sha256":inspect::source_sha256(&bytes),"author":author,"date":p.datetime.clone().unwrap_or_else(utc_now_iso8601),"existing_revisions":"keep","operations":[operation]});
    let result = edit::apply_plan_json(&bytes, &plan.to_string())?;
    Ok(Work::file(out.into(), result.redline))
}

fn convert_document(
    read_within: &impl Fn(&str, u64) -> Result<Vec<u8>>,
    p: Convert,
) -> Result<Work> {
    let read = |file: &str| read_within(file, confinement::MAX_INPUT_BYTES);
    if let Some(date) = &p.datetime {
        jubarte_edit::util::datetime::parse_datetime(date).map_err(invalid)?;
    }
    if !matches!(p.to, Format::Pdf | Format::Png)
        && (p.revisions.is_some() || p.revision_palette.is_some() || p.dpi.is_some())
    {
        return Err(invalid(
            "revisions, revision_palette and dpi apply only to PDF or PNG",
        ));
    }
    let revision_name = match p.revisions.unwrap_or_default() {
        Revisions::Conventional => "conventional",
        Revisions::Word => "word",
        Revisions::Custom => "custom",
    };
    let revisions =
        convert::RevisionStyle::from_choice(revision_name, p.revision_palette.as_deref())
            .map_err(invalid)?;
    let dpi = p.dpi.unwrap_or(96);
    if !(1..=1200).contains(&dpi) {
        return Err(invalid("dpi must be between 1 and 1200"));
    }
    let raw = read(&p.file)?;
    let track = match p.track_changes {
        Tracking::All => markdown::TrackChanges::All,
        Tracking::Accept => markdown::TrackChanges::Accept,
        Tracking::Reject => markdown::TrackChanges::Reject,
    };
    if matches!(p.to, Format::Md) {
        return match source(&p.file, &raw)? {
            markdown::Source::Markdown(text) => Ok(Work::file(
                p.out,
                markdown::resolve_critic(text, track).into_bytes(),
            )),
            markdown::Source::Docx(bytes) => {
                let view = read_view(bytes, &p.file, track, None, true)?;
                let mut work = Work::file(p.out, view.markdown.into_bytes());
                work.warnings = view.warnings;
                Ok(work)
            }
        };
    }
    let mut images = std::collections::BTreeMap::new();
    let mut budget = confinement::MAX_INPUT_BYTES;
    load_images(
        read_within,
        &p.file,
        source(&p.file, &raw)?,
        &mut images,
        &mut budget,
    )?;
    let loader = |name: &str| images.get(name).cloned();
    // The writer's fidelity warnings (a picture written as its alt text)
    // reach the result, as the CLI prints them.
    let mut warnings = Vec::new();
    let bytes = match source(&p.file, &raw)? {
        markdown::Source::Markdown(text) => {
            let written = markdown::markdown_to_docx(
                text,
                &markdown::DocxOptions {
                    author: p.author.clone().unwrap_or_else(|| "Jubarte".into()),
                    date: p.datetime.clone().unwrap_or_else(utc_now_iso8601),
                    author_fixed: p.author.is_some(),
                    date_fixed: p.datetime.is_some(),
                    track_changes: track,
                    images: Some(&loader),
                    ..Default::default()
                },
            )
            .map_err(engine)?;
            warnings = written.warnings;
            written.docx
        }
        markdown::Source::Docx(bytes) => {
            // Validate even a conversion that simply returns a settled DOCX.
            jubarte_edit::admission::admit_package(bytes).map_err(engine)?;
            match track {
                markdown::TrackChanges::All => bytes.to_vec(),
                markdown::TrackChanges::Accept => {
                    jubarte_edit::document_comparer::accept_revisions(bytes).map_err(engine)?
                }
                markdown::TrackChanges::Reject => {
                    jubarte_edit::document_comparer::reject_revisions(bytes).map_err(engine)?
                }
            }
        }
    };
    let mut work = match p.to {
        Format::Docx => Work::file(p.out, bytes),
        Format::Md => unreachable!("Markdown handled before settling"),
        Format::Pdf | Format::Png => {
            let png = matches!(p.to, Format::Png);
            let rendered = convert::render(
                &bytes,
                convert::PdfOptions {
                    revisions,
                    ..Default::default()
                },
                convert::RenderRequest {
                    pdf: !png,
                    png_dpi: png.then_some(dpi as f32),
                    pages: None,
                },
            )
            .map_err(|e| match e {
                convert::ConvertError::FontUnavailable { .. } => {
                    Failure::new("FONT_UNAVAILABLE", e.to_string())
                }
                _ => engine(e),
            })?;
            let mut work =
                Work::data(serde_json::from_str(&rendered.report.to_json()).map_err(engine)?);
            if let Some(pdf) = rendered.pdf {
                work.files.push((p.out.clone(), pdf));
            }
            if png {
                let path = Path::new(&p.out);
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| invalid("out must name a PNG stem"))?;
                let width = rendered.report.document_pages.to_string().len().max(2);
                for (page, bytes) in rendered.report.pages.iter().zip(rendered.pngs) {
                    let name = format!("{stem}-page-{:0width$}.png", page.number);
                    let path = path.with_file_name(name).to_string_lossy().into_owned();
                    work.files.push((path, bytes));
                }
            }
            work
        }
    };
    work.warnings.splice(..0, warnings);
    Ok(work)
}

/// Load Markdown resources through the same root capability as document inputs.
/// Embedded drawing/data payloads are handled by the byte-only Markdown writer.
/// Every picture of one request draws on one `budget` of bytes; a target
/// already in `images` is not read again.
fn load_images(
    read_within: &impl Fn(&str, u64) -> Result<Vec<u8>>,
    file: &str,
    source: markdown::Source<'_>,
    images: &mut std::collections::BTreeMap<String, Vec<u8>>,
    budget: &mut u64,
) -> Result<()> {
    let markdown::Source::Markdown(text) = source else {
        return Ok(());
    };
    for target in markdown::image_targets(text) {
        if target.starts_with("data:")
            || target.starts_with("drawing:")
            || images.contains_key(&target)
        {
            continue;
        }
        let mut decoded = Vec::new();
        let bytes = target.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let hex = bytes
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if bytes[i] == b'%'
                && let Some(byte) = hex
            {
                decoded.push(byte);
                i += 3;
            } else {
                decoded.push(bytes[i]);
                i += 1;
            }
        }
        let decoded =
            String::from_utf8(decoded).map_err(|e| Failure::new("PATH_REFUSED", e.to_string()))?;
        // Reject schemes before opening anything (including encoded schemes).
        if decoded.contains(':') || decoded.starts_with(['/', '\\']) {
            return Err(Failure::new(
                "PATH_REFUSED",
                "image must be a root-confined relative path",
            ));
        }
        let path = Path::new(file)
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(decoded);
        let bytes = read_within(&path.to_string_lossy(), *budget)?;
        *budget = budget.saturating_sub(bytes.len() as u64);
        images.insert(target, bytes);
    }
    Ok(())
}

#[cfg(test)]
mod image_budget_tests {
    use super::*;
    use std::cell::RefCell;

    // Review of #327 (CodeRabbit): one request's Markdown pictures share
    // one byte budget, and a target is read once.
    #[test]
    fn markdown_images_share_one_budget_and_are_read_once() {
        let reads = RefCell::new(Vec::new());
        let read = |path: &str, limit: u64| {
            reads.borrow_mut().push(path.to_string());
            if limit < 6 {
                return Err(Failure::from(confinement::Error::InputTooLarge));
            }
            Ok(b"pixels".to_vec())
        };
        let text = "![a](a.png) ![b](b.png) ![a](a.png)\n";
        let mut images = std::collections::BTreeMap::new();
        let mut budget = 12;
        load_images(
            &read,
            "doc.md",
            markdown::Source::Markdown(text),
            &mut images,
            &mut budget,
        )
        .unwrap();
        assert_eq!(*reads.borrow(), ["a.png", "b.png"]);
        assert_eq!(budget, 0);
        // The other side of a comparison draws on what is left.
        let error = load_images(
            &read,
            "doc.md",
            markdown::Source::Markdown("![c](c.png)\n"),
            &mut images,
            &mut budget,
        )
        .unwrap_err();
        assert_eq!(error.code, "TOO_LARGE");
        // A target already loaded costs nothing.
        load_images(
            &read,
            "doc.md",
            markdown::Source::Markdown(text),
            &mut images,
            &mut budget,
        )
        .unwrap();
        assert_eq!(reads.borrow().len(), 3);
    }
}
