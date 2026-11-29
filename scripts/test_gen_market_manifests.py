# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Check emitted host contracts, using literal independent target expectations."""

import json
import pytest
from gen_market_manifests import generate


TARGETS = ["macos-aarch64", "macos-x86_64", "linux-musl-x86_64", "linux-musl-aarch64", "windows-x86_64"]


@pytest.mark.parametrize("target", TARGETS)
@pytest.mark.parametrize("variant", ["full", "slim"])
def test_market_launches_are_native_and_target_specific(target, variant):
    outputs = generate("1.2.3")
    prefix = f"packaging/generated/{variant}/{target}/"
    assert prefix + "manifest.json" in outputs, "target MCPB manifest must be generated"
    mcpb = json.loads(outputs[prefix + "manifest.json"])
    executable = "jubarte.exe" if target.startswith("windows") else "jubarte"
    assert mcpb["manifest_version"] == "0.4"
    assert mcpb["version"] == "1.2.3"
    assert mcpb["server"]["type"] == "binary"
    assert mcpb["server"]["entry_point"] == f"skills/jubarte/bin/{executable}"
    config = mcpb["server"]["mcp_config"]
    assert config["command"] == "${__dirname}/skills/jubarte/bin/" + executable
    assert config["args"] == ["mcp", "--root", "${user_config.root}"]
    assert mcpb["user_config"]["root"]["type"] == "directory"
    assert mcpb["user_config"]["root"]["required"] is True
    assert not mcpb["compatibility"].get("runtimes")
    plugin = json.loads(outputs[prefix + ".claude-plugin/plugin.json"])
    assert plugin["skills"] == "./skills/"
    assert plugin["mcpServers"]["jubarte"]["command"] == "${CLAUDE_PLUGIN_ROOT}/skills/jubarte/bin/" + executable
    assert plugin["mcpServers"]["jubarte"]["args"] == ["mcp", "--root", "${user_config.root}"]
    gemini = json.loads(outputs[prefix + "gemini-extension.json"])
    assert gemini["mcpServers"]["jubarte"]["command"] == "${extensionPath}/skills/jubarte/bin/" + executable
    assert gemini["mcpServers"]["jubarte"]["args"] == ["mcp", "--root", "${workspacePath}"]
    codex = json.loads(outputs[prefix + ".codex-plugin/plugin.json"])
    assert codex["skills"] == "./skills/"
    registry = json.loads(outputs[prefix + "server.json"])
    assert registry["name"].endswith("/jubarte-" + variant + "-" + target)
    package = registry["packages"][0]
    assert package["registryType"] == "mcpb"
    assert package["transport"] == {"type": "stdio"}
    assert package["identifier"].endswith(f"jubarte-{variant}-1.2.3-{target}.mcpb")
    assert package["fileSha256"] == "0" * 64


def test_marketplace_lists_all_ten_qualified_artifacts():
    outputs = generate("1.2.3")
    assert ".claude-plugin/marketplace.json" in outputs
    market = json.loads(outputs[".claude-plugin/marketplace.json"])
    assert len(market["plugins"]) == 10
    assert len({p["name"] for p in market["plugins"]}) == 10


def test_marketplace_uses_installable_archives_and_kebab_names():
    import re

    outputs = generate("1.2.3")
    market = json.loads(outputs[".claude-plugin/marketplace.json"])
    for plugin in market["plugins"]:
        assert re.fullmatch(r"[a-z0-9-]+", plugin["name"])
        assert isinstance(plugin["source"], dict), "metadata-only directories are not installable plugins"
        assert plugin["source"]["source"] == "archive"
        assert plugin["source"]["url"].endswith(".zip")


def test_codex_skill_only_until_native_launch_variables_are_verified():
    plugin = json.loads(generate("1.2.3")[".codex-plugin/plugin.json"])
    assert "mcpServers" not in plugin


def test_integration_generator_detects_missing_changed_and_stale_outputs(tmp_path):
    from gen_market_manifests import main

    (tmp_path / "Cargo.toml").write_text('[workspace.package]\nversion="1.2.3"\n')
    args = ["--root", str(tmp_path)]
    assert main([*args, "--check"]) == 1
    assert main(args) == 0
    assert main([*args, "--check"]) == 0
    manifest = tmp_path / "gemini-extension.json"
    manifest.write_text("{}")
    assert main([*args, "--check"]) == 1
    assert main(args) == 0
    (tmp_path / "packaging/generated/stale.json").write_text("{}")
    assert main([*args, "--check"]) == 1


def test_claude_root_is_required_user_config_not_conditional_project_variable():
    for path, data in generate("1.2.3").items():
        if path.endswith("/plugin.json") and ".claude-plugin" in path:
            plugin = json.loads(data)
            assert plugin["mcpServers"]["jubarte"]["args"] == ["mcp", "--root", "${user_config.root}"]
            root = plugin["userConfig"]["root"]
            assert root["type"] == "directory"
            assert root["required"] is True
            assert root["title"] and root["description"]


@pytest.mark.parametrize("name", ["README.md", ".claude-plugin/icon.png", "nested/extra.txt"])
def test_integration_generator_refuses_unexpected_non_json_files(tmp_path, name):
    from gen_market_manifests import main

    (tmp_path / "Cargo.toml").write_text('[workspace.package]\nversion="1.2.3"\n')
    args = ["--root", str(tmp_path)]
    assert main(args) == 0
    extra = tmp_path / "packaging/generated/slim/macos-aarch64" / name
    extra.parent.mkdir(parents=True, exist_ok=True)
    extra.write_bytes(b"unexpected")
    assert main([*args, "--check"]) == 1
