// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! MCP Apps wire adapter over the same engine reads as the CLI.
use super::*;
use base64::Engine;
use rmcp::model::ContentBlock;
use std::collections::BTreeSet;

const PREVIEW_LIMIT: usize = 2 * 1024 * 1024;
const IMAGE_LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn metadata(mut tool: Tool) -> Tool {
    let name = tool.name.as_ref();
    let card = matches!(
        name,
        "docx_view" | "docx_read" | "docx_edit_plan" | "docx_compare"
    );
    let app = matches!(name, "docx_preview" | "docx_image");
    let write = matches!(
        name,
        "docx_edit_plan"
            | "docx_compare"
            | "docx_accept"
            | "docx_reject"
            | "docx_comments"
            | "docx_convert"
            | "docx_scrub"
    );
    let mut meta = json!({});
    if card {
        meta["ui"]["resourceUri"] = json!(crate::ui::URI);
    }
    if app || write {
        meta["ui"]["visibility"] = json!([if app { "app" } else { "model" }]);
    }
    if name == "docx_view" {
        let input = Arc::make_mut(&mut tool.input_schema);
        input.insert("not".into(), json!({"required":["path","paths"]}));
        input.insert("dependentRequired".into(), json!({"dpi":["pages"]}));
        input.insert("allOf".into(), json!([
            // Pages render a document: `path` or `paths` must name one.
            {
                "if":{"required":["pages"]},
                "then":{"anyOf":[
                    {"required":["path"],"properties":{"path":{"type":"string","minLength":1}}},
                    {"required":["paths"],"properties":{"paths":{"type":"array","minItems":1}}}
                ]}
            },
            {
                "if":{"required":["paths"],"properties":{"paths":{"type":"array","minItems":2}}},
                "then":{"properties":{"pages":{"maxItems":2}}}
            },
            {
                "if":{"required":["paths"],"properties":{"paths":{"type":"array","minItems":3}}},
                "then":{"properties":{"pages":{"maxItems":1}}}
            }
        ]));
        meta["com.google.antigravity/ui"] =
            json!({"entrypoints":["aux_pane","global"],"title":"Jubarte"});
    }
    if card || app {
        let schema = Arc::make_mut(tool.output_schema.as_mut().expect("tool schema"));
        if app || name == "docx_view" {
            let mut error = Value::Object(schema.clone());
            error["properties"]["ok"] = json!({"const":false});
            *schema = json!({
                "$schema":"https://json-schema.org/draft/2020-12/schema",
                "type":"object", "anyOf":[success_schema(name), error]
            })
            .as_object()
            .unwrap()
            .clone();
        } else {
            schema["properties"][if name == "docx_read" { "path" } else { "out" }] =
                json!({"type":"string"});
        }
    }
    if meta.as_object().is_some_and(|m| !m.is_empty()) {
        tool.meta = Some(meta.as_object().unwrap().clone().into());
    }
    tool
}

fn response(data: &Value, message: String) -> CallToolResult {
    let mut result = CallToolResult::structured(data.clone());
    result.content = vec![ContentBlock::text(message)];
    result
}
fn read(bytes: &[u8], path: &str, view: UiView) -> Result<markdown::ReadView> {
    markdown::read(
        bytes,
        &markdown::ReadOptions {
            source: basename(path),
            page_markers: false,
            track_changes: match view {
                UiView::Tracked => markdown::TrackChanges::All,
                UiView::Accepted => markdown::TrackChanges::Accept,
                UiView::Original => markdown::TrackChanges::Reject,
            },
            ..Default::default()
        },
    )
    .map_err(engine)
}
fn view_name(view: UiView) -> &'static str {
    match view {
        UiView::Tracked => "tracked",
        UiView::Accepted => "accepted",
        UiView::Original => "original",
    }
}
fn summary(counts: &Value) -> String {
    format!(
        "{} inserted, {} deleted, {} moved, {} formatted tracked changes",
        counts["inserted"], counts["deleted"], counts["moved"], counts["formatted"]
    )
}
fn story(id: &str) -> &str {
    id.rsplit_once(":rev:")
        .or_else(|| id.rsplit_once('.'))
        .map_or("body", |(story, _)| story)
}
fn counts_and_kinds(changes: &[changes::Change]) -> (Value, Value) {
    use changes::{ChangeKind, MoveSide};
    let (mut inserted, mut deleted, mut formatted) = (0, 0, 0);
    let mut moves = BTreeSet::new();
    let mut kinds = serde_json::Map::new();
    for change in changes {
        match change.kind {
            ChangeKind::Insertion => inserted += 1,
            ChangeKind::Deletion => deleted += 1,
            ChangeKind::Replacement => {
                inserted += 1;
                deleted += 1;
            }
            ChangeKind::Formatting => formatted += 1,
            ChangeKind::Move => {
                moves.insert(change.move_name.as_ref().map_or_else(
                    || change.id.clone(),
                    |name| format!("{}\0{name}", story(&change.id)),
                ));
                if let Some(side) = change.move_side {
                    let kind = match side {
                        MoveSide::From => "movedel",
                        MoveSide::To => "moveins",
                    };
                    if change.id.contains(":rev:") {
                        kinds.insert(change.id.clone(), json!(kind));
                    } else {
                        let short = change
                            .id
                            .rsplit('.')
                            .next()
                            .unwrap()
                            .trim_start_matches('r');
                        for id in short.split('+') {
                            kinds.insert(format!("{}:rev:{id}", story(&change.id)), json!(kind));
                        }
                    }
                }
            }
        }
    }
    (
        json!({"inserted":inserted,"deleted":deleted,"moved":moves.len(),"formatted":formatted}),
        Value::Object(kinds),
    )
}

fn render_pages(bytes: &[u8], pages: &[usize], dpi: u32) -> Result<convert::Rendered> {
    convert::render(
        bytes,
        convert::PdfOptions {
            revisions: convert::RevisionStyle::Word,
            ..Default::default()
        },
        convert::RenderRequest {
            pdf: false,
            png_dpi: Some(dpi as f32),
            pages: Some(pages.iter().map(|page| page - 1).collect()),
        },
    )
    .map_err(|error| match error {
        convert::ConvertError::FontUnavailable { .. } => {
            Failure::new("FONT_UNAVAILABLE", error.to_string())
        }
        convert::ConvertError::PageOutOfRange { .. }
        | convert::ConvertError::PageNotKept { .. } => invalid(error),
        convert::ConvertError::Raster(_) => Failure::new("TOO_LARGE", error.to_string()),
        _ => engine(error),
    })
}

pub(super) fn compute(
    root: &Root,
    permit: &JobPermit,
    name: &str,
    args: Value,
    cancel: &CancellationToken,
) -> Result<CallToolResult> {
    match name {
        "docx_view" => {
            let p: UiOpen = decode(args)?;
            if p.path.is_some() && p.paths.is_some() {
                return Err(invalid("use path or paths, not both"));
            }
            if p.dpi.is_some() && p.pages.is_none() {
                return Err(invalid("dpi requires pages"));
            }
            let dpi = p.dpi.unwrap_or(96);
            if !(1..=150).contains(&dpi) {
                return Err(invalid("dpi must be in 1..=150"));
            }
            if p.pages
                .as_ref()
                .is_some_and(|pages| pages.is_empty() || pages.len() > 5 || pages.contains(&0))
            {
                return Err(invalid(
                    "pages must contain one to five 1-based page numbers",
                ));
            }
            let multiple = p.paths.is_some();
            let paths = if let Some(paths) = p.paths {
                if paths.is_empty() || paths.len() > 3 || paths.iter().any(|s| s.is_empty()) {
                    return Err(invalid("paths must contain one to three nonempty paths"));
                }
                paths
            } else {
                p.path.filter(|s| !s.is_empty()).into_iter().collect()
            };
            if paths.is_empty() {
                if p.pages.is_some() {
                    return Err(invalid("pages requires path or paths"));
                }
                let (files, truncated) = root.list_documents(permit)?;
                let message = format!(
                    "{} .docx files under the root{}",
                    files.len(),
                    if truncated {
                        "; search truncated, name a file with path"
                    } else {
                        ""
                    }
                );
                return Ok(response(
                    &json!({"files":files,"truncated":truncated}),
                    message,
                ));
            };
            if p.pages
                .as_ref()
                .is_some_and(|pages| pages.len() * paths.len() > 5)
            {
                return Err(invalid(
                    "at most five rendered pages in total across all documents",
                ));
            }
            compute_view(
                &mut ViewReader { root, permit },
                &paths,
                multiple,
                p.pages.as_deref(),
                dpi,
                cancel,
            )
        }
        "docx_preview" => {
            let p: UiPreview = decode(args)?;
            let bytes = root.read(permit, &p.path)?;
            let view = read(&bytes, &p.path, p.view)?;
            let changes = changes::list_logical_changes(&bytes).map_err(engine)?;
            let (counts, kinds) = counts_and_kinds(&changes);
            let message = format!("{}: {}.", p.path, summary(&counts));
            let result = response(
                &json!({"path":p.path,"name":basename(&p.path),
                "sha256":inspect::source_sha256(&bytes),"view":view_name(p.view),
                "markdown":image_stand_ins(&view.markdown),"warnings":view.warnings,
                "counts":counts,"revision_kinds":if matches!(p.view, UiView::Tracked) { kinds } else {json!({})}}),
                message,
            );
            if serde_json::to_vec(&result.structured_content)
                .map_err(invalid)?
                .len()
                > PREVIEW_LIMIT
            {
                return Err(Failure::new(
                    "TOO_LARGE",
                    "document is too large to preview; use docx_read",
                ));
            }
            Ok(result)
        }
        "docx_image" => {
            let p: UiImage = decode(args)?;
            let bytes = root.read(permit, &p.path)?;
            if p.sha256
                .is_some_and(|hash| hash != inspect::source_sha256(&bytes))
            {
                return Err(Failure::new(
                    "STALE_SOURCE",
                    "document changed since its preview",
                ));
            }
            let view = read(&bytes, &p.path, p.view)?;
            let image = outside_code(&view.markdown)
                .filter(|(_, live)| *live)
                .filter_map(|(line, _)| definition(line))
                .find(|d| d.id == p.id)
                .ok_or_else(|| {
                    Failure::new("NOT_FOUND", format!("no picture {} in {}", p.id, p.path))
                })?;
            if decoded_size(image.payload) > IMAGE_LIMIT {
                return Err(Failure::new("TOO_LARGE", "picture is too large to send"));
            }
            let mut result = response(&json!({"path":p.path,"id":p.id}), "Picture loaded".into());
            result.content = vec![ContentBlock::image(image.payload, image.mime)];
            Ok(result)
        }
        _ => Err(Failure::new("INTERNAL", "unknown app tool")),
    }
}

fn check_cancelled(cancel: &CancellationToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(confinement::Error::Cancelled.into())
    } else {
        Ok(())
    }
}

struct ViewDocument {
    bytes: Vec<u8>,
    counts: Value,
    view: markdown::ReadView,
}

// Keep document IO and rendering at the boundary so the bounded view loop can
// also run against a deterministic in-memory source.
trait ViewSource {
    fn document(&mut self, path: &str) -> Result<ViewDocument>;
    fn render(&mut self, bytes: &[u8], pages: &[usize], dpi: u32) -> Result<convert::Rendered>;
}

struct ViewReader<'a> {
    root: &'a Root,
    permit: &'a JobPermit,
}

impl ViewSource for ViewReader<'_> {
    fn document(&mut self, path: &str) -> Result<ViewDocument> {
        let bytes = self.root.read(self.permit, path)?;
        let changes = changes::list_logical_changes(&bytes).map_err(engine)?;
        let (counts, _) = counts_and_kinds(&changes);
        let view = read_view(&bytes, path, markdown::TrackChanges::All, None, false)?;
        Ok(ViewDocument {
            bytes,
            counts,
            view,
        })
    }

    fn render(&mut self, bytes: &[u8], pages: &[usize], dpi: u32) -> Result<convert::Rendered> {
        render_pages(bytes, pages, dpi)
    }
}

fn compute_view(
    source: &mut impl ViewSource,
    paths: &[String],
    multiple: bool,
    pages: Option<&[usize]>,
    dpi: u32,
    cancel: &CancellationToken,
) -> Result<CallToolResult> {
    let mut documents = Vec::new();
    let mut content = Vec::new();
    let mut inputs = Vec::new();
    let mut markup_bytes = 0;
    // Admit all markup before starting the more expensive page renders.
    for path in paths {
        check_cancelled(cancel)?;
        let ViewDocument {
            bytes,
            counts,
            view,
        } = source.document(path)?;
        check_cancelled(cancel)?;
        markup_bytes += view.markdown.len();
        if markup_bytes > PREVIEW_LIMIT {
            return Err(Failure::new(
                "TOO_LARGE",
                "shown markup exceeds 2 MiB; use docx_read with a range",
            ));
        }
        content.push(ContentBlock::text(format!(
            "Showing {path}: {}.\n\n{}",
            summary(&counts),
            view.markdown
        )));
        documents.push(json!({"path":path,"counts":counts,"warnings":view.warnings}));
        inputs.push(bytes);
    }
    let data = if multiple {
        json!({"paths":paths,"documents":documents})
    } else {
        documents.remove(0)
    };
    let mut result = CallToolResult::structured(data);
    result.content = content;
    // Include JSON escaping, labels, warnings and metadata, not just PNG bytes.
    check_result_size(&result)?;
    let mut content_at = 0;
    for (index, (path, bytes)) in paths.iter().zip(inputs).enumerate() {
        check_cancelled(cancel)?;
        content_at += 1; // Keep each document's images immediately after its text.
        if let Some(pages) = pages {
            result_document(&mut result, multiple, index)["rendered_pages"] = json!([]);
            // Preserve the renderer's ascending, deduplicated selection semantics.
            for page in pages.iter().copied().collect::<BTreeSet<_>>() {
                check_cancelled(cancel)?;
                match source.render(&bytes, &[page], dpi) {
                    Ok(rendered) => {
                        check_cancelled(cancel)?;
                        for (page, png) in rendered.report.pages.iter().zip(rendered.pngs) {
                            result_document(&mut result, multiple, index)["rendered_pages"]
                                .as_array_mut()
                                .expect("page array")
                                .push(json!(page.number));
                            // A label attributes images even in clients ignoring metadata.
                            result.content.insert(
                                content_at,
                                ContentBlock::text(format!(
                                    "{path}, page {} ({dpi} DPI, Word revisions)",
                                    page.number
                                )),
                            );
                            result.content.insert(
                                content_at + 1,
                                ContentBlock::image(
                                    base64::engine::general_purpose::STANDARD.encode(png),
                                    "image/png",
                                ),
                            );
                            content_at += 2;
                            check_result_size(&result)?;
                        }
                    }
                    Err(error) if error.code == "FONT_UNAVAILABLE" => {
                        result_document(&mut result, multiple, index)["render_error"] =
                            json!({"code":error.code,"message":error.message});
                        result.content.insert(
                            content_at,
                            ContentBlock::text(format!("{path}: {}", error.message)),
                        );
                        content_at += 1;
                        break;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        check_result_size(&result)?;
    }
    check_cancelled(cancel)?;
    Ok(result)
}

fn result_document(result: &mut CallToolResult, multiple: bool, index: usize) -> &mut Value {
    let data = result.structured_content.as_mut().expect("view metadata");
    if multiple {
        &mut data["documents"][index]
    } else {
        data
    }
}

fn check_result_size(result: &CallToolResult) -> Result<()> {
    if serde_json::to_vec(result).map_err(engine)?.len() > IMAGE_LIMIT {
        Err(Failure::new(
            "TOO_LARGE",
            "shown result exceeds 8 MiB; request fewer pages or a lower dpi",
        ))
    } else {
        Ok(())
    }
}

struct Definition<'a> {
    id: &'a str,
    prefix: &'a str,
    mime: &'a str,
    payload: &'a str,
    suffix: &'a str,
}
fn definition(line: &str) -> Option<Definition<'_>> {
    let (prefix, rest) = line.split_once("<data:")?;
    let id = prefix.strip_prefix('[')?.strip_suffix("]: ")?;
    if id.is_empty() || id.contains([']', '\n']) {
        return None;
    }
    let (mime, rest) = rest.split_once(";base64,")?;
    if !mime.contains('/')
        || !mime
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/.+-_".contains(&b))
    {
        return None;
    }
    let (payload, suffix) = rest.split_once('>')?;
    if !payload
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    {
        return None;
    }
    Some(Definition {
        id,
        prefix,
        mime,
        payload,
        suffix,
    })
}
fn outside_code(markdown: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut fence: Option<(u8, usize)> = None;
    markdown.split_inclusive('\n').map(move |line| {
        let trimmed = line.trim_start_matches(' ');
        let spaces = line.len() - trimmed.len();
        let marker = trimmed.as_bytes().first().copied().unwrap_or(0);
        let length = trimmed.bytes().take_while(|&b| b == marker).count();
        let is_fence = spaces <= 3 && matches!(marker, b'`' | b'~') && length >= 3;
        let tail = if is_fence { &trimmed[length..] } else { "" };
        let live = if let Some((kind, count)) = fence {
            if is_fence && marker == kind && length >= count && tail.trim().is_empty() {
                fence = None;
            }
            false
        } else if is_fence && (marker != b'`' || !tail.contains('`')) {
            fence = Some((marker, length));
            false
        } else {
            true
        };
        (line, live)
    })
}
fn decoded_size(payload: &str) -> usize {
    (payload.len() * 3 / 4)
        .saturating_sub(payload.bytes().rev().take(2).filter(|&b| b == b'=').count())
}
fn image_stand_ins(markdown: &str) -> String {
    let mut result = String::new();
    for (line, live) in outside_code(markdown) {
        if let Some(d) = live.then(|| definition(line)).flatten() {
            let size = (decoded_size(d.payload) as f64 / 1024.0).round_ties_even() as usize;
            let extent = raster_size(d.mime, d.payload)
                .map_or_else(String::new, |(w, h)| format!(", {w}x{h} px"));
            result.push_str(&format!(
                "{}<{}, {size} KB{extent}>{}",
                d.prefix, d.mime, d.suffix
            ));
        } else {
            result.push_str(line);
        }
    }
    result
}
fn raster_size(mime: &str, payload: &str) -> Option<(u32, u32)> {
    let prefix = if mime == "image/jpeg" {
        payload
    } else {
        &payload[..payload.len().min(64)]
    };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(prefix)
        .ok()?;
    let be32 = |at| {
        raw.get(at..at + 4)
            .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
    };
    let le16 = |at| {
        raw.get(at..at + 2)
            .map(|b| u32::from(u16::from_le_bytes(b.try_into().unwrap())))
    };
    let size = match mime {
        "image/png"
            if raw.starts_with(b"\x89PNG\r\n\x1a\n") && raw.get(12..16) == Some(b"IHDR") =>
        {
            (be32(16)?, be32(20)?)
        }
        "image/gif" if raw.starts_with(b"GIF8") => (le16(6)?, le16(8)?),
        "image/bmp" if raw.starts_with(b"BM") => {
            if raw.get(14..18) == Some(&[12, 0, 0, 0]) {
                (le16(18)?, le16(20)?)
            } else {
                let signed = |at| {
                    raw.get(at..at + 4)
                        .map(|b| i32::from_le_bytes(b.try_into().unwrap()).unsigned_abs())
                };
                (signed(18)?, signed(22)?)
            }
        }
        "image/jpeg" if raw.starts_with(&[0xff, 0xd8]) => {
            let mut at = 2;
            loop {
                if raw.get(at) != Some(&0xff) {
                    return None;
                }
                let marker = *raw.get(at + 1)?;
                if marker == 0xff {
                    at += 1;
                    continue;
                }
                let length = usize::from(u16::from_be_bytes(
                    raw.get(at + 2..at + 4)?.try_into().ok()?,
                ));
                if matches!(marker,0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                    let h = u32::from(u16::from_be_bytes(
                        raw.get(at + 5..at + 7)?.try_into().ok()?,
                    ));
                    let w = u32::from(u16::from_be_bytes(
                        raw.get(at + 7..at + 9)?.try_into().ok()?,
                    ));
                    break (w, h);
                }
                at += 2 + length;
            }
        }
        _ => return None,
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct MemorySource {
        reads: Vec<String>,
        renders: Vec<Vec<usize>>,
        cancel_document: Option<CancellationToken>,
        cancel_page: Option<CancellationToken>,
        markup_lengths: Vec<usize>,
        png_bytes: usize,
    }

    impl ViewSource for MemorySource {
        fn document(&mut self, path: &str) -> Result<ViewDocument> {
            self.reads.push(path.into());
            if let Some(token) = &self.cancel_document {
                token.cancel();
            }
            Ok(ViewDocument {
                bytes: vec![],
                counts: json!({"inserted":0,"deleted":0,"moved":0,"formatted":0}),
                view: markdown::ReadView {
                    markdown: "x".repeat(
                        self.markup_lengths
                            .get(self.reads.len() - 1)
                            .copied()
                            .unwrap_or(5),
                    ),
                    ..Default::default()
                },
            })
        }

        fn render(
            &mut self,
            _bytes: &[u8],
            pages: &[usize],
            _dpi: u32,
        ) -> Result<convert::Rendered> {
            self.renders.push(pages.to_vec());
            if let Some(token) = &self.cancel_page {
                token.cancel();
            }
            Ok(convert::Rendered {
                pdf: None,
                pngs: pages.iter().map(|_| vec![0; self.png_bytes]).collect(),
                report: convert::RenderReport {
                    page_count: pages.len(),
                    document_pages: 5,
                    pages: pages
                        .iter()
                        .map(|&number| convert::PageText {
                            index: number - 1,
                            number,
                            text: String::new(),
                        })
                        .collect(),
                    fonts: vec![],
                },
            })
        }
    }

    #[test]
    fn mcp_ui_markup_overflow_first_document_stops_reads() {
        let mut source = MemorySource {
            markup_lengths: vec![2 * 1024 * 1024 + 1],
            ..Default::default()
        };
        let result = compute_view(
            &mut source,
            &["a.docx".into(), "b.docx".into(), "c.docx".into()],
            true,
            Some(&[1]),
            96,
            &CancellationToken::new(),
        );
        assert_eq!(result.unwrap_err().code, "TOO_LARGE");
        assert_eq!(source.reads, ["a.docx"]);
        assert!(source.renders.is_empty());
    }

    #[test]
    fn mcp_ui_markup_overflow_is_cumulative_and_precedes_all_rendering() {
        let mut source = MemorySource {
            markup_lengths: vec![1024 * 1024, 1024 * 1024 + 1, 5],
            ..Default::default()
        };
        let result = compute_view(
            &mut source,
            &["a.docx".into(), "b.docx".into(), "c.docx".into()],
            true,
            Some(&[1]),
            96,
            &CancellationToken::new(),
        );
        assert_eq!(result.unwrap_err().code, "TOO_LARGE");
        assert_eq!(source.reads, ["a.docx", "b.docx"]);
        assert!(
            source.renders.is_empty(),
            "no pages may render before the whole markup budget is admitted"
        );
    }

    #[test]
    fn mcp_ui_result_overflow_stops_at_the_encoded_page() {
        // 3 MiB encodes to 4 MiB: two images plus JSON exceed the cap.
        // 6 MiB encodes to 8 MiB: even the first image plus JSON exceeds it.
        for (png_bytes, expected_pages) in [
            (3 * 1024 * 1024, vec![vec![1], vec![2]]),
            (6 * 1024 * 1024, vec![vec![1]]),
        ] {
            let mut source = MemorySource {
                png_bytes,
                ..Default::default()
            };
            let result = compute_view(
                &mut source,
                &["a.docx".into()],
                false,
                Some(&[1, 2, 3]),
                96,
                &CancellationToken::new(),
            );
            assert_eq!(result.unwrap_err().code, "TOO_LARGE");
            assert_eq!(source.renders, expected_pages);
        }
    }

    #[test]
    fn mcp_ui_cancel_after_document_stops_reads_and_releases_permit() {
        // Poll once: a free gate is ready at once, and a leaked permit must
        // fail instead of hanging. A plain test keeps tokio's runtime macros
        // out of the network tripwire's scope (#301).
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };
        fn poll_once<F: Future>(future: F) -> Poll<F::Output> {
            Box::pin(future)
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
        }
        let gate = confinement::JobGate::default();
        let token = CancellationToken::new();
        let Poll::Ready(Ok(permit)) = poll_once(gate.acquire(&token)) else {
            panic!("a free gate grants its permit at once");
        };
        let mut source = MemorySource {
            cancel_document: Some(token.clone()),
            ..Default::default()
        };
        let paths = ["a.docx".into(), "b.docx".into(), "c.docx".into()];
        let result = {
            let _worker_permit = permit;
            compute_view(&mut source, &paths, true, Some(&[1]), 96, &token)
        };
        assert_eq!(source.reads, ["a.docx"]);
        assert!(source.renders.is_empty());
        assert_eq!(result.unwrap_err().code, "CANCELLED");
        let next = CancellationToken::new();
        assert!(matches!(poll_once(gate.acquire(&next)), Poll::Ready(Ok(_))));
    }

    #[test]
    fn mcp_ui_cancel_after_page_stops_rendering_without_result() {
        let token = CancellationToken::new();
        let mut source = MemorySource {
            cancel_page: Some(token.clone()),
            ..Default::default()
        };
        let result = compute_view(
            &mut source,
            &["a.docx".into()],
            false,
            Some(&[1, 2, 3]),
            96,
            &token,
        );
        assert_eq!(source.renders, [vec![1]]);
        assert_eq!(result.unwrap_err().code, "CANCELLED");
    }

    #[test]
    fn mcp_ui_unicode_and_fenced_image_text() {
        let markdown = "Éclair\n```\n[fake]: <data:image/png;base64,eA==>\n```\n[real]: <data:image/png;base64,eA==> title\n";
        assert_eq!(
            image_stand_ins(markdown),
            "Éclair\n```\n[fake]: <data:image/png;base64,eA==>\n```\n[real]: <image/png, 0 KB> title\n"
        );
        assert!(
            outside_code(markdown)
                .filter(|(_, live)| *live)
                .filter_map(|(line, _)| definition(line))
                .all(|d| d.id != "fake")
        );
    }
    #[test]
    fn mcp_ui_move_counts_are_story_scoped() {
        use changes::{Change, ChangeKind, MoveSide};
        let make = |id: &str, kind, side, name: Option<&str>| Change {
            id: id.into(),
            r#ref: id.into(),
            kind,
            target: "text",
            author: None,
            date: None,
            text: String::new(),
            paragraph: None,
            move_name: name.map(str::to_owned),
            move_side: side,
            inside: None,
            holds_comments: vec![],
            members: vec![],
        };
        let changes = vec![
            make(
                "r1+2",
                ChangeKind::Move,
                Some(MoveSide::From),
                Some("move1"),
            ),
            make("r3", ChangeKind::Move, Some(MoveSide::To), Some("move1")),
            make(
                "footnotes.r7",
                ChangeKind::Move,
                Some(MoveSide::To),
                Some("move1"),
            ),
            make(
                "header.a:rev:4",
                ChangeKind::Move,
                Some(MoveSide::From),
                None,
            ),
            make("r9", ChangeKind::Move, None, None),
            make("r10", ChangeKind::Replacement, None, None),
            make("r11", ChangeKind::Insertion, None, None),
            make("r12", ChangeKind::Deletion, None, None),
            make("r13", ChangeKind::Formatting, None, None),
        ];
        let (counts, kinds) = counts_and_kinds(&changes);
        assert_eq!(
            counts,
            json!({"inserted":2,"deleted":2,"moved":4,"formatted":1})
        );
        assert_eq!(
            kinds,
            json!({"body:rev:1":"movedel","body:rev:2":"movedel","body:rev:3":"moveins","footnotes:rev:7":"moveins","header.a:rev:4":"movedel"})
        );
    }
    #[test]
    fn mcp_ui_raster_dimensions_and_truncated_headers() {
        let encode = |raw: &[u8]| base64::engine::general_purpose::STANDARD.encode(raw);
        let gif = b"GIF89a\x02\0\x03\0";
        assert_eq!(raster_size("image/gif", &encode(gif)), Some((2, 3)));
        let mut bmp = vec![0; 26];
        bmp[..2].copy_from_slice(b"BM");
        bmp[14..18].copy_from_slice(&12_u32.to_le_bytes());
        bmp[18..20].copy_from_slice(&2_u16.to_le_bytes());
        bmp[20..22].copy_from_slice(&3_u16.to_le_bytes());
        assert_eq!(raster_size("image/bmp", &encode(&bmp)), Some((2, 3)));
        bmp[14..18].copy_from_slice(&40_u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&(-7_i32).to_le_bytes());
        bmp[22..26].copy_from_slice(&(-9_i32).to_le_bytes());
        assert_eq!(raster_size("image/bmp", &encode(&bmp)), Some((7, 9)));
        let jpeg = [
            0xff, 0xd8, 0xff, 0xff, 0xe0, 0, 2, 0xff, 0xc2, 0, 8, 8, 0, 3, 0, 2, 1,
        ];
        assert_eq!(raster_size("image/jpeg", &encode(&jpeg)), Some((2, 3)));
        for (mime, raw) in [
            ("image/gif", gif.as_slice()),
            ("image/bmp", bmp.as_slice()),
            ("image/jpeg", jpeg.as_slice()),
        ] {
            for end in 0..8 {
                assert_eq!(raster_size(mime, &encode(&raw[..end])), None);
            }
        }
        assert_eq!(raster_size("image/png", "!"), None);
        assert_eq!(raster_size("text/plain", &encode(gif)), None);
        assert_eq!(raster_size("image/gif", &encode(b"GIF89a\0\0\0\0")), None);
    }
    #[test]
    fn mcp_ui_image_definition_and_fences() {
        for invalid in [
            "[a]: <data:bad;base64,eA==>",
            "[]: <data:image/png;base64,eA==>",
            "[a]: <data:image/png;base64,!>",
            "[a]: <data:image/!;base64,eA==>",
            "[a]: <data:image/png;base64,eA==",
            "[a]x]: <data:image/png;base64,eA==>",
        ] {
            assert!(definition(invalid).is_none(), "{invalid}");
        }
        let image = "[x]: <data:image/png;base64,eA==>\n";
        for fence in ["```", "~~~", "   ````"] {
            let fenced = format!("{fence}lang\n{image}{fence}\n");
            assert_eq!(image_stand_ins(&fenced), fenced);
        }
        // Four spaces are indented text, not a fence; shorter or mismatched
        // delimiters do not close a fence, and Unicode line separators stay text.
        let text = format!("````\n```\n~~~\n\u{2028}{image}````\n{image}");
        assert_eq!(
            image_stand_ins(&text).matches("<image/png, 0 KB>").count(),
            1
        );
        let text = format!("```has`tick\n{image}");
        assert!(image_stand_ins(&text).contains("<image/png, 0 KB>"));
        assert_eq!(decoded_size(""), 0);
        assert_eq!(decoded_size("eA=="), 1);
        assert_eq!(decoded_size("eHg="), 2);
        assert_eq!(decoded_size("eHh4"), 3);
    }
    #[test]
    fn mcp_ui_preview_payload_is_not_duplicated() {
        let payload = json!({"path":"letter.docx","markdown":"x".repeat(1_100_000)});
        let result = response(&payload, "Preview".into());
        let bytes = serde_json::to_vec(&result.structured_content).unwrap();
        assert!(
            bytes.len() <= PREVIEW_LIMIT,
            "preview payload must fit the Python 2 MiB budget"
        );
        // The Markdown travels once: the only text block is the summary.
        assert_eq!(result.content, vec![ContentBlock::text("Preview")]);
        assert_eq!(result.structured_content.unwrap(), payload);
    }
}
