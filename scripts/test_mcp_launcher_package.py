# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""The `jubarte-mcp` PyPI launcher (jubarte-python/mcp, arthrod/jubarte#336):
`uvx jubarte-mcp` starts the MCP server on any platform, and the MCP Registry
proves the package is ours by the `mcp-name` line in its README."""

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGE = ROOT / "jubarte-python" / "mcp"


def project() -> dict:
    return tomllib.loads((PACKAGE / "pyproject.toml").read_text())["project"]


def engine_version() -> str:
    return tomllib.loads((ROOT / "jubarte-python" / "compat" / "pyproject.toml").read_text())["project"]["version"]


def test_the_launcher_is_named_and_versioned_with_the_engine():
    meta = project()
    assert meta["name"] == "jubarte-mcp"
    assert meta["version"] == engine_version()
    assert meta["dependencies"] == [f"jubarte-docx[mcp]=={meta['version']}"]


def test_the_command_is_the_engines_mcp_server():
    assert project()["scripts"] == {"jubarte-mcp": "jubarte.mcp_server:main"}


def test_the_readme_names_the_registry_server():
    readme = (PACKAGE / project()["readme"]).read_text()
    assert "mcp-name: io.github.jandira-tech/jubarte" in readme
    assert "uvx jubarte-mcp" in readme
