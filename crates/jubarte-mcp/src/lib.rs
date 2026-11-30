// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Jubarte's synchronous entry point for the stdio MCP server.

#![forbid(unsafe_code)]

use std::{
    borrow::Cow,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use rmcp::{
    ServerHandler, ServiceExt,
    model::{Implementation, ProtocolVersion, ServerCapabilities, ServerConfig},
    service::{QuitReason, ServerInitializeError},
};

/// Startup or transport failure. Protocol errors are sent as JSON-RPC instead.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Configuration for a single stdio server.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    /// Existing absolute directory, canonicalized before the server starts.
    pub root: PathBuf,
}

struct Server {
    root: Arc<confinement::Root>,
}

impl ServerHandler for Server {
    // rmcp retains recognized methods with malformed params as CustomRequest.
    async fn on_custom_request(
        &self,
        request: rmcp::model::CustomRequest,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CustomResult, rmcp::ErrorData> {
        match request.method.as_str() {
            "skills/get" | "resources/read" | "resources/directory/read" => {
                Err(rmcp::ErrorData::invalid_params(
                    format!(
                        "invalid parameters for {}: expected a string uri",
                        request.method
                    ),
                    None,
                ))
            }
            _ => Err(rmcp::ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                request.method,
                None,
            )),
        }
    }

    async fn list_skills(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListSkillsResult, rmcp::ErrorData> {
        Ok(skills::list())
    }

    async fn list_resources(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListResourcesResult, rmcp::ErrorData> {
        let mut resources = skills::resources();
        resources.resources.push(ui::resource());
        Ok(resources)
    }

    async fn get_skill(
        &self,
        request: rmcp::model::GetSkillRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::GetSkillResult, rmcp::ErrorData> {
        skills::get(&request.uri)
    }

    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, rmcp::ErrorData> {
        if request.uri == ui::URI {
            ui::read().map(Into::into)
        } else {
            skills::read(&request.uri).map(Into::into)
        }
    }

    async fn read_resource_directory(
        &self,
        request: rmcp::model::ReadResourceDirectoryRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceDirectoryResult, rmcp::ErrorData> {
        skills::directory(&request.uri)
    }

    async fn list_tools(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListToolsResult, rmcp::ErrorData> {
        Ok(rmcp::model::ListToolsResult::with_all_items(
            tools::catalog(),
        ))
    }
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        if !tools::catalog()
            .iter()
            .any(|tool| tool.name == request.name)
        {
            return Err(rmcp::ErrorData::invalid_params("unknown tool", None));
        }
        Ok(tools::call(
            Arc::clone(&self.root),
            request.name.into_owned(),
            serde_json::Value::Object(request.arguments.unwrap_or_default()),
            context.ct,
        )
        .await
        .into())
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_extensions_with(std::collections::BTreeMap::from([(
                    "io.modelcontextprotocol/ui".into(),
                    serde_json::json!({"mimeTypes":["text/html;profile=mcp-app"]}).as_object().unwrap().clone(),
                )]))
                .enable_skills_with_directory_read()
                .build(),
        )
        .with_server_info(Implementation::new("jubarte", env!("CARGO_PKG_VERSION")))
        .with_instructions("Jubarte works with Word documents within the configured root. Document tools publish only new root-relative outputs.")
    }

    // The SDK's discover and initialize handlers both use this list and get_info.
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2025_11_25, ProtocolVersion::V_2026_07_28])
    }
}

/// Resolve an existing absolute directory before starting the server.
///
/// Returns the canonical path (including symlink resolution). Invalid input
/// and filesystem failures retain their `io::ErrorKind` for callers.
pub fn resolve_root(path: &Path) -> Result<PathBuf, Error> {
    if !path.is_absolute() {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "MCP root must be absolute").into(),
        );
    }
    let root = path.canonicalize().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("MCP root cannot be resolved {}: {error}", path.display()),
        )
    })?;
    if !root.is_dir() {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "MCP root must be a directory").into(),
        );
    }
    Ok(root)
}

/// Run until stdin closes. Call from synchronous code, outside a Tokio runtime.
///
/// Only rmcp's transport writes stdout. The caller may report returned failures
/// to stderr. EOF is successful both during discovery and after initialization.
///
/// Once the root and the runtime are ready, the session turns off font-index
/// writes for the rest of the process
/// ([`jubarte_render::convert::disable_font_index_writes`]). A startup that
/// fails leaves them on.
pub fn serve_stdio(opts: &ServeOptions) -> Result<(), Error> {
    let resolved = resolve_root(&opts.root)?;
    let root = confinement::Root::open(&resolved).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("MCP root {}: {error}", resolved.display()),
        )
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .thread_stack_size(8 * 1024 * 1024)
        .build()?;
    // Before the first request, never before startup succeeds.
    jubarte_render::convert::disable_font_index_writes();
    runtime.block_on(async move {
        let service = match (Server {
            root: Arc::new(root),
        })
        .serve(rmcp::transport::stdio())
        .await
        {
            Ok(service) => service,
            Err(ServerInitializeError::ConnectionClosed(_)) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        match service.waiting().await? {
            QuitReason::JoinError(error) => Err(error.into()),
            _ => Ok(()),
        }
    })
}

pub mod confinement;

mod tools;

mod skills;

mod ui;

#[cfg(test)]
#[path = "../build_support.rs"]
mod build_support;
