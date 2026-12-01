# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""#312: the source plugin marketplace is pinned to a release's real digests."""

import hashlib
import json
from pathlib import Path

import pytest

from gen_market_manifests import MARKETPLACE, check_marketplace, encode, marketplace
from pin_marketplace import pin

VERSION = "1.2.3"



def archives(data: dict) -> list[dict]:
    """The archive plugins; the repository plugin (source "./") has no digest."""
    return [p for p in data["plugins"] if isinstance(p["source"], dict)]

def released(version: str = VERSION) -> dict:
    data = marketplace(version)
    for n, plugin in enumerate(archives(data), start=1):
        plugin["source"]["sha256"] = f"{n:064x}"
    return data


def release_dir(tmp_path: Path, data: dict, *, list_marketplace: bool = True, sums: dict | None = None) -> Path:
    folder = tmp_path / "release"
    folder.mkdir()
    body = encode(data)
    (folder / "marketplace.json").write_bytes(body)
    lines = {p["source"]["url"].rsplit("/", 1)[1]: p["source"]["sha256"] for p in archives(data)}
    lines.update(sums or {})
    if list_marketplace:
        lines["marketplace.json"] = hashlib.sha256(body).hexdigest()
    (folder / "SHA256SUMS.txt").write_text("".join(f"{h}  {n}\n" for n, h in sorted(lines.items())))
    return folder


@pytest.fixture
def root(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    (repo / ".claude-plugin").mkdir(parents=True)
    (repo / MARKETPLACE).write_bytes(encode(marketplace("1.2.2")))
    return repo


def test_a_release_pins_the_source_marketplace(tmp_path, root):
    data = released()
    assert pin(release_dir(tmp_path, data), VERSION, root) is True
    assert json.loads((root / MARKETPLACE).read_text()) == data
    again = tmp_path / "again"
    again.mkdir()
    assert pin(release_dir(again, data), VERSION, root) is False, "a second pin changes nothing"


@pytest.mark.parametrize(
    "spoil",
    [
        "zero digest",
        "digest disagrees with SHA256SUMS",
        "marketplace not in SHA256SUMS",
        "template mismatch",
        "other version",
    ],
)
def test_a_doubtful_release_is_refused_and_the_source_is_untouched(tmp_path, root, spoil):
    before = (root / MARKETPLACE).read_bytes()
    data = released()
    kwargs = {}
    if spoil == "zero digest":
        archives(data)[0]["source"]["sha256"] = "0" * 64
    elif spoil == "digest disagrees with SHA256SUMS":
        name = archives(data)[1]["source"]["url"].rsplit("/", 1)[1]
        kwargs["sums"] = {name: "f" * 64}
    elif spoil == "marketplace not in SHA256SUMS":
        kwargs["list_marketplace"] = False
    elif spoil == "template mismatch":
        archives(data)[2]["source"]["url"] = "https://example.com/evil.zip"
    elif spoil == "other version":
        data = released("1.2.4")
    with pytest.raises(ValueError):
        pin(release_dir(tmp_path, data, **kwargs), VERSION, root)
    assert (root / MARKETPLACE).read_bytes() == before


def test_the_check_accepts_the_template_and_a_pinned_file():
    check_marketplace(marketplace(VERSION))
    check_marketplace(released())


@pytest.mark.parametrize("field", ["name", "url", "sha256"])
def test_the_check_refuses_drift(field):
    data = released()
    if field == "name":
        data["plugins"][0]["name"] = "jubarte-other"
    elif field == "url":
        archives(data)[0]["source"]["url"] += "x"
    else:
        archives(data)[0]["source"]["sha256"] = "XYZ"
    with pytest.raises(ValueError):
        check_marketplace(data)


def test_a_version_bump_leaves_the_source_marketplace_alone(tmp_path):
    from gen_market_manifests import generate

    assert MARKETPLACE not in generate("9.9.9")
