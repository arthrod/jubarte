# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""scripts/publish.sh, the one-command release: its notes file, its readiness
checks, the release.sh call it builds, the upstream sync and the App Store
phase. Every outside command (curl, gh, security, xcrun, the app's scripts)
is a stub on PATH. Run: uv run --no-project --python 3.12 python scripts/test_publish_sh.py
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PUBLISH = HERE / "publish.sh"


def write_exe(path: Path, body: str) -> None:
    path.write_text("#!/bin/bash\n" + body)
    path.chmod(0o755)


class Base(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="publish_sh_"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        self.log = self.tmp / "calls.log"

    def run_fn(self, body: str, **env: str) -> subprocess.CompletedProcess[str]:
        """Sources publish.sh (main does not run when sourced) and runs body."""
        script = f'source "{PUBLISH}"\n{body}\n'
        full = dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}", CALLS=str(self.log), **env)
        return subprocess.run(
            ["bash", "-c", script], env=full, capture_output=True, text=True, timeout=120,
            stdin=subprocess.DEVNULL,
        )

    def calls(self) -> list[str]:
        return self.log.read_text().splitlines() if self.log.exists() else []


class Notes(Base):
    def test_a_section_joins_its_lines_and_leaves_out_the_guidance(self) -> None:
        notes = self.tmp / "notes.md"
        notes.write_text(
            "# title\n\n## changelog\n> guidance\nFirst line\n  second line  \n\n## crates\nCrates text\n"
        )
        r = self.run_fn(f'note "{notes}" changelog; note "{notes}" crates; note "{notes}" npm')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(r.stdout, "First line second line\nCrates text\n\n")

    def test_init_writes_every_section_empty_and_refuses_to_overwrite(self) -> None:
        notes = self.tmp / "w" / "notes.md"
        r = self.run_fn("init_notes 9.9.9", JUBARTE_NOTES=str(notes))
        self.assertEqual(r.returncode, 0, r.stderr)
        text = notes.read_text()
        for key in ("changelog", "crates", "npm", "pypi", "github", "docs"):
            self.assertIn(f"## {key}\n", text)
        r = self.run_fn(f'for k in $NOTE_KEYS; do printf "[%s]" "$(note "{notes}" $k)"; done')
        self.assertEqual(r.stdout, "[]" * 6)
        r = self.run_fn("init_notes 9.9.9", JUBARTE_NOTES=str(notes))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("exists", r.stderr)


class Packages(Base):
    def test_the_crates_are_publish_crates_sh_s_list_in_order(self) -> None:
        r = self.run_fn("workspace_crates")
        crates = r.stdout.split()
        self.assertEqual(crates[0], "jubarte-dom")
        self.assertEqual(crates[-1], "jubarte")
        self.assertIn("jubarte-mcp", crates)
        self.assertEqual(len(crates), 10)

    def test_the_npm_packages_are_the_two_package_json_names(self) -> None:
        r = self.run_fn("npm_packages")
        self.assertEqual(r.stdout.split(), ["jubarte-wasm", "jubarte-redlines"])


class Changelog(Base):
    LOG = (
        "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- a thing (#1)\n\n"
        "## [0.20.0] - 2026-11-23\n\n- old\n\n"
        "[0.20.0]: https://github.com/jandira-tech/jubarte/releases/tag/v0.20.0\n"
    )

    def promote(self, text: str) -> tuple[subprocess.CompletedProcess[str], str]:
        d = self.tmp / "repo"
        d.mkdir()
        (d / "CHANGELOG.md").write_text(text)
        r = self.run_fn(f'cd "{d}"; promote_changelog 0.21.0')
        return r, (d / "CHANGELOG.md").read_text()

    def test_unreleased_becomes_the_dated_section_with_its_footer(self) -> None:
        r, out = self.promote(self.LOG)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertRegex(
            out, r"## \[Unreleased\]\n\n## \[0\.21\.0\] - \d{4}-\d{2}-\d{2}\n\n### Added\n\n- a thing \(#1\)"
        )
        self.assertIn(
            "[0.21.0]: https://github.com/jandira-tech/jubarte/releases/tag/v0.21.0\n"
            "[0.20.0]: https://github.com/jandira-tech/jubarte/releases/tag/v0.20.0\n",
            out,
        )
        self.assertEqual(out.count("## [Unreleased]"), 1)

    def test_an_empty_unreleased_section_is_refused(self) -> None:
        r, out = self.promote(self.LOG.replace("### Added\n\n- a thing (#1)\n\n", ""))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("nothing to release", r.stderr)
        self.assertNotIn("0.21.0", out)

    def test_a_section_already_there_is_left_alone(self) -> None:
        text = self.LOG.replace("## [Unreleased]\n", "## [Unreleased]\n\n## [0.21.0] - 2026-12-01\n")
        r, out = self.promote(text)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(out, text)


class Tools(Base):
    def test_the_tool_list_is_release_sh_s_preflight_list(self) -> None:
        r = self.run_fn("release_tools")
        tools = r.stdout.split()
        for t in ("cargo", "cargo-deny", "cargo-semver-checks", "gitleaks", "wasm-pack", "uvx"):
            self.assertIn(t, tools)


class Registries(Base):
    def curl(self, missing: str = "") -> None:
        # curl -sS -o /dev/null -w %{http_code} -A UA --max-time 20 URL
        write_exe(
            self.bin / "curl",
            f"""url="${{@: -1}}"
case "$url" in */{missing}|*/{missing}/json) printf 404 ;; *) printf 200 ;; esac
""",
        )

    def test_a_crate_crates_io_has_never_seen_needs_a_token(self) -> None:
        self.curl("jubarte-mcp")
        home = self.tmp / "cargo"
        home.mkdir()
        r = self.run_fn(
            'check_crates; echo "new=[$NEW_CRATES] fails=$FAILS"', CARGO_HOME=str(home), CARGO_REGISTRY_TOKEN=""
        )
        self.assertIn("FAIL  crates.io", r.stdout)
        self.assertIn("new=[ jubarte-mcp] fails=1", r.stdout)

    def test_with_a_token_a_new_crate_is_a_warning_and_publishes_from_here(self) -> None:
        self.curl("jubarte-mcp")
        r = self.run_fn('check_crates; echo "new=[$NEW_CRATES] fails=$FAILS warns=$WARNS"', CARGO_REGISTRY_TOKEN="t")
        self.assertIn("--local-publish-crates", r.stdout)
        self.assertIn("new=[ jubarte-mcp] fails=0 warns=1", r.stdout)

    def test_every_crate_present_is_ok(self) -> None:
        self.curl("none")
        r = self.run_fn('check_crates; echo "new=[$NEW_CRATES] fails=$FAILS"')
        self.assertIn("ok    crates.io", r.stdout)
        self.assertIn("new=[] fails=0", r.stdout)

    def test_a_registry_that_does_not_answer_fails_rather_than_reading_as_new(self) -> None:
        write_exe(self.bin / "curl", "printf 000\n")
        r = self.run_fn('check_crates; echo "new=[$NEW_CRATES] fails=$FAILS"')
        self.assertIn("HTTP 000", r.stdout)
        self.assertIn("new=[] fails=1", r.stdout)

    def test_a_missing_pypi_project_fails(self) -> None:
        self.curl("jubarte-docx")
        r = self.run_fn('check_pypi; echo "fails=$FAILS"')
        self.assertIn("jubarte-docx(404)", r.stdout)
        self.assertIn("fails=1", r.stdout)


class GithubSettings(Base):
    SET = "MCP_REGISTRY_NAMESPACE\\tx\\nMCP_PUBLISHER_VERSION\\tv1.2.3\\nMCP_PUBLISHER_SHA256\\tabc\\n"

    def gh(self, variables: str, rulesets: str = "release tags", tag_policy: str = "v*") -> None:
        write_exe(
            self.bin / "gh",
            f"""echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) echo '{tag_policy}' ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) echo '{tag_policy}' ;;
  "api repos/jandira-tech/jubarte/environments"*) echo release ;;
  "api repos/jandira-tech/jubarte/rulesets"*) echo '{rulesets}' ;;
  "variable list"*) printf '{variables}' ;;
  *) echo "unexpected gh $*" >&2; exit 9 ;;
esac
""",
        )

    def test_unset_mcp_variables_fail_and_name_the_setup(self) -> None:
        self.gh("LINUX_RUNNER\\tubuntu-latest\\n")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("MCP_REGISTRY_NAMESPACE MCP_PUBLISHER_VERSION MCP_PUBLISHER_SHA256", r.stdout)
        self.assertIn("--setup-mcp", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_set_mcp_variables_pass(self) -> None:
        self.gh(self.SET)
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("ok    mcp", r.stdout)
        self.assertIn("fails=0", r.stdout)

    def test_unprotected_release_tags_fail_and_name_the_setup(self) -> None:
        # #332: without the ruleset anyone who can push may push a v* tag.
        self.gh(self.SET, rulesets="")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("FAIL  tags", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_an_environment_any_ref_may_deploy_to_fails(self) -> None:
        # #332: the release environment takes only the v* tags.
        self.gh(self.SET, tag_policy="")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("FAIL  github", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_setup_github_protects_the_tags_and_both_environments(self) -> None:
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo "" ;;
  "api repos/jandira-tech/jubarte/environments/signing --jq"*) echo '[{"type":"User","id":7}]' ;;
  "api repos/jandira-tech/jubarte/environments/release --jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertIn("gh api -X POST repos/jandira-tech/jubarte/rulesets --input -", log)
        self.assertIn('"include":["refs/tags/v*"]', log)
        for env in ("release", "signing"):
            self.assertIn(f"gh api -X PUT repos/jandira-tech/jubarte/environments/{env} --input -", log)
            self.assertIn(
                f"gh api -X POST repos/jandira-tech/jubarte/environments/{env}/deployment-branch-policies", log
            )
        # The signing environment keeps the reviewer it had.
        self.assertIn('"reviewers":[{"type":"User","id":7}]', log)


class Signing(Base):
    """#334: self-update trusts a release key the maintainer holds offline."""

    UPDATE = HERE.parent / "crates" / "jubarte-cli" / "src" / "update.rs"

    def setUp(self) -> None:
        super().setUp()
        self.keys = self.tmp / "keys"
        self.update = self.tmp / "update.rs"
        self.update.write_text(self.UPDATE.read_text())
        self.env = f'SIGNING_KEYS="{self.keys}"; UPDATE_RS="{self.update}"'

    def test_no_trusted_key_fails_and_names_the_setup(self) -> None:
        r = self.run_fn(f'{self.env}; check_signing; echo "fails=$FAILS"')
        self.assertIn("FAIL  signing", r.stdout)
        self.assertIn("--setup-signing", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_committed_key_the_updater_does_not_trust_fails(self) -> None:
        self.keys.mkdir()
        (self.keys / "release-signing.pub").write_bytes(bytes(range(32)))
        r = self.run_fn(f'{self.env}; check_signing; echo "fails=$FAILS"')
        self.assertIn("RELEASE_KEYS", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_setup_signing_keeps_the_private_key_out_of_the_repository(self) -> None:
        r = self.run_fn(f'{self.env}; JUBARTE_SIGNING_KEY="{HERE.parent}/x.key" setup_signing 0.21.0')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("outside the repository", r.stderr)

    def test_setup_signing_generates_stores_and_trusts_the_key(self) -> None:
        key = self.tmp / "secure" / "release.key"
        write_exe(
            self.bin / "zipsign",
            """echo "zipsign $*" >> "$CALLS"
[ "$1" = gen-key ] || exit 9
printf 'PRIVATE' > "$2"
printf '\\001\\002\\003\\004\\005\\006\\007\\010\\011\\012\\013\\014\\015\\016\\017\\020\\021\\022\\023\\024\\025\\026\\027\\030\\031\\032\\033\\034\\035\\036\\037\\040' > "$3"
""",
        )
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "secret set"*) echo "stdin=$(cat)" >> "$CALLS" ;;
  "api user"*) echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" ;;
esac
""",
        )
        write_exe(self.bin / "git", 'echo "git $*" >> "$CALLS"\n')
        r = self.run_fn(f'{self.env}; JUBARTE_SIGNING_KEY="{key}" setup_signing 0.21.0')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(key.read_text(), "PRIVATE")
        self.assertEqual(oct(key.stat().st_mode & 0o777), "0o600")
        self.assertEqual(len((self.keys / "release-signing.pub").read_bytes()), 32)
        log = "\n".join(self.calls())
        self.assertIn("gh secret set ZIPSIGN_PRIVATE_KEY --env signing --repo jandira-tech/jubarte", log)
        self.assertIn("stdin=UFJJVkFURQ==", log)
        # The signing environment gets the maintainer as its reviewer.
        self.assertIn('"reviewers":[{"type":"User","id":42}]', log)
        rust = self.update.read_text()
        self.assertIn("const FIRST_SIGNED_RELEASE: Option<&str> = Some(\"0.21.0\");", rust)
        self.assertIn("0x01, 0x02, 0x03", rust)
        self.assertNotIn("const RELEASE_KEYS: &[ReleaseKey] = &[];", rust)
        self.assertIn(" commit -q -m feat(self-update): trust the release signing key from 0.21.0", log)
        # The updater's test reads the committed key: the two agree.
        r2 = self.run_fn(f'{self.env}; check_signing; echo "fails=$FAILS"')
        self.assertIn("fails=0", r2.stdout, r2.stdout)


class ReleaseCall(Base):
    def setUp(self) -> None:
        super().setUp()
        self.tree = self.tmp / "tree"
        (self.tree / "scripts").mkdir(parents=True)
        write_exe(
            self.tree / "scripts" / "release.sh",
            'for a in "$@"; do printf "%s\\n" "$a" >> "$CALLS"; done\necho "APP=$JUBARTE_APP_DIR" >> "$CALLS"\n'
            'python3 -c "import sys, tomllib; print(sys.version_info[:2] >= (3, 12))" >> "$CALLS.py"\n',
        )
        self.notes = self.tmp / "notes.md"
        self.notes.write_text(
            "".join(f"## {k}\n{k} text\n" for k in ("changelog", "crates", "npm", "pypi", "github", "docs"))
        )

    def test_the_six_summaries_reach_release_sh_with_their_flags(self) -> None:
        r = self.run_fn(f'NEW_CRATES=""; run_release 9.9.9 "{self.tree}" "{self.notes}" --skip-gates')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(
            self.calls(),
            [
                "9.9.9",
                "--changelog-summary",
                "changelog text",
                "--crates-summary",
                "crates text",
                "--npm-summary",
                "npm text",
                "--pypi-summary",
                "pypi text",
                "--github-summary",
                "github text",
                "--how-readme-and-other-docs-were-updated",
                "docs text",
                "--skip-gates",
                f"APP={self.tree}/jubarte-app",
            ],
        )
        # release.sh's Python scripts need tomllib: python3 is 3.12 there.
        self.assertEqual(Path(f"{self.log}.py").read_text(), "True\n")

    def test_a_new_crate_adds_local_publish_crates(self) -> None:
        r = self.run_fn(f'NEW_CRATES=" jubarte-mcp"; run_release 9.9.9 "{self.tree}" "{self.notes}"')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--local-publish-crates", self.calls())


class Main(Base):
    def test_a_version_that_is_not_semver_is_refused(self) -> None:
        r = subprocess.run(["bash", str(PUBLISH), "1.2"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 1)
        self.assertIn("X.Y.Z", r.stderr)

    def test_help_prints_the_usage(self) -> None:
        r = subprocess.run(["bash", str(PUBLISH), "--help"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0)
        self.assertIn("--check", r.stdout)
        self.assertIn("--init-notes", r.stdout)
        self.assertIn("--rehearse", r.stdout)


class Rehearsal(Base):
    def test_a_rehearsal_clones_this_head_and_runs_release_sh_dry(self) -> None:
        src = self.tmp / "src"
        subprocess.run(["git", "init", "-q", "-b", "work", str(src)], check=True)
        (src / "scripts").mkdir()
        (src / "scripts" / "fetch_fixtures.py").write_text("")
        (src / "CHANGELOG.md").write_text(
            "## [Unreleased]\n\n- a change (#1)\n\n## [0.20.0] - 2026-11-23\n\n"
            "[0.20.0]: https://github.com/jandira-tech/jubarte/releases/tag/v0.20.0\n"
        )
        write_exe(
            src / "scripts" / "release.sh",
            'printf "%s\\n" "$@" > "$CALLS"; git rev-parse --abbrev-ref HEAD >> "$CALLS"\n',
        )
        git = ["git", "-C", str(src), "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*git, "add", "-A"], check=True)
        subprocess.run([*git, "commit", "-q", "-m", "x"], check=True)
        notes = self.tmp / "notes.md"
        notes.write_text("".join(f"## {k}\n{k}\n" for k in ("changelog", "crates", "npm", "pypi", "github", "docs")))
        app_src = self.tmp / "app"
        subprocess.run(["git", "init", "-q", "-b", "main", str(app_src)], check=True)
        (app_src / "jubarte-site").mkdir()
        (app_src / "jubarte-site" / "package.json").write_text("{}")
        subprocess.run(["git", "-C", str(app_src), "add", "-A"], check=True)
        subprocess.run(
            ["git", "-C", str(app_src), "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "a"],
            check=True,
        )
        app = self.tmp / "app.git"
        subprocess.run(["git", "clone", "-q", "--bare", str(app_src), str(app)], check=True)
        write_exe(self.bin / "pnpm", 'echo "pnpm $* in $PWD" >> "$CALLS.side"\n')
        write_exe(self.bin / "bench", 'echo "bench $*" >> "$CALLS.side"\n')
        r = self.run_fn(
            f'cd "{src}"; ROOT="{src}"; readiness() {{ return 1; }}; NEW_CRATES=""; rehearse 9.9.9',
            JUBARTE_NOTES=str(notes),
            JUBARTE_RELEASE_WORK=str(self.tmp / "work"),
            JUBARTE_APP_URL=str(app),
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = self.calls()
        self.assertIn("--dry-run", calls)
        self.assertEqual(calls[-1], "main")
        tree_log = (self.tmp / "work" / "jubarte" / "CHANGELOG.md").read_text()
        self.assertIn("## [9.9.9] - ", tree_log)
        self.assertNotIn("9.9.9", (src / "CHANGELOG.md").read_text())
        side = Path(f"{self.log}.side").read_text()
        self.assertIn("pnpm install -s --frozen-lockfile in ", side)
        self.assertIn("jubarte-app/jubarte-site", side)
        self.assertIn(f"bench fetch --repo {self.tmp}/work/jubarte/jubarte-app", side)
        self.assertIn("a rehearsal goes on", r.stdout)
        self.assertIn("xcrun altool --upload-app", r.stdout)


class UpstreamSync(Base):
    def git(self, *args: str, cwd: Path) -> str:
        return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()

    def setUp(self) -> None:
        super().setUp()
        self.up = self.tmp / "up.git"
        self.git("init", "-q", "--bare", "-b", "main", str(self.up), cwd=self.tmp)
        self.work = self.tmp / "work"
        self.git("init", "-q", "-b", "main", str(self.work), cwd=self.tmp)
        for n in ("1", "2"):
            self.git(
                "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", n, cwd=self.work
            )
            if n == "1":
                self.git("push", "-q", str(self.up), "HEAD:main", cwd=self.work)

    def sync(self) -> subprocess.CompletedProcess[str]:
        return self.run_fn(f'cd "{self.work}"; sync_upstream', JUBARTE_UPSTREAM_URL=str(self.up))

    def test_an_upstream_behind_main_is_fast_forwarded(self) -> None:
        r = self.sync()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("fast-forwarded", r.stdout)
        self.assertEqual(self.git("rev-parse", "main", cwd=self.up), self.git("rev-parse", "HEAD", cwd=self.work))

    def test_an_upstream_with_commits_main_lacks_is_refused(self) -> None:
        other = self.tmp / "other"
        self.git("clone", "-q", str(self.up), str(other), cwd=self.tmp)
        self.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x", cwd=other)
        self.git("push", "-q", "origin", "HEAD:main", cwd=other)
        r = self.sync()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not an ancestor", r.stderr)


class AppStore(Base):
    def setUp(self) -> None:
        super().setUp()
        self.tree = self.tmp / "tree"
        scripts = self.tree / "jubarte-app" / "scripts"
        scripts.mkdir(parents=True)
        self.build = self.tmp / "build"
        write_exe(
            scripts / "build-release-app.sh",
            'echo "build $1 $2 ENGINE_SRC=$ENGINE_SRC" >> "$CALLS"\n'
            'mkdir -p "$2/engine/jubarte-app/dist" && : > "$2/engine/jubarte-app/dist/Jubarte.pkg"\n',
        )
        # asc-build-status.sh: no 9.9.9 build before the upload; then one
        # PROCESSING poll, then the state the test asks for.
        write_exe(
            scripts / "asc-build-status.sh",
            'n=$(cat "$CALLS.n" 2>/dev/null || echo 0); echo $((n+1)) > "$CALLS.n"\n'
            'grep -q "^upload" "$CALLS" 2>/dev/null || exit 0\n'
            '[ "$n" -ge 2 ] && echo "9.9.9 (1) $FINAL" || echo "9.9.9 (1) PROCESSING"\n',
        )
        write_exe(self.bin / "xcrun", 'case "$*" in *--upload-app*) echo "upload $*" >> "$CALLS" ;; esac\n')
        write_exe(self.bin / "uv", 'echo "uv $*" >> "$CALLS"\n')
        self.asc = self.tmp / "asc.json"
        self.asc.write_text('{"key_id": "KID", "issuer_id": "ISS", "key_path": "/k.p8"}')

    def app_store(self, final: str) -> subprocess.CompletedProcess[str]:
        return self.run_fn(
            f'app_store 9.9.9 "{self.tree}"',
            JUBARTE_APP_BUILD=str(self.build),
            ASC_CONFIG=str(self.asc),
            FINAL=final,
            PUBLISH_POLL_SECONDS="0",
        )

    def test_build_upload_wait_for_valid_then_the_version_record(self) -> None:
        r = self.app_store("VALID")
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = self.calls()
        self.assertTrue(
            calls[0].startswith(f"build v9.9.9 {self.build} ENGINE_SRC=https://github.com/jandira-tech/jubarte.git"),
            calls,
        )
        self.assertIn("--upload-app -f", calls[1])
        self.assertIn("--apiKey KID --apiIssuer ISS", calls[1])
        self.assertEqual(calls[2], "uv run --with cryptography python3 scripts/asc-new-version.py 9.9.9 --apply")

    def test_an_invalid_build_stops_before_the_version_record(self) -> None:
        r = self.app_store("INVALID")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("refused", r.stderr)
        self.assertFalse(any(c.startswith("uv ") for c in self.calls()))

    def test_a_rerun_reuses_the_pkg_and_skips_a_second_upload(self) -> None:
        self.assertEqual(self.app_store("VALID").returncode, 0)
        r = self.app_store("VALID")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("reusing the built pkg", r.stdout)
        self.assertIn("no second upload", r.stdout)
        self.assertEqual(sum(c.startswith("upload") for c in self.calls()), 1)
        self.assertEqual(sum(c.startswith("build") for c in self.calls()), 1)


if __name__ == "__main__":
    unittest.main()
