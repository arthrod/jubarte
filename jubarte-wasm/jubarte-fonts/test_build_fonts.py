# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""The font pack's build refuses every file the lock does not name.

The pack's font files are a build output: `fonts.lock.json` says which
google/fonts commit they come from, what each upstream file hashes to,
and what every face in `fonts/` is made of. Two things must never pass
unnoticed: an upstream file that is not the one the lock pins (a
download that is not what it claims to be), and a face that is not the
instancing the lock names (a build that drifted).

This test holds both refusals, and the check that the pack's own faces
are font programs. The refusals need neither the network nor fontTools:
the test writes a little lock of its own and tampers with it, so they are
proved on files the test made. The last check reads the pack itself, and
is skipped when the pack is not built.

Run:

    uv run --with pytest --with 'fonttools==4.69.1' \
        pytest -q jubarte-wasm/jubarte-fonts/test_build_fonts.py
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import re
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / "build_fonts.py"
LOCK = HERE / "fonts.lock.json"

# A google/fonts commit: 40 hex digits, never a branch name.
COMMIT_URL = re.compile(
    r"^https://raw\.githubusercontent\.com/google/fonts/[0-9a-f]{40}/.+$"
)


def load_script():
    """The build script, loaded from its own folder."""
    spec = importlib.util.spec_from_file_location("build_fonts", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def tiny_lock(upstream: bytes, output_sha256: str) -> dict:
    """A lock of one upstream file and one output, both made up.

    The output is a copy of the upstream file, so the build needs no
    fontTools to make it and the test needs no font to check it.
    """
    commit = "0" * 40
    return {
        "version": 1,
        "generator": {
            "fonttools": "4.69.1",
            "upstream_repo": "https://github.com/google/fonts",
            "upstream_commit": commit,
        },
        "recipe_defaults": {
            "instancer": {"inplace": False, "update_font_names": True, "optimize": True},
            "drop_tables": ["fvar", "gvar", "avar", "HVAR", "VVAR", "MVAR", "STAT"],
        },
        "upstream": [
            {
                "path": "ofl/test/Test.ttf",
                "url": f"https://raw.githubusercontent.com/google/fonts/{commit}/ofl/test/Test.ttf",
                "sha256": sha256(upstream),
                "bytes": len(upstream),
            }
        ],
        "outputs": [
            {
                "file": "fonts/Test.ttf",
                "sha256": output_sha256,
                "bytes": len(upstream),
                "from": "ofl/test/Test.ttf",
                "recipe": {"kind": "copy"},
            }
        ],
    }


def cache_with(tmp_path: Path, upstream: bytes, name: str = "Test.ttf") -> Path:
    """A cache holding one upstream file."""
    cache = tmp_path / name
    path = cache / "ofl" / "test" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(upstream)
    return cache


def test_a_tampered_upstream_file_is_refused(tmp_path):
    """A download that is not the file the lock pins is an error."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock = tiny_lock(upstream, sha256(upstream))
    cache = cache_with(tmp_path, b"a tampered upstream file\n", "Tampered.ttf")
    lock["upstream"][0]["path"] = "ofl/test/Tampered.ttf"

    with pytest.raises(build_fonts.FontPackError) as caught:
        build_fonts.fetch(lock, cache)

    assert "ofl/test/Tampered.ttf" in str(caught.value)


def test_a_tampered_output_is_refused(tmp_path):
    """A face that is not the instancing the lock names is an error."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    wrong = sha256(b"another file entirely\n")
    lock = tiny_lock(upstream, wrong)
    cache = cache_with(tmp_path, upstream)

    with pytest.raises(build_fonts.FontPackError) as caught:
        build_fonts.build(lock, cache, tmp_path / "pack")

    assert "fonts/Test.ttf" in str(caught.value)


def test_the_build_writes_the_file_the_lock_names(tmp_path):
    """The build makes the file the lock names, byte for byte."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock = tiny_lock(upstream, sha256(upstream))
    cache = cache_with(tmp_path, upstream)
    pack = tmp_path / "pack"

    build_fonts.build(lock, cache, pack)

    assert (pack / "fonts" / "Test.ttf").read_bytes() == upstream


def test_the_check_refuses_a_tampered_file(tmp_path):
    """A file in the pack that is not the one the lock names is an error."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock = tiny_lock(upstream, sha256(upstream))
    pack = tmp_path / "pack"
    (pack / "fonts").mkdir(parents=True)
    (pack / "fonts" / "Test.ttf").write_bytes(b"a tampered output file\n")

    with pytest.raises(build_fonts.FontPackError) as caught:
        build_fonts.check(lock, pack)

    assert "fonts/Test.ttf" in str(caught.value)


def test_the_check_passes_over_the_files_that_are_right(tmp_path):
    """A pack whose files are the ones the lock names passes."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock = tiny_lock(upstream, sha256(upstream))
    pack = tmp_path / "pack"
    (pack / "fonts").mkdir(parents=True)
    (pack / "fonts" / "Test.ttf").write_bytes(upstream)

    build_fonts.check(lock, pack)


def test_the_check_says_nothing_about_the_files_that_are_absent(tmp_path):
    """A checkout with no built fonts yet is not an error."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock = tiny_lock(upstream, sha256(upstream))

    build_fonts.check(lock, tmp_path / "pack")


def test_the_check_command_fails_on_a_tampered_file(tmp_path):
    """`--check` on the command line fails, and names the file."""
    build_fonts = load_script()
    upstream = b"the upstream file\n"
    lock_path = tmp_path / "fonts.lock.json"
    lock_path.write_text(json.dumps(tiny_lock(upstream, sha256(upstream))), encoding="utf-8")
    pack = tmp_path / "pack"
    (pack / "fonts").mkdir(parents=True)
    (pack / "fonts" / "Test.ttf").write_bytes(b"a tampered output file\n")

    code = build_fonts.main(["--check", "--pack", str(pack), "--lock", str(lock_path)])

    assert code != 0


def test_the_lock_pins_a_commit_and_never_a_branch():
    """Every upstream file comes from one google/fonts commit."""
    lock = json.loads(LOCK.read_text(encoding="utf-8"))

    commit = lock["generator"]["upstream_commit"]
    assert re.fullmatch(r"[0-9a-f]{40}", commit), commit
    for entry in lock["upstream"]:
        assert COMMIT_URL.match(entry["url"]), entry["url"]
        assert "/main/" not in entry["url"], entry["url"]
        assert entry["url"].split("/")[5] == commit, entry["url"]
        assert len(entry["sha256"]) == 64, entry


def test_the_lock_pins_every_file_the_manifest_names():
    """Every font the manifest lists is an output of the lock."""
    manifest = json.loads((HERE / "manifest.json").read_text(encoding="utf-8"))
    lock = json.loads(LOCK.read_text(encoding="utf-8"))
    outputs = {entry["file"] for entry in lock["outputs"]}

    for entry in manifest["fonts"]:
        assert entry["file"] in outputs, entry["file"]


def test_the_pack_on_disk_holds_the_files_the_lock_names():
    """The files of the pack that are there are the ones the lock names."""
    build_fonts = load_script()
    lock = json.loads(LOCK.read_text(encoding="utf-8"))
    pack = HERE

    build_fonts.check(lock, pack)


def test_every_font_file_of_the_pack_is_a_font_program():
    """Each face the pack holds is a font program a reader can open.

    The renderer embeds these programs in a PDF, so a file that is not a
    font program is a pack that cannot be shipped. The check needs the
    built pack: a checkout that has not built it yet is whole.
    """
    files = sorted((HERE / "fonts").glob("*.ttf"))
    if not files:
        pytest.skip(
            "the pack is not built: build_fonts.py makes the font files "
            "(uv run --script jubarte-wasm/jubarte-fonts/build_fonts.py)"
        )
    from fontTools.ttLib import TTFont

    for path in files:
        font = TTFont(path, lazy=True)
        try:
            assert "glyf" in font, f"{path.name} has no outlines"
            assert font["head"].unitsPerEm, f"{path.name} has no em"
        finally:
            font.close()


if __name__ == "__main__":
    sys.exit(pytest.main([__file__, "-v"]))