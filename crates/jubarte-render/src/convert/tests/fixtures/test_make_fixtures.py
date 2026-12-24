# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""The fixture cutter reads a licence from the pack it is given.

`make_fixtures.py --pack DIR` cuts the faces out of DIR; the licence that
travels with each face comes from the same DIR, checked against DIR's own
lock (review of #441: it was read from the default pack, which may not be
built). The test writes a little pack of its own, so it needs neither the
network nor fontTools.

Run:

    uv run --with pytest pytest -q \
        crates/jubarte-render/src/convert/tests/fixtures/test_make_fixtures.py
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent


def load_make_fixtures():
    spec = importlib.util.spec_from_file_location("make_fixtures", HERE / "make_fixtures.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules["make_fixtures"] = module
    spec.loader.exec_module(module)
    return module


def write_pack(pack: Path, name: str, text: bytes, *, lock_sha: str | None = None) -> None:
    (pack / "fonts").mkdir(parents=True)
    (pack / "fonts" / name).write_bytes(text)
    sha = lock_sha or hashlib.sha256(text).hexdigest()
    lock = {"outputs": [{"file": f"fonts/{name}", "sha256": sha}]}
    (pack / "fonts.lock.json").write_text(json.dumps(lock), encoding="utf-8")


def test_the_licence_comes_from_the_pack_given(tmp_path: Path) -> None:
    make_fixtures = load_make_fixtures()
    pack = tmp_path / "pack"
    write_pack(pack, "OFL-test.txt", b"the pack's own licence\n")
    out = tmp_path / "out"
    out.mkdir()
    make_fixtures.licence(pack, out / "OFL-test.txt", "OFL-test.txt")
    assert (out / "OFL-test.txt").read_bytes() == b"the pack's own licence\n"


def test_a_licence_the_packs_lock_does_not_pin_is_refused(tmp_path: Path) -> None:
    make_fixtures = load_make_fixtures()
    pack = tmp_path / "pack"
    write_pack(pack, "OFL-test.txt", b"tampered\n", lock_sha="0" * 64)
    with pytest.raises(SystemExit, match="sha256"):
        make_fixtures.licence(pack, tmp_path / "OFL-test.txt", "OFL-test.txt")


def test_a_licence_the_packs_lock_does_not_name_is_refused(tmp_path: Path) -> None:
    make_fixtures = load_make_fixtures()
    pack = tmp_path / "pack"
    write_pack(pack, "OFL-test.txt", b"text\n")
    with pytest.raises(SystemExit, match=r"no output names fonts/OFL-other\.txt"):
        make_fixtures.licence(pack, tmp_path / "OFL-other.txt", "OFL-other.txt")


def test_a_cut_whose_metrics_differ_leaves_no_file_behind(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Review of #441 (CodeAnt): the cut is verified before it is written.
    A face whose metrics changed is refused, and neither it nor a staging
    file is left where the fixture goes."""
    pytest.importorskip("fontTools")
    make_fixtures = load_make_fixtures()
    source = HERE.parents[3] / "assets" / "fonts" / "LiberationSerif-Regular.ttf"
    real = make_fixtures.metrics
    calls = []

    def drifting(font):
        found = dict(real(font))
        calls.append(found)
        if len(calls) > 1:
            found["head.unitsPerEm"] = -1
        return found

    monkeypatch.setattr(make_fixtures, "metrics", drifting)
    out = tmp_path / "out"
    out.mkdir()
    destination = out / "Cut-Regular.ttf"
    with pytest.raises(SystemExit, match="not the source's metrics"):
        make_fixtures.cut(source, destination)
    assert list(out.iterdir()) == [], "the refused cut left a file behind"


def test_a_cut_that_keeps_the_metrics_is_written(tmp_path: Path) -> None:
    pytest.importorskip("fontTools")
    make_fixtures = load_make_fixtures()
    source = HERE.parents[3] / "assets" / "fonts" / "LiberationSerif-Regular.ttf"
    destination = tmp_path / "Cut-Regular.ttf"
    make_fixtures.cut(source, destination)
    assert destination.is_file()
    assert [p.name for p in tmp_path.iterdir()] == ["Cut-Regular.ttf"], "no staging file is left"
