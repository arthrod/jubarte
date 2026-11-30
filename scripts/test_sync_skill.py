#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""Filesystem integration tests for the packaged skill gate."""
import tempfile
from pathlib import Path
import pytest
from sync_skill import snapshot

@pytest.mark.parametrize('name', ['café.md', 'two words.md', 'a:b.md'])
def test_unsafe_uri_name(name):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'SKILL.md').write_text('skill')
        (root / name).write_text('reference')
        with pytest.raises(ValueError, match='URI'):
            snapshot(root)

def test_missing_manifest():
    with tempfile.TemporaryDirectory() as tmp:
        with pytest.raises(ValueError, match=r'SKILL\.md'):
            snapshot(Path(tmp))

def test_valid_snapshot_and_symlink_rejected():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'SKILL.md').write_text('skill')
        assert snapshot(root) == {'SKILL.md': b'skill'}
        (root / 'alias.md').symlink_to(root / 'SKILL.md')
        with pytest.raises(ValueError, match='symlink'):
            snapshot(root)

def test_ci_and_release_run_sync_gate():
    root = Path(__file__).resolve().parent.parent
    for name in ['.github/workflows/ci.yml', 'scripts/release.sh']:
        assert 'scripts/sync_skill.py --check' in (root / name).read_text()
        # Review of #291: the sync check compares bytes only; the skill
        # checker validates limits, links and anchors of both copies.
        text = (root / name).read_text()
        assert 'scripts/check_skill_dir.py skills/jubarte' in text
        assert 'scripts/check_skill_dir.py crates/jubarte-mcp/skill/jubarte' in text


@pytest.mark.parametrize('swap', ['directory to file', 'file to directory'])
def test_sync_replaces_a_directory_with_a_file_and_back(swap):
    # Review of #291 (CodeRabbit, CodeAnt): the write must not meet the old shape.
    import shutil
    import subprocess
    import sys
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'scripts').mkdir()
        shutil.copyfile(Path(__file__).with_name('sync_skill.py'), root / 'scripts/sync_skill.py')
        source = root / 'skills/jubarte'
        destination = root / 'crates/jubarte-mcp/skill/jubarte'
        for folder in (source, destination):
            (folder / 'references').mkdir(parents=True)
            (folder / 'SKILL.md').write_text('skill')
        old, new = (destination, source) if swap == 'directory to file' else (source, destination)
        (old / 'references/guide.md').mkdir()
        (old / 'references/guide.md/intro.md').write_text('intro')
        (new / 'references/guide.md').write_text('guide')
        if swap == 'file to directory':
            assert (source / 'references/guide.md').is_dir()
            assert (destination / 'references/guide.md').is_file()
        else:
            assert (source / 'references/guide.md').is_file()
            assert (destination / 'references/guide.md').is_dir()
        result = subprocess.run([sys.executable, str(root / 'scripts/sync_skill.py')], capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
        assert snapshot(root / 'crates/jubarte-mcp/skill/jubarte') == snapshot(root / 'skills/jubarte')

@pytest.mark.parametrize('existing_copy', [False, True])
def test_sync_creates_or_repairs_missing_manifest(existing_copy):
    import shutil
    import subprocess
    import sys
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'scripts').mkdir()
        shutil.copyfile(Path(__file__).with_name('sync_skill.py'), root / 'scripts/sync_skill.py')
        source = root / 'skills/jubarte'
        source.mkdir(parents=True)
        (source / 'SKILL.md').write_text('skill')
        destination = root / 'crates/jubarte-mcp/skill/jubarte'
        if existing_copy:
            destination.mkdir(parents=True)
            (destination / 'stale.md').write_text('stale')
        result = subprocess.run([sys.executable, str(root / 'scripts/sync_skill.py')], capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
        assert snapshot(destination) == snapshot(source)


@pytest.mark.parametrize('stray', ['.DS_Store', 'references/notes.txt', 'link.md'])
def test_sync_writes_over_stray_files_and_check_still_reports_them(stray):
    # Review of #327 (CodeRabbit): the copy is generated output. A stray file
    # in it (Finder litter, a non-Markdown file, a link) failed the write
    # that should repair it; --check must keep reporting one.
    import shutil
    import subprocess
    import sys
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'scripts').mkdir()
        shutil.copyfile(Path(__file__).with_name('sync_skill.py'), root / 'scripts/sync_skill.py')
        source = root / 'skills/jubarte'
        destination = root / 'crates/jubarte-mcp/skill/jubarte'
        for folder in (source, destination):
            (folder / 'references').mkdir(parents=True)
            (folder / 'SKILL.md').write_text('skill')
            (folder / 'references/guide.md').write_text('guide')
        if stray == 'link.md':
            (destination / stray).symlink_to(destination / 'SKILL.md')
        else:
            (destination / stray).write_bytes(b'litter')
        script = [sys.executable, str(root / 'scripts/sync_skill.py')]
        check = subprocess.run([*script, '--check'], capture_output=True, text=True)
        assert check.returncode != 0
        result = subprocess.run(script, capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
        assert not (destination / stray).exists() and not (destination / stray).is_symlink()
        assert snapshot(destination) == snapshot(source)
        check = subprocess.run([*script, '--check'], capture_output=True, text=True)
        assert check.returncode == 0, check.stdout + check.stderr
