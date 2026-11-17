# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests for sync_manifests.py: crate manifests written from the root's tables."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import sync_manifests as sm

ROOT = """\
[workspace]
members = [".", "crates/*"]

[workspace.package]
version = "1.2.3" # the release script bumps this
edition = "2024"
rust-version = "1.94"
authors = ["Jandira Technologies, LLC"]
license = "AGPL-3.0-only"
repository = "https://example.invalid/r"

[workspace.dependencies]
core = { path = "crates/core", version = "=1.2.3", default-features = false }
serde = { version = "1", features = ["derive"] }
sha1 = "0.11"
qx-old = { package = "quick-xml", version = "0.41", default-features = false }

[workspace.lints.rust]
unsafe_code = "deny"

[workspace.lints.clippy]
dbg_macro = "warn"

[package]
name = "facade"
version.workspace = true
"""

CRATE = """\
# SPDX header comment

[package]
name = "leaf"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
authors.workspace = true
license.workspace = true
repository.workspace = true
description = "A leaf"

[lints]
workspace = true

[features]
schema = ["core/schema"]

[dependencies]
core = { workspace = true } # the floor
serde = { workspace = true, optional = true, features = ["rc"] }
sha1 = { workspace = true }
qx-old = { workspace = true }
local-only = "2"

[target.'cfg(windows)'.dependencies]
sha1 = { workspace = true }

[dev-dependencies]
core = { workspace = true, features = ["test-support"] }
"""


def repo(crate: str = CRATE, root: str = ROOT) -> Path:
    d = Path(tempfile.mkdtemp(prefix="sync_manifests_"))
    (d / "Cargo.toml").write_text(root, encoding="utf-8")
    (d / "crates" / "leaf").mkdir(parents=True)
    (d / "crates" / "core").mkdir(parents=True)
    (d / "crates" / "leaf" / "Cargo.toml").write_text(crate, encoding="utf-8")
    (d / "crates" / "core" / "Cargo.toml").write_text('[package]\nname = "core"\nversion = "1.2.3"\n', encoding="utf-8")
    return d


def leaf(d: Path) -> str:
    return (d / "crates" / "leaf" / "Cargo.toml").read_text(encoding="utf-8")


class Sync(unittest.TestCase):
    def setUp(self) -> None:
        self.d = repo()
        self.changed = sm.sync(self.d)
        self.text = leaf(self.d)

    def test_package_fields_are_written_literally(self) -> None:
        for line in (
            'version = "1.2.3"',
            'edition = "2024"',
            'rust-version = "1.94"',
            'authors = ["Jandira Technologies, LLC"]',
            'license = "AGPL-3.0-only"',
            'repository = "https://example.invalid/r"',
        ):
            self.assertIn(line + "\n", self.text)
        self.assertNotIn(".workspace", self.text)
        self.assertIn('description = "A leaf"', self.text)

    def test_dependencies_take_the_root_spec_and_keep_their_own_keys(self) -> None:
        self.assertIn('core = { path = "../core", version = "=1.2.3", default-features = false } # the floor\n', self.text)
        self.assertIn('serde = { version = "1", features = ["derive", "rc"], optional = true }\n', self.text)
        self.assertIn('sha1 = { version = "0.11" }\n', self.text)
        self.assertIn('qx-old = { package = "quick-xml", version = "0.41", default-features = false }\n', self.text)
        self.assertIn(
            'core = { path = "../core", version = "=1.2.3", default-features = false, features = ["test-support"] }\n',
            self.text,
        )
        self.assertIn('local-only = "2"\n', self.text)
        self.assertNotIn("workspace = true", self.text)

    def test_target_tables_are_synced_too(self) -> None:
        win = self.text.split("[target.'cfg(windows)'.dependencies]", 1)[1]
        self.assertTrue(win.lstrip().startswith('sha1 = { version = "0.11" }'))

    def test_lints_are_the_root_tables(self) -> None:
        lints = self.text.split("[lints.rust]", 1)[1]
        self.assertIn('unsafe_code = "deny"', lints)
        self.assertIn(f'[lints.clippy] {sm.LINT_MARK}\ndbg_macro = "warn"', lints)
        self.assertNotIn("[lints]\nworkspace = true", self.text)
        self.assertIn("[features]", self.text)

    def test_the_result_is_valid_toml(self) -> None:
        import tomllib

        tomllib.loads(self.text)

    def test_the_root_is_never_rewritten(self) -> None:
        self.assertEqual((self.d / "Cargo.toml").read_text(encoding="utf-8"), ROOT)
        self.assertEqual(self.changed, [self.d / "crates" / "leaf" / "Cargo.toml"])

    def test_a_second_sync_changes_nothing(self) -> None:
        self.assertEqual(sm.sync(self.d), [])
        self.assertEqual(leaf(self.d), self.text)
        self.assertEqual(sm.stale(self.d), [])


class Check(unittest.TestCase):
    def synced(self) -> Path:
        d = repo()
        sm.sync(d)
        return d

    def bump_root(self, d: Path, old: str, new: str) -> None:
        p = d / "Cargo.toml"
        text = p.read_text(encoding="utf-8")
        self.assertIn(old, text)
        p.write_text(text.replace(old, new), encoding="utf-8")

    def test_an_unsynced_tree_is_stale(self) -> None:
        d = repo()
        self.assertEqual(sm.stale(d), [d / "crates" / "leaf" / "Cargo.toml"])

    def test_a_root_version_bump_makes_the_crates_stale_until_synced(self) -> None:
        d = self.synced()
        self.bump_root(d, 'version = "1.2.3" #', 'version = "1.3.0" #')
        self.bump_root(d, 'version = "=1.2.3"', 'version = "=1.3.0"')
        # both members: leaf's pins and package version, core's package version
        self.assertEqual(len(sm.stale(d)), 2)
        sm.sync(d)
        self.assertEqual(sm.stale(d), [])
        self.assertIn('version = "1.3.0"\n', leaf(d))
        self.assertIn('version = "=1.3.0"', leaf(d))
        self.assertNotIn("1.2.3", leaf(d))

    def test_a_root_dependency_upgrade_reaches_every_use(self) -> None:
        d = self.synced()
        self.bump_root(d, 'sha1 = "0.11"', 'sha1 = "0.12"')
        sm.sync(d)
        self.assertEqual(leaf(d).count('sha1 = { version = "0.12" }'), 2)

    def test_a_root_lint_change_reaches_the_crates(self) -> None:
        d = self.synced()
        self.bump_root(d, 'dbg_macro = "warn"', 'dbg_macro = "deny"')
        self.assertEqual(len(sm.stale(d)), 1)
        sm.sync(d)
        self.assertIn('dbg_macro = "deny"', leaf(d))

    def test_a_hand_edit_of_a_managed_version_is_stale(self) -> None:
        d = self.synced()
        p = d / "crates" / "leaf" / "Cargo.toml"
        p.write_text(p.read_text(encoding="utf-8").replace('version = "0.11"', 'version = "0.10"', 1), encoding="utf-8")
        self.assertEqual(sm.stale(d), [p])

    def test_main_check_exits_one_when_stale_and_zero_when_synced(self) -> None:
        d = repo()
        self.assertEqual(sm.main(["--root", str(d), "--check"]), 1)
        self.assertEqual(sm.main(["--root", str(d)]), 0)
        self.assertEqual(sm.main(["--root", str(d), "--check"]), 0)


if __name__ == "__main__":
    unittest.main()
