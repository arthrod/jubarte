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
        with pytest.raises(ValueError, match='SKILL.md'):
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
