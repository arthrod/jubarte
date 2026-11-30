// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

use rmcp::schemars;
use serde_json::Value;

macro_rules! input {
    ($name:ident { $($fields:tt)* }) => {
        #[derive(serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[schemars(crate = "rmcp::schemars")]
        pub(super) struct $name { $($fields)* }
    };
}
macro_rules! choices {
    ($name:ident { $($variants:tt)* }) => {
        #[derive(Default, Clone, Copy, serde::Deserialize, schemars::JsonSchema)]
        #[serde(rename_all = "kebab-case")]
        #[schemars(crate = "rmcp::schemars")]
        pub(super) enum $name { $($variants)* }
    };
}
choices!(View {
    #[default]
    Tracked,
    Clean,
    Original
});
choices!(Mode {
    #[default]
    Word,
    WordWindows
});
choices!(Revisions {
    #[default]
    Conventional,
    Word,
    Custom
});
choices!(Format {
    #[default]
    Pdf,
    Png,
    Md,
    Docx
});
choices!(Action {
    #[default]
    Add,
    Reply,
    Resolve
});
choices!(Tracking {
    #[default]
    All,
    Accept,
    Reject
});
input!(Empty {});
input!(File { pub file: String });
input!(Changes {
    pub file: String,
    /// Exact author names, matching repeatable CLI --author; empty means all.
    #[serde(default)] pub author: Option<Vec<String>>,
});
input!(Read {
    pub file: String,
    #[serde(default)] pub view: View,
    pub range: Option<String>,
});
input!(Plan {
    pub file: String,
    /// Inline edit-plan JSON, including its required source_sha256 guard.
    pub plan: Value,
    /// New redline DOCX path. Optional only for dry_run.
    pub out: Option<String>,
    #[serde(default)] pub dry_run: bool,
});
input!(Compare {
    pub original: String,
    pub revised: String,
    pub out: String,
    pub author: Option<String>,
    /// Current UTC time (whole seconds) when omitted. Use an explicit date for parity.
    pub datetime: Option<String>,
    #[serde(default)] pub mode: Mode,
});
input!(Resolve {
    pub file: String,
    pub out: String,
    pub ids: Option<Vec<String>>,
    pub all: Option<bool>,
});
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(crate = "rmcp::schemars")]
pub(super) enum CommentId {
    Ref(String),
    Id(u32),
}
impl CommentId {
    pub(super) fn normalized(&self) -> String {
        match self {
            Self::Id(id) => format!("c{id}"),
            Self::Ref(value) => value
                .parse::<u32>()
                .map_or_else(|_| value.clone(), |id| format!("c{id}")),
        }
    }
}
input!(CommentsList {
    pub file: String,
    pub author: Option<String>,
    #[serde(default)] pub latest: bool,
});
input!(Comments {
    pub file: String,
    pub action: Action,
    pub out: String,
    pub author: String,
    pub datetime: Option<String>,
    pub paragraph: Option<String>,
    pub find: Option<String>,
    pub text: Option<String>,
    /// Listing ref (cN), numeric id, or numeric id string; normalized to cN.
    pub comment_id: Option<CommentId>,
    pub done: Option<bool>,
});
input!(Convert {
    pub file: String,
    pub out: String,
    pub to: Format,
    pub revisions: Option<Revisions>,
    pub revision_palette: Option<String>,
    pub author: Option<String>,
    pub datetime: Option<String>,
    pub dpi: Option<u32>,
    #[serde(default)] pub track_changes: Tracking,
});
input!(Diff {
    pub old: String,
    pub new: String,
    pub author: Option<String>,
    pub datetime: Option<String>,
    pub columns: Option<usize>,
});
input!(Scrub {
    pub file: String,
    pub out: String,
    pub author_alias: Option<String>,
    #[serde(default)] pub rsids: bool,
    #[serde(default)] pub docprops: bool,
    #[serde(default)] pub comments: bool,
});

choices!(UiView {
    #[default]
    Tracked,
    Accepted,
    Original
});
input!(UiOpen {
    /// One root-relative document. Omit both path and paths, or pass an empty
    /// path, to list documents (pages then needs a nonempty path).
    pub path: Option<String>,
    /// One to three documents, in display order. Mutually exclusive with path.
    #[schemars(length(min = 1, max = 3))]
    pub paths: Option<Vec<String>>,
    /// Opt-in PNGs: 1-based pages applied to each document; at most five pages total.
    #[schemars(length(min = 1, max = 5))]
    pub pages: Option<Vec<usize>>,
    /// PNG resolution, 1..=150 (default 96). Requires pages.
    #[schemars(range(min = 1, max = 150))]
    pub dpi: Option<u32>,
});
input!(UiPreview {
    pub path: String,
    #[serde(default)] pub view: UiView,
});
input!(UiImage {
    pub path: String,
    pub id: String,
    #[serde(default)] pub view: UiView,
    pub sha256: Option<String>,
});
