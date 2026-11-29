# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Pure deterministic ZIP tests; filesystem integration tests are labelled below."""

import io
import stat
import zipfile

import pytest
from package_skill import zip_bytes


def test_zip_is_sorted_reproducible_with_fixed_metadata_and_executable_mode():
    files = {
        "bin/jubarte": b"native executable",
        "SKILL.md": b"---\nname: jubarte\n---\n",
        "references/a.md": b"hello\r\n",
    }
    first = zip_bytes(files)
    assert first.startswith(b"PK"), "packager must emit a ZIP"
    assert first == zip_bytes(dict(reversed(list(files.items()))))
    with zipfile.ZipFile(io.BytesIO(first)) as archive:
        assert archive.namelist() == ["jubarte/SKILL.md", "jubarte/bin/jubarte", "jubarte/references/a.md"]
        for info in archive.infolist():
            assert archive.read(info) == files[info.filename.removeprefix("jubarte/")]
            assert info.date_time == (1980, 1, 1, 0, 0, 0)
            assert info.extra == info.comment == b""
            mode = info.external_attr >> 16
            assert stat.S_ISREG(mode)
            assert stat.S_IMODE(mode) == (0o755 if "/bin/" in info.filename else 0o644)


@pytest.mark.parametrize("path", ["../escape", "/absolute", "bin/../bad"])
def test_zip_refuses_unsafe_names(path):
    with pytest.raises(ValueError, match="path"):
        zip_bytes({path: b"x"})


def test_windows_executable_has_unix_execute_bits_too():
    data = zip_bytes({"bin/jubarte.exe": b"MZ"})
    assert data.startswith(b"PK")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        assert stat.S_IMODE(archive.infolist()[0].external_attr >> 16) == 0o755


def test_integration_packages_canonical_bytes_and_stages_native_wrapper(tmp_path):
    from pathlib import Path
    from package_skill import package
    from check_skill_package import check_tree

    root = Path(__file__).resolve().parents[1]
    binary = tmp_path / "native"
    binary.write_bytes(b"native test fixture")
    stage = tmp_path / "market"
    archive = package(root, "slim", "macos-aarch64", binary, tmp_path / "one", stage)
    second = package(root, "slim", "macos-aarch64", binary, tmp_path / "two")
    import tomllib

    version = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    assert archive.name == f"jubarte-skill-slim-{version}-macos-aarch64.zip"
    assert archive.read_bytes() == second.read_bytes()
    extracted = stage / "skills/jubarte"
    for source in (root / "skills/jubarte").rglob("*"):
        if source.is_file():
            assert (extracted / source.relative_to(root / "skills/jubarte")).read_bytes() == source.read_bytes()
    assert (extracted / "bin/jubarte").stat().st_mode & 0o111 == 0o111
    assert check_tree(extracted, "slim", archive)["executable"] == 19
    assert (stage / "manifest.json").is_file()
    with pytest.raises(ValueError, match="new"):
        package(root, "slim", "macos-aarch64", binary, tmp_path / "three", stage)


def test_integration_binary_symlink_is_refused(tmp_path):
    from pathlib import Path
    from package_skill import package, main

    binary = tmp_path / "native"
    binary.write_bytes(b"x")
    link = tmp_path / "link"
    link.symlink_to(binary)
    with pytest.raises(ValueError, match="symlink"):
        package(Path(__file__).resolve().parents[1], "slim", "macos-aarch64", link, tmp_path / "out")
    assert (
        main(
            [
                "--variant",
                "slim",
                "--target",
                "windows-x86_64",
                "--binary",
                str(link),
                "--output",
                str(tmp_path / "out"),
            ]
        )
        == 1
    )


def test_integration_package_cli_full_windows(tmp_path):
    from package_skill import main

    binary = tmp_path / "native"
    binary.write_bytes(b"MZ")
    assert (
        main(
            [
                "--variant",
                "full",
                "--target",
                "windows-x86_64",
                "--binary",
                str(binary),
                "--output",
                str(tmp_path / "out"),
            ]
        )
        == 0
    )
    [archive] = (tmp_path / "out").glob("*.zip")
    with zipfile.ZipFile(archive) as zipped:
        assert zipped.read("jubarte/bin/jubarte.exe") == b"MZ"
