#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""Check the resolved binding render features offline (no binding source builds)."""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent


def main():
    failures = []
    for binding, feature in [('jubarte-wasm', 'pdf'), ('jubarte-python', 'render')]:
        result = subprocess.run(
            ['cargo', 'tree', '--offline', '--locked', '--manifest-path',
             str(ROOT / binding / 'Cargo.toml'), '--no-default-features',
             '--features', feature, '-e', 'features', '-i', 'jubarte-render'],
            check=True, text=True, capture_output=True,
            env=dict(os.environ, CARGO_BUILD_JOBS='4'),
        )
        if 'jubarte-render feature "embedded-fonts"' not in result.stdout:
            failures.append(f'{binding}/{feature}: missing jubarte-render/embedded-fonts')
        else:
            print(f'{binding}/{feature}: embedded-fonts resolved')
    if failures:
        raise SystemExit('\n'.join(failures))


if __name__ == '__main__':
    main()
