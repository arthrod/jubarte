# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
#
# SPDX-License-Identifier: Apache-2.0
"""deny.toml pins each workspace crate's build script by SHA-256
(`[[bans.build.bypass]]`). A script edited without a re-pin fails
cargo-deny in CI (#313); this test fails first, locally and without
cargo-deny installed."""

import hashlib
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def workspace_build_scripts(root: Path) -> dict[str, Path]:
    """Package name -> build.rs for every workspace crate that has one."""
    found: dict[str, Path] = {}
    for manifest in [root / "Cargo.toml", *sorted(root.glob("crates/*/Cargo.toml"))]:
        package = tomllib.loads(manifest.read_text()).get("package")
        if not package:
            continue
        script = manifest.parent / package.get("build", "build.rs")
        if script.is_file():
            found[package["name"]] = script
    return found


def stale_pins(root: Path) -> list[str]:
    deny = tomllib.loads((root / "deny.toml").read_text())
    scripts = workspace_build_scripts(root)
    problems = []
    for bypass in deny.get("bans", {}).get("build", {}).get("bypass", []):
        name, pinned = bypass["name"], bypass.get("build-script")
        if name not in scripts or pinned is None:
            continue
        actual = hashlib.sha256(scripts[name].read_bytes()).hexdigest()
        if actual != pinned:
            problems.append(f"{name}: deny.toml pins {pinned}, {scripts[name].relative_to(root)} is {actual}")
    return problems


class DenyBuildPins(unittest.TestCase):
    def test_every_workspace_build_script_pin_matches_the_file(self):
        self.assertEqual(stale_pins(ROOT), [])

    def test_a_stale_pin_is_reported(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "crates/demo").mkdir(parents=True)
            (root / "Cargo.toml").write_text("[workspace]\n")
            (root / "crates/demo/Cargo.toml").write_text('[package]\nname = "demo"\n')
            (root / "crates/demo/build.rs").write_text("fn main() {}\n")
            (root / "deny.toml").write_text(
                '[[bans.build.bypass]]\nname = "demo"\nbuild-script = "' + "0" * 64 + '"\n'
            )
            self.assertEqual(len(stale_pins(root)), 1)


if __name__ == "__main__":
    unittest.main()
