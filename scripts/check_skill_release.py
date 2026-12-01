#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Validate native skill assets; prepare real hashes, then verify before staging."""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
import zipfile

from check_skill_package import (
    Entry, FULL_ARCHIVE_BOUND, archive_content, archive_entries, check_entries, check_tree, record_kind,
)
from gen_market_manifests import ROOT, TARGETS, RELEASED_VARIANTS, PLUGIN_ICON, canonical_record, encode, manifests, row_names, record_name
from gen_market_manifests import marketplace as template_marketplace
from package_skill import check_binary, package_files, user_readme, gemini_context


def artifact_names(version: str) -> set[str]:
    return {name for v in RELEASED_VARIANTS for t in TARGETS for name in row_names(version, v, t)}


def check_inventory(paths: list[Path], version: str) -> dict[str, Path]:
    expected = artifact_names(version)
    counts = Counter(p.name for p in paths)
    problems = []
    for name in sorted(expected):
        if counts[name] == 0:
            problems.append(f"missing {name}")
        elif counts[name] != 1:
            problems.append(f"duplicate {name}")
    problems.extend(f"unexpected skill artifact {name}" for name in sorted(counts.keys() - expected))
    if problems:
        raise ValueError('; '.join(problems))
    return {p.name: p for p in paths}


def inventory(folder: Path, version: str) -> dict[str, Path]:
    paths = []
    for path in folder.rglob('*'):
        if path.is_symlink():
            raise ValueError(f"symlink in release: {path}")
        if path.is_file() and (path.suffix == '.mcpb' or (path.name.startswith(('jubarte-skill', 'jubarte-plugin')) and path.suffix == '.zip')):
            paths.append(path)
    return check_inventory(paths, version)


def checked_skill(path: Path, variant: str, target: str) -> tuple[dict, dict[str, bytes]]:
    with zipfile.ZipFile(path) as archive:
        entries = archive_entries(archive, variant)
    check_entries(entries, variant)  # Preflight BEFORE extraction: duplicates, paths, budgets.
    files = {e.name: e.content for e in entries if e.kind == 'file'}
    expected = set(package_files(ROOT, target, b''))
    if {e.name for e in entries} != expected or any(e.kind != 'file' for e in entries):
        raise ValueError(f"skill inventory differs from packager: {path.name}")
    binary = 'bin/' + TARGETS[target]['exe']
    if binary not in files:
        raise ValueError(f"missing binary for target {target}")
    check_binary(files[binary], target)
    with tempfile.TemporaryDirectory(prefix='.skill-check-', dir=path.parent) as temporary:
        root = Path(temporary) / 'jubarte'
        root.mkdir()
        for name, content in files.items():
            dest = root / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(content)
        measured = check_tree(root, variant, path)
    return measured, files


def checked_wrapper(path: Path, files: dict[str, bytes], version: str, variant: str, target: str, mcpb_sha256: str) -> None:
    with zipfile.ZipFile(path) as archive:
        infos = archive.infolist()
        entries = []
        for info in infos:
            # The skill ZIP's guard (archive_entries): Python cuts a name at
            # NUL, so the name it reports must be the one the record holds.
            if info.orig_filename != info.filename:
                raise ValueError(f"unsafe archive name: {info.orig_filename!r}")
            entries.append(Entry(info.filename.rstrip('/') if info.is_dir() else info.filename,
                                 info.file_size, record_kind(info), b'{}' if info.filename.endswith('.json') else b''))
        check_entries(entries, 'full')
        remaining = FULL_ARCHIVE_BOUND
        payload = {}
        for info in infos:
            content = archive_content(archive, info, remaining)
            remaining -= len(content)
            if not info.is_dir():
                payload[info.filename] = content
    expected_skill = {'skills/jubarte/' + n: b for n, b in files.items()}
    actual_skill = {n: b for n, b in payload.items() if n.startswith('skills/jubarte/')}
    if actual_skill != expected_skill:
        raise ValueError(f"wrapper payload differs from skill ZIP: {path.name}")
    expected_manifests = manifests(version, target, variant, mcpb_sha256=mcpb_sha256)
    if path.suffix == '.mcpb':
        expected_manifests = {'manifest.json': expected_manifests['manifest.json']}
    for name, content in expected_manifests.items():
        if payload.get(name) != content:
            raise ValueError(f"wrapper manifest differs: {path.name}/{name}")
    expected_content = {'README.md': user_readme(variant, target, path.suffix == '.mcpb', version)}
    if path.suffix != '.mcpb':
        expected_content['GEMINI.md'] = gemini_context(ROOT)
        expected_content[PLUGIN_ICON] = (ROOT / PLUGIN_ICON).read_bytes()
    for name, content in expected_content.items():
        if payload.get(name) != content:
            raise ValueError(f"wrapper content differs: {path.name}/{name}")
    allowed = set(expected_skill) | set(expected_manifests) | set(expected_content)
    if set(payload) != allowed:
        raise ValueError(f"unexpected or missing wrapper files: {path.name}")


def artifacts(folder: Path, version: str) -> tuple[dict[str, Path], dict]:
    paths = inventory(folder, version)
    sizes = {}
    for variant in RELEASED_VARIANTS:
        for target in TARGETS:
            skill, desktop, plugin = row_names(version, variant, target)
            measured, files = checked_skill(paths[skill], variant, target)
            for name in (desktop, plugin):
                checked_wrapper(paths[name], files, version, variant, target,
                                hashlib.sha256(paths[desktop].read_bytes()).hexdigest())
            sizes[f'{variant}/{target}'] = measured
    return paths, sizes


def metadata(paths: dict[str, Path], sizes: dict, version: str) -> dict[str, bytes]:
    outputs = {}
    marketplace = template_marketplace(version)
    hashes = {n: hashlib.sha256(p.read_bytes()).hexdigest() for n, p in sorted(paths.items())}
    for variant in RELEASED_VARIANTS:
        for target in TARGETS:
            record = json.loads(manifests(version, target, variant)['server.json'])
            record['packages'][0]['fileSha256'] = hashes[row_names(version, variant, target)[1]]
            outputs[record_name(variant, target)] = encode(record)
    # The one server the Registry publishes (arthrod/jubarte#336): the PyPI
    # launcher and every target's full .mcpb, measured.
    outputs['server.json'] = encode(canonical_record(
        version, {target: hashes[row_names(version, 'full', target)[1]] for target in TARGETS}))
    for plugin in marketplace['plugins']:
        if not isinstance(plugin['source'], dict):
            continue
        plugin['source']['sha256'] = hashes[plugin['source']['url'].rsplit('/', 1)[1]]
    outputs['marketplace.json'] = encode(marketplace)
    outputs['sizes.json'] = encode(sizes)
    outputs['skill-artifact-digests.json'] = encode(hashes)
    return outputs


def prepare(folder: Path, version: str) -> None:
    paths, sizes = artifacts(folder, version)
    for name, data in metadata(paths, sizes, version).items():
        destination = folder / name
        # Never silently repair an already filled (possibly corrupted) manifest.
        if destination.exists() and destination.read_bytes() != data:
            raise ValueError(f"existing metadata/hash differs: {name}")
    for name, data in metadata(paths, sizes, version).items():
        (folder / name).write_bytes(data)


def check_release(folder: Path, version: str, stage: Path | None = None) -> dict:
    paths, sizes = artifacts(folder, version)
    expected = metadata(paths, sizes, version)
    for name, data in expected.items():
        candidates = list(folder.rglob(name))
        if len(candidates) != 1 or candidates[0].read_bytes() != data:
            raise ValueError(f"missing, duplicate or mismatched metadata/hash: {name}")
    if stage is not None:
        stage.mkdir(parents=True, exist_ok=True)
        sources = {**paths, **{name: folder / name for name in expected}}
        # Preflight the entire destination before copying any asset.
        for name in sources:
            if (stage / name).exists() or (stage / name).is_symlink():
                raise ValueError(f"refusing to overwrite staged asset: {name}")
        # Copy into a temporary folder inside `stage` first, so a failed copy
        # stages nothing and the renames into place stay on `stage`'s own
        # file system (its parent can be another: a mounted volume).
        temporary = Path(tempfile.mkdtemp(prefix=".stage-", dir=stage))
        try:
            for name, source in sources.items():
                shutil.copyfile(source, temporary / name)
            for name in sources:
                (temporary / name).replace(stage / name)
        finally:
            shutil.rmtree(temporary, ignore_errors=True)
    return sizes


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('--version', required=True)
    parser.add_argument('--prepare', action='store_true', help='validate assets, then fill real hashes')
    parser.add_argument('--stage', type=Path, help='copy verified assets and metadata for publication')
    args = parser.parse_args(argv)
    try:
        if args.prepare:
            prepare(args.directory, args.version)
        sizes = check_release(args.directory, args.version, args.stage)
    except (ValueError, OSError, zipfile.BadZipFile) as error:
        print(f'REFUSED: {error}', file=sys.stderr)
        return 1
    print(f'PASS: {len(sizes)} target/variant pairs; 10 skill ZIPs, 10 MCPBs, 10 market ZIPs; hashes and budgets verified')
    return 0


if __name__ == '__main__':
    sys.exit(main())
