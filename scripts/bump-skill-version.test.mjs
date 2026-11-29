// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as bump from './bump-version.mjs';

test('skill metadata version moves without changing body or other metadata', () => {
  const source = '---\nname: jubarte\nmetadata:\n  author: Jandira\n  version: "0.20.0"\n---\nversion: "0.20.0"\n';
  assert.equal(bump.bumpSkillVersion(source, '0.21.0'), source.replace('  version: "0.20.0"', '  version: "0.21.0"'));
});
