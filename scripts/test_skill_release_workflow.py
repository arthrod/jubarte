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


def test_build_checks_packs_sizes_then_separate_job_attests_every_skill_artifact():
    job = workflow()['skill']
    text = runs(job)
    for command in ['scripts/package_skill.py', 'scripts/check_skill_package.py',
                    'pnpm --dir packaging/mcpb exec mcpb', 'sizes', 'rust:1-alpine']:
        assert command in text
    assert not re.search(r'\b(npm|npx)\b', text)
    assert job['permissions'] == {'contents': 'read'}
    attest = next(s for s in workflow()['skill-attest']['steps'] if s.get('uses', '').startswith('actions/attest-build-provenance@'))
    assert 'dist/*.zip' in attest['with']['subject-path']
    assert 'dist/*.mcpb' in attest['with']['subject-path']
    for s in job['steps']:
        if 'uses' in s:
            assert re.fullmatch(r'[^@]+@[0-9a-f]{40}', s['uses'])
        assert 'secrets.' not in s.get('run', '')


def test_gate_precedes_every_publication_and_preserves_attested_skill_bytes():
    jobs = workflow()
    release = jobs['release']
    assert 'skill-attest' in release['needs']
    text = runs(release)
    assert text.index('scripts/check_skill_release.py') < text.index('gh release create')
    assert '--prepare' not in text and '--stage dist' in text
    downloads = [s for s in jobs['skill-gate']['steps'] if s.get('with', {}).get('pattern') == 'skill-*']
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


def test_mcpb_execution_has_no_attestation_authority_and_uses_integrity_lock():
    jobs = workflow()
    skill = jobs['skill']
    assert skill['permissions'] == {'contents': 'read'}
    assert not any('attest' in s.get('uses', '') for s in skill['steps'])
    text = runs(skill)
    assert 'pnpm dlx' not in text
    assert 'pnpm --dir packaging/mcpb install --frozen-lockfile --ignore-scripts' in text
    assert 'pnpm --dir packaging/mcpb exec mcpb' in text
    import json
    package = json.loads((ROOT / 'packaging/mcpb/package.json').read_text())
    lock = yaml.safe_load((ROOT / 'packaging/mcpb/pnpm-lock.yaml').read_text())
    assert package['dependencies'] == {'@anthropic-ai/mcpb': '2.1.2'}
    assert lock['importers']['.']['dependencies']['@anthropic-ai/mcpb']['specifier'] == '2.1.2'
    for dep in lock['packages'].values():
        assert dep['resolution']['integrity'].startswith('sha512-')
    gate = jobs['skill-gate']
    assert gate['permissions'] == {'contents': 'read'}
    assert 'skill' in gate['needs']
    assert '--prepare' in runs(gate) and '--stage' in runs(gate)
    attest = jobs['skill-attest']
    assert 'skill-gate' in attest['needs']
    assert attest['permissions'] == {'contents': 'read', 'id-token': 'write', 'attestations': 'write'}
    steps = attest['steps']
    check = next(i for i,s in enumerate(steps) if 'check_skill_release.py' in s.get('run', ''))
    sign = next(i for i,s in enumerate(steps) if 'attest-build-provenance' in s.get('uses', ''))
    assert check < sign
    assert '--prepare' not in runs(attest)  # verify the gate's recorded digests, never regenerate
    assert any(s.get('with', {}).get('name') == 'skill-checked' for s in steps)
    assert 'skill-attest' in jobs['release']['needs']
