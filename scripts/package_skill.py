#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Build a deterministic skill ZIP and optionally stage a native market wrapper."""

from __future__ import annotations

import argparse
import hashlib
import io
from pathlib import Path
import re
import shutil
import stat
import struct
import sys
import tempfile
import zipfile

from check_skill_package import FULL_ARCHIVE_BOUND, Entry, check_entries, check_tree, tree_entries
from gen_market_manifests import ROOT, TARGETS, VARIANTS, PLUGIN_ICON, manifests, slug, version_at, row_names
from sync_license_files import bundle


def check_binary(data: bytes, target: str) -> None:
    """Attest container format and CPU, not ABI, signatures or executability."""
    row = TARGETS[target]
    identity = None
    if len(data) >= 32 and data[:4] in {b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf"}:
        endian = "<" if data[:4] == b"\xcf\xfa\xed\xfe" else ">"
        cpu, _, kind = struct.unpack_from(endian + "III", data, 4)
        if kind == 2:
            identity = ("darwin", {0x01000007: "x64", 0x0100000C: "arm64"}.get(cpu))
    elif len(data) >= 64 and data[:5] == b"\x7fELF\x02" and data[5] in {1, 2}:
        endian = "<" if data[5] == 1 else ">"
        kind, cpu = struct.unpack_from(endian + "HH", data, 16)
        if kind in {2, 3}:
            identity = ("linux", {62: "x64", 183: "arm64"}.get(cpu))
    elif len(data) >= 64 and data[:2] == b"MZ":
        offset = struct.unpack_from("<I", data, 60)[0]
        if offset >= 64 and len(data) >= offset + 264 and data[offset : offset + 4] == b"PE\0\0":
            cpu = struct.unpack_from("<H", data, offset + 4)[0]
            magic = struct.unpack_from("<H", data, offset + 24)[0]
            if magic == 0x20B:
                identity = ("win32", {0x8664: "x64"}.get(cpu))
    if identity != (row["platform"], row["arch"]):
        raise ValueError(f"binary format/CPU does not match target {target} ({row['rust']})")


def zip_bytes(files: dict[str, bytes]) -> bytes:
    check_entries([Entry(name, len(data), content=data) for name, data in files.items()], "full")
    output = io.BytesIO()
    # STORE avoids compressor-version differences and preserves deterministic bytes.
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_STORED) as archive:
        for name, data in sorted(files.items()):
            info = zipfile.ZipInfo("jubarte/" + name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | (0o755 if name.startswith("bin/") else 0o644)) << 16
            archive.writestr(info, data)
    return output.getvalue()


def user_readme(variant: str, target: str, desktop: bool, version: str) -> bytes:
    executable = TARGETS[target]["exe"]
    install = (
        "Open the .mcpb file in Claude Desktop and select an existing absolute Document folder when prompted."
        if desktop
        else f"Install in Claude Code 2.1.275 or later after this release is published:\n\n"
        f"/plugin install {slug(variant, target)} --marketplace jandira-tech/jubarte\n\n"
        "For older Claude Code, use the two-step form with the released marketplace:\n\n"
        f"/plugin marketplace add https://github.com/jandira-tech/jubarte/releases/download/v{version}/marketplace.json\n"
        f"/plugin install {slug(variant, target)}@jubarte\n\n"
        "Choose an existing absolute Document folder when prompted."
    )
    return (
        "# Jubarte\n\n" + install + "\n\n"
        f"For another MCP client, configure the bundled executable directly:\n\n"
        f"skills/jubarte/bin/{executable} mcp --root /absolute/documents\n\n"
        "Jubarte reads and writes documents within that folder. "
        "Use new output paths to preserve your originals.\n\n"
        + (
            "Slim uses installed fonts for PDF/PNG rendering; run the bundled executable "
            "with doctor --json to inspect available fonts.\n"
            if variant == "slim"
            else ""
        )
    ).encode()


def gemini_context(root: Path) -> bytes:
    return (root / "GEMINI.md").read_bytes()


def stage_wrapper(
    root: Path,
    folder: Path,
    files: dict[str, bytes],
    version: str,
    target: str,
    variant: str,
    archive: Path,
    desktop: bool,
) -> None:
    if folder.exists() or folder.is_symlink():
        raise ValueError("market directory must be new (refusing stale files)")
    folder.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=folder.name + ".partial-", dir=folder.parent) as temporary:
        staging = Path(temporary) / "payload"
        staged = staging / "skills/jubarte"
        for name, data in files.items():
            path = staged / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(0o755 if name.startswith("bin/") else 0o644)
        # Desktop has no Registry record; market wrappers require the final bundle.
        digest = "0" * 64 if desktop else hashlib.sha256(
            (archive.parent / row_names(version, variant, target)[1]).read_bytes()
        ).hexdigest()
        for name, data in manifests(version, target, variant, mcpb_sha256=digest).items():
            if desktop and name != "manifest.json":
                continue
            path = staging / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        if not desktop:
            (staging / "GEMINI.md").write_bytes(gemini_context(root))
            (staging / PLUGIN_ICON).write_bytes((root / PLUGIN_ICON).read_bytes())
        (staging / "README.md").write_bytes(user_readme(variant, target, desktop, version))
        check_tree(staged, variant, archive)
        staging.rename(folder)


def package_files(root: Path, target: str, binary_data: bytes) -> dict[str, bytes]:
    """The exact payload inventory, shared with the release gate."""
    row = TARGETS[target]
    skill = root / "skills/jubarte"
    inventory = tree_entries(skill)
    check_entries(inventory, "full")
    files = {entry.name: (skill / entry.name).read_bytes() for entry in inventory if entry.kind == "file"}
    if "SKILL.md" not in files or any(name != "SKILL.md" and not name.startswith("references/") for name in files):
        raise ValueError("skill source must contain SKILL.md and references only")
    files["bin/" + row["exe"]] = binary_data
    for name in ["LICENSE", "NOTICE"]:
        files[name] = (root / name).read_bytes()
    # The crate notice points to the embedded gzip with its complete UI notices.
    # Use the engine aggregator without reading Python or UI sources.
    files["THIRD_PARTY_NOTICES.md"] = bundle(root).encode()
    return files


def package(
    root: Path,
    variant: str,
    target: str,
    binary: Path,
    output: Path,
    market_dir: Path | None = None,
    mcpb_dir: Path | None = None,
) -> Path:
    version = version_at(root)
    if not re.fullmatch(r"[0-9A-Za-z.+-]+", version):
        raise ValueError("unsafe version")
    if binary.is_symlink() or not binary.is_file():
        raise ValueError("binary must be a regular file, not a symlink")
    binary_data = binary.read_bytes()
    check_binary(binary_data, target)
    files = package_files(root, target, binary_data)
    check_entries([Entry(name, len(data), content=data) for name, data in files.items()], variant)
    # The release gate reads a full archive only up to this bound.
    if variant == "full" and sum(len(data) for data in files.values()) > FULL_ARCHIVE_BOUND:
        raise ValueError(f"full archive bytes: over {FULL_ARCHIVE_BOUND}")
    output.mkdir(parents=True, exist_ok=True)
    archive = output / row_names(version, variant, target)[0]
    # Nothing is published unless every step succeeds: the archive takes its
    # name last, and a wrapper staged before a failure is removed.
    partial = archive.with_name(archive.name + ".partial")
    staged: list[Path] = []
    try:
        partial.write_bytes(zip_bytes(files))
        for folder, desktop in ((market_dir, False), (mcpb_dir, True)):
            if folder is not None:
                stage_wrapper(root, folder, files, version, target, variant, partial, desktop)
                staged.append(folder)
        partial.replace(archive)
    except BaseException:
        partial.unlink(missing_ok=True)
        for folder in staged:
            shutil.rmtree(folder, ignore_errors=True)
        raise
    return archive


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--variant", choices=VARIANTS, required=True)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument(
        "--market-dir",
        type=Path,
        help="new directory for Claude/Gemini/Codex wrapper; records the digest of the .mcpb already in --output",
    )
    parser.add_argument(
        "--mcpb-dir",
        type=Path,
        help="new directory containing only the Claude Desktop bundle; package it before --market-dir, in its own call",
    )
    args = parser.parse_args(argv)
    if args.market_dir is not None and args.mcpb_dir is not None:
        # The market wrapper records the .mcpb's digest: in one call it was
        # staged before that .mcpb existed, or beside a stale one (#327).
        print(
            "REFUSED: --market-dir and --mcpb-dir in one call; run --mcpb-dir, "
            "write the .mcpb into --output, then run --market-dir",
            file=sys.stderr,
        )
        return 1
    try:
        print(package(args.root, args.variant, args.target, args.binary, args.output, args.market_dir, args.mcpb_dir))
    except (ValueError, OSError) as error:
        print(f"REFUSED: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
