// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Jubarte's synchronous entry point for the stdio MCP server.

#![forbid(unsafe_code)]

use std::{
    borrow::Cow,
    io,
    path::{Path, PathBuf},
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
    _root: confinement::Root,
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("jubarte", env!("CARGO_PKG_VERSION")))
        .with_instructions("Jubarte works with Word documents within the configured root. This server currently exposes empty tool and resource catalogs.")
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
        .build()?;
    runtime.block_on(async move {
        let service = match (Server { _root: root })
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
