// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Filesystem authority for MCP document operations.

use jubarte_edit::publication::OutputRoot;
use std::{
    io::{self, Read},
    path::Path,
};

/// An open directory capability, never an ambient pathname at request time.
/// Outputs must be new: existing input aliases, including hard links with
/// nlink > 1, are refused by the atomic no-clobber installation.
pub struct Root {
    output: OutputRoot,
}

impl Root {
    /// Open the configured absolute root once, before serving requests.
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "MCP root must be absolute",
            ));
        }
        let canonical = path.canonicalize()?;
        Ok(Self {
            output: OutputRoot::open(&canonical)?,
        })
    }

    /// Read regular input bytes without reopening the root by pathname.
    pub fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        validate_path(path)?;
        let mut file = self.output.open_regular(Path::new(path))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Publish a new output. Never truncate, replace or write to existing files.
    pub fn publish_new(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        validate_path(path)?;
        self.output
            .publish(&[(path.into(), bytes)], false)
            .map(|_| ())
            .map_err(io::Error::other)
    }
}

fn validate_path(path: &str) -> io::Result<()> {
    OutputRoot::validate_path(Path::new(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_confinement_path_policy() {
        for path in [
            "",
            "..",
            "../sentinel",
            "/etc/passwd",
            "a/../b",
            "./a",
            "a//b",
            "a/",
            "C:\\file",
            "C:file",
            "\\\\server\\share",
            "a\\b",
            "a\0b",
            "NUL",
            "nul.txt",
            "COM1",
            "LPT9",
            "file:stream",
            "x.",
            "x ",
        ] {
            assert!(validate_path(path).is_err(), "accepted {path:?}");
        }
        for path in ["input.docx", "folder/合同.docx", "new folder/out.pdf"] {
            assert!(validate_path(path).is_ok(), "refused {path:?}");
        }
    }
}
