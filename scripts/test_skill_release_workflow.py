# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Filesystem integration checks of the release dependency graph and build contract."""
import re
from pathlib import Path

import yaml
from gen_market_manifests import TARGETS

ROOT = Path(__file__).resolve().parents[1]


def workflow():
    return yaml.safe_load((ROOT / '.github/workflows/release.yml').read_text())['jobs']


def runs(job):
    return '\n'.join(s.get('run', '') for s in job['steps'])


def test_skill_matrix_comes_from_packaging_table_and_reuses_native_runners():
    jobs = workflow()
    assert jobs['skill']['strategy']['matrix'] == '${{ fromJSON(needs.version.outputs.skill-matrix) }}'
    assert 'skill-matrix' in jobs['version']['outputs']
    assert 'TARGETS' in runs(jobs['version'])
    assert len(TARGETS) == 5
    script = (ROOT / 'scripts/build_skill.sh').read_text()
    assert 'cargo build --locked --profile skill' in script
    assert '--no-default-features --features cli,mcp,fast-alloc' in script
    assert '--features mcp' in script
    assert script.index('cp ') < script.index('--no-default-features')
    assert 'CARGO_BUILD_JOBS=4' in script
    assert 'CARGO_TARGET_DIR' not in script


def test_build_checks_packs_sizes_and_attests_every_skill_artifact():
    job = workflow()['skill']
    text = runs(job)
    for command in ['scripts/package_skill.py', 'scripts/check_skill_package.py',
                    'pnpm dlx @anthropic-ai/mcpb@2.1.2', 'sizes', 'rust:1-alpine']:
        assert command in text
    assert not re.search(r'\b(npm|npx)\b', text)
    assert job['permissions'] == {'contents': 'read', 'id-token': 'write', 'attestations': 'write'}
    attest = next(s for s in job['steps'] if s.get('uses', '').startswith('actions/attest-build-provenance@'))
    assert 'dist/*.zip' in attest['with']['subject-path']
    assert 'dist/*.mcpb' in attest['with']['subject-path']
    for s in job['steps']:
        if 'uses' in s:
            assert re.fullmatch(r'[^@]+@[0-9a-f]{40}', s['uses'])
        assert 'secrets.' not in s.get('run', '')


def test_gate_precedes_every_publication_and_preserves_attested_skill_bytes():
    jobs = workflow()
    release = jobs['release']
    assert 'skill' in release['needs']
    text = runs(release)
    assert text.index('scripts/check_skill_release.py') < text.index('gh release create')
    assert '--prepare' in text and '--stage dist' in text
    downloads = [s for s in release['steps'] if s.get('with', {}).get('pattern') == 'skill-*']
    assert len(downloads) == 1
    assert downloads[0]['with'].get('merge-multiple', False) is False
    assert 'jubarte-skill-*|*jubarte-plugin-*) continue' in text
    for name in ['publish-crates', 'publish-pypi', 'publish-npm', 'publish-mcp-registry']:
        assert 'release' in jobs[name]['needs']


def test_registry_uses_guarded_oidc_never_interactive_or_static_tokens():
    job = workflow()['publish-mcp-registry']
    text = runs(job)
    assert '::warning::' in text
    assert 'MCP_REGISTRY_NAMESPACE' in str(job)
    assert 'mcp-publisher login github-oidc' in text
    assert 'mcp-publisher publish' in text
    assert 'login github --' not in text and 'secrets.' not in str(job)
    assert 'sha256sum -c' in text
    assert job['permissions'] == {'contents': 'read', 'id-token': 'write'}
