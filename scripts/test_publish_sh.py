# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""scripts/publish.sh, the one-command release: its notes file, its readiness
checks, the release.sh call it builds, the upstream sync and the App Store
phase. The network and Apple commands (curl, gh, security, xcrun, altool,
the app's scripts, pnpm, bench, uv) are stubs on PATH; git and jq are the
real ones, on throwaway repositories. Run:
uv run --no-project --python 3.12 python scripts/test_publish_sh.py
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import unittest.mock
from pathlib import Path

HERE = Path(__file__).resolve().parent
PUBLISH = HERE / "publish.sh"


# A maintainer's release overrides (publish.sh's Environment list) that
# would point the functions under test at another repository, registry or
# folder. run_fn drops them; a test passes its own through **env.
RELEASE_ENV = ("ASC_CONFIG", "CRATES_IO_API", "NPM_REGISTRY", "PYPI_JSON", "BENCH_ROOT", "NEUROTIC_DOCX_BENCH")


def write_exe(path: Path, body: str) -> None:
    """Writes a bash script to `path` and makes it executable: a stub for
    the command of that name when `path` sits in the test's bin/ on PATH."""
    path.write_text("#!/bin/bash\n" + body)
    path.chmod(0o755)


def git(*args: str, cwd: Path) -> str:
    """Runs the real git in `cwd` with a fixed identity; returns its stdout."""
    return subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],
        cwd=cwd, check=True, capture_output=True, text=True,
    ).stdout.strip()


class Base(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="publish_sh_"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        self.log = self.tmp / "calls.log"

    def run_fn(self, body: str, **env: str) -> subprocess.CompletedProcess[str]:
        """Sources publish.sh (main does not run when sourced) and runs body
        with the test's stubs first on PATH. Each stub appends what it was
        asked to $CALLS. The maintainer's release overrides are dropped;
        `env` is applied last."""
        script = f'source "{PUBLISH}"\n{body}\n'
        base = {
            k: v for k, v in os.environ.items()
            if not k.startswith(("JUBARTE_", "PUBLISH_")) and k not in RELEASE_ENV
        }
        full = dict(base, PATH=f"{self.bin}:{os.environ['PATH']}", CALLS=str(self.log), **env)
        return subprocess.run(
            ["bash", "-c", script], env=full, capture_output=True, text=True, timeout=120,
            stdin=subprocess.DEVNULL,
        )

    def calls(self) -> list[str]:
        """The lines the stubs appended to $CALLS, in order."""
        return self.log.read_text().splitlines() if self.log.exists() else []


class Isolation(Base):
    def test_the_fixture_ignores_the_maintainers_release_overrides(self) -> None:
        # Review of #328: an exported JUBARTE_UPSTREAM sent every stub's
        # expectation to another repository.
        over = {"JUBARTE_UPSTREAM": "someone/else", "JUBARTE_UPSTREAM_URL": "/nowhere", "ASC_CONFIG": "/x.json"}
        with unittest.mock.patch.dict(os.environ, over):
            r = self.run_fn('echo "$UPSTREAM $UPSTREAM_URL $ASC_CONFIG"', HOME="/h")
        self.assertEqual(
            r.stdout, "jandira-tech/jubarte https://github.com/jandira-tech/jubarte.git /h/.appstoreconnect/jubarte.json\n"
        )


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
        """Runs promote_changelog 0.21.0 on a CHANGELOG.md holding `text`;
        returns the run and the file it left."""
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

    def test_a_tool_list_it_cannot_read_fails(self) -> None:
        # Review of #328: a release.sh whose loop is written another way
        # gave an empty list, and `ok tools` for the five base tools.
        d = self.tmp / "repo"
        (d / "scripts").mkdir(parents=True)
        (d / "scripts" / "release.sh").write_text("for t in cargo \\\n  gitleaks; do\n  :\ndone\n")
        write_exe(self.bin / "gh", 'case "$*" in "auth status"*) ;; *) echo ADMIN ;; esac\n')
        r = self.run_fn(f'cd "{d}"; check_tools; echo "fails=$FAILS"')
        self.assertIn("FAIL  tools", r.stdout)
        self.assertIn("release.sh", r.stdout)
        self.assertNotIn("ok    tools", r.stdout)


class Registries(Base):
    def curl(self, missing: str = "") -> None:
        """Stubs curl, the registries' HTTP: 404 for the package `missing`,
        200 for every other. It prints only the status, as
        `curl -sS -o /dev/null -w %{http_code} -A UA --max-time 20 URL` does."""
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

    def test_a_legacy_credentials_file_counts_as_release_sh_counts_it(self) -> None:
        # Review of #328: release.sh --local-publish-crates takes
        # credentials (no .toml) too; readiness refused it.
        self.curl("jubarte-mcp")
        home = self.tmp / "cargo"
        home.mkdir()
        (home / "credentials").write_text('[registry]\ntoken = "t"\n')
        r = self.run_fn(
            'check_crates; echo "fails=$FAILS warns=$WARNS"', CARGO_HOME=str(home), CARGO_REGISTRY_TOKEN=""
        )
        self.assertIn("fails=0 warns=1", r.stdout)

    def test_release_sh_reads_the_credentials_where_readiness_does(self) -> None:
        text = (HERE / "release.sh").read_text()
        for f in ("credentials.toml", "credentials"):
            self.assertIn(f'[ -s "${{CARGO_HOME:-$HOME/.cargo}}/{f}" ]', text)
        self.assertNotIn('"$HOME/.cargo/credentials', text)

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

    def test_a_project_pypi_has_never_seen_is_a_warning(self) -> None:
        # Review of #328: a pending trusted publisher cannot be read without
        # an account, and its project 404s until the first upload.
        self.curl("jubarte-docx")
        r = self.run_fn('check_pypi; echo "fails=$FAILS warns=$WARNS"')
        self.assertIn("jubarte-docx", r.stdout)
        self.assertIn("pending trusted publisher", r.stdout)
        self.assertIn("fails=0 warns=1", r.stdout)

    def test_a_pypi_that_does_not_answer_fails(self) -> None:
        write_exe(self.bin / "curl", "printf 000\n")
        r = self.run_fn('check_pypi; echo "fails=$FAILS"')
        self.assertIn("(000)", r.stdout)
        self.assertIn("fails=1", r.stdout)


class GithubSettings(Base):
    SET = "MCP_REGISTRY_NAMESPACE\\tx\\nMCP_PUBLISHER_VERSION\\tv1.2.3\\nMCP_PUBLISHER_SHA256\\tabc\\n"

    def setUp(self) -> None:
        super().setUp()
        # Key presence is the test's, not the repository's keys/ folder.
        self.keys = self.tmp / "keys"
        self.keys.mkdir()

    def run_fn(self, body: str, **env: str) -> subprocess.CompletedProcess[str]:
        return super().run_fn(f'SIGNING_KEYS="{self.keys}"; {body}', **env)

    def test_a_missing_github_release_environment_fails_and_names_the_setup(self) -> None:
        # Kilo review comment 5000192207: the environments list in the stub
        # was hardcoded, so check_github_settings' "no 'github-release'
        # environment" branch had no test — a regression deleting it would
        # not have failed anything.
        self.gh(self.SET, envs='{"environments":[{"name":"release"}]}')
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("no 'github-release' environment", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_public_key_without_a_signing_environment_fails(self) -> None:
        (self.keys / "release-signing.pub").write_bytes(bytes(32))
        self.gh(self.SET)
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("FAIL  signing", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def gh(
        self,
        variables: str,
        rulesets: str = "refs/tags/v*",
        release_policies: str = '{"branch_policies":[{"type":"tag","name":"v*","id":3}]}',
        github_policies: str = '{"branch_policies":[{"type":"tag","name":"v*","id":3}]}',
        signing_policies: str = '{"branch_policies":[{"type":"tag","name":"v*","id":3}]}',
        github_env: str = '{"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"id":7}}]}]}',
        envs: str = '{"environments":[{"name":"release"},{"name":"github-release"}]}',
        github_env_rc: str = "0",
        envs_rc: str = "0",
    ) -> None:
        """Stubs the environments list and the release, github-release and
        signing environments (the raw payloads, which each -q/--jq
        expression runs against through the real jq, as gh would), one
        active tag ruleset, the environments' deployment policies, plus
        repository variables. Calls go to $CALLS."""
        write_exe(
            self.bin / "gh",
            f"""echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) printf '%s' '{release_policies}' | jq -rc "${{@: -1}}" ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) printf '%s' '{github_policies}' | jq -rc "${{@: -1}}" ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) printf '%s' '{signing_policies}' | jq -rc "${{@: -1}}" ;;
  "api -X DELETE repos/jandira-tech/jubarte/environments/"*"/deployment-branch-policies/"*) ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*)
    case '{github_env_rc}' in
      0) printf '%s' '{github_env}' | jq -rc "${{@: -1}}" ;;
      # real gh on a missing environment: the JSON body on stdout, its
      # own miss on stderr, exit 1 (env_reviewers answers 2 for it)
      404) echo '{{"message":"Not Found","status":"404"}}'; echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
      *) echo 'gh: service unavailable (HTTP 503)' >&2; exit 1 ;;
    esac ;;
  "api repos/jandira-tech/jubarte/environments/release --jq"*) printf '%s' '{{"protection_rules":[]}}' | jq -rc "${{@: -1}}" ;;
  "api repos/jandira-tech/jubarte/environments/signing --jq"*) printf '%s' '{{"protection_rules":[]}}' | jq -rc "${{@: -1}}" ;;
  "api repos/jandira-tech/jubarte/environments"*)
    if [ '{envs_rc}' = 0 ]; then printf '%s' '{envs}' | jq -rc "${{@: -1}}"
    else echo 'gh: service unavailable (HTTP 503)' >&2; exit 1; fi ;;
  "api user --jq .id") echo 42 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo '{rulesets}' ;;
  "api repos/jandira-tech/jubarte/rulesets"*) [ -z '{rulesets}' ] || echo 11 ;;
  "api -X PUT repos/jandira-tech/jubarte/environments/"*" --input -") cat >> "$CALLS" ;;
  "api -X POST repos/jandira-tech/jubarte/environments/"*"/deployment-branch-policies"*) ;;
  "api -X POST repos/jandira-tech/jubarte/rulesets"*) cat >/dev/null ;;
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
        self.gh(self.SET, release_policies='{"branch_policies":[]}')
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("FAIL  github", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_github_release_without_a_reviewer_fails(self) -> None:
        self.gh(self.SET, github_env='{"protection_rules":[]}')
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("environment 'github-release' has no required reviewer", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_an_unreadable_reviewer_setting_is_not_no_reviewer(self) -> None:
        # CodeRabbit review 6444047037: a failed read of github-release's
        # reviewers was coerced to `[]` and reported as "has no required
        # reviewer" with a --setup-github remedy — a reconfiguration advised
        # on a state the run never read. --check aggregates, so this is a
        # FAIL that says the setting is unknown, with no setup advice.
        self.gh(self.SET, github_env_rc="1")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("cannot read the reviewers of environment 'github-release'", r.stdout)
        self.assertNotIn("has no required reviewer", r.stdout)
        self.assertNotIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_an_environment_that_vanished_between_the_reads_is_the_missing_one(self) -> None:
        # Kilo review 5005148267: env_reviewers answers 2 for gh's own 404,
        # and that arm named the missing environment with its setup remedy —
        # unpinned until now, every 404 stub driving setup_github instead.
        self.gh(self.SET, github_env_rc="404")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("has no 'github-release' environment", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertNotIn("cannot read", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_an_unreadable_environments_list_is_not_a_missing_environment(self) -> None:
        # CodeRabbit review 5005118192: the list read hid its status, so a
        # 503 read as "no such environment" with a --setup-github remedy.
        # Unknown is unknown: one FAIL saying so, no setup advice, and none
        # of the three existence verdicts on a list this run never read.
        self.gh(self.SET, envs_rc="1")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("cannot read the environments of jandira-tech/jubarte", r.stdout)
        self.assertNotIn("--setup-github", r.stdout)
        self.assertNotIn("has no '", r.stdout)
        self.assertNotIn("environment 'release' exists", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_github_release_from_any_ref_fails(self) -> None:
        self.gh(self.SET, github_policies='{"branch_policies":[]}')
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("environment 'github-release' takes any branch or tag", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_failed_policy_read_reports_unknown_without_setup_advice(self) -> None:
        # CodeRabbit review comment 5002664777: a transient gh failure fell
        # through the pipe as "takes any branch or tag", with a
        # --setup-github remedy that rewrites the environment on a state
        # this run never read. gh_read_matches' --check mirror: the read
        # says unknown instead, and --check keeps aggregating.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) echo "HTTP 503: Service Unavailable"; exit 1 ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) echo 'tag v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) echo '[{"type":"User","id":7}]' ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/environments"*) printf 'release\\ngithub-release\\n' ;;
  "variable list"*) printf 'MCP_REGISTRY_NAMESPACE\\tx\\nMCP_PUBLISHER_VERSION\\tv1.2.3\\nMCP_PUBLISHER_SHA256\\tabc\\n' ;;
  *) echo "unexpected gh $*" >&2; exit 9 ;;
esac
""",
        )
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("cannot read environment 'release's deployment policies", r.stdout)
        self.assertIn("check gh and rerun --check", r.stdout)
        self.assertNotIn("--setup-github", r.stdout)
        self.assertNotIn("environment 'release' takes any branch or tag", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_missing_environment_s_policy_404_stays_the_missing_environment(self) -> None:
        # The loop's case skips the existence check for release and
        # github-release, so a 404 on their policy read is the missing
        # environment the check above already named — not "takes any
        # branch or tag", and not unknown either.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) echo '{"message":"Not Found","status":"404"}'; echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) echo 'tag v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) echo '[{"type":"User","id":7}]' ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/environments"*) printf 'github-release\\n' ;;
  "variable list"*) printf 'MCP_REGISTRY_NAMESPACE\\tx\\nMCP_PUBLISHER_VERSION\\tv1.2.3\\nMCP_PUBLISHER_SHA256\\tabc\\n' ;;
  *) echo "unexpected gh $*" >&2; exit 9 ;;
esac
""",
        )
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("has no 'release' environment", r.stdout)
        self.assertNotIn("environment 'release' takes any branch or tag", r.stdout)
        self.assertNotIn("cannot read", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_branch_policy_beside_the_v_tag_fails(self) -> None:
        # release.sh's preflight accepts `tag v*` alone ([.type + .name]
        # sorted equals it); a branch policy left beside the tag rule lets a
        # non-v* ref deploy to the environment that publishes, so --check
        # must refuse it the same way instead of grepping for the tag alone.
        self.gh(
            self.SET,
            github_policies='{"branch_policies":[{"type":"tag","name":"v*","id":3},{"type":"branch","name":"main","id":9}]}',
        )
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("environment 'github-release' takes any branch or tag", r.stdout)
        self.assertIn("--setup-github", r.stdout)
        self.assertIn("fails=1", r.stdout)

    def test_a_tag_ruleset_by_another_name_counts(self) -> None:
        # The upstream's own ruleset is "Release tags": what counts is an
        # active tag ruleset over refs/tags/v*, not its name.
        self.gh(self.SET, rulesets="refs/tags/v*")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("ok    tags", r.stdout)
        self.assertIn("fails=0", r.stdout)

    def test_a_tag_ruleset_over_other_tags_does_not_count(self) -> None:
        self.gh(self.SET, rulesets="refs/tags/nightly-*")
        r = self.run_fn('check_github_settings; echo "fails=$FAILS"')
        self.assertIn("FAIL  tags", r.stdout)

    def test_setup_github_keeps_an_existing_v_tag_ruleset(self) -> None:
        # 2026-12-01: a second ruleset under a name the upstream already
        # uses ("Release tags") is refused with HTTP 422.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api -X POST repos/jandira-tech/jubarte/rulesets"*) echo "Validation Failed (HTTP 422)" >&2; exit 1 ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotIn("POST repos/jandira-tech/jubarte/rulesets", "\n".join(self.calls()))

    def test_setup_github_creates_a_missing_signing_environment(self) -> None:
        # 2026-12-01: gh prints the 404 body on stdout, which went into the
        # PUT as the reviewer list (HTTP 400).
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo "" ;;
  "api repos/jandira-tech/jubarte/environments/signing --jq"*) echo '{"message":"Not Found","status":"404"}'; echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertNotIn("Not Found", log)
        self.assertIn('{"reviewers":[],"deployment_branch_policy"', log)

    def test_setup_github_protects_the_tags_and_three_environments(self) -> None:
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo "" ;;
  "api repos/jandira-tech/jubarte/environments/signing --jq"*) printf '%s' '{"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"id":7}}]}]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/release --jq"*) printf '%s' '{"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertIn("gh api -X POST repos/jandira-tech/jubarte/rulesets --input -", log)
        self.assertIn('"include":["refs/tags/v*"]', log)
        for env in ("release", "github-release", "signing"):
            self.assertIn(f"gh api -X PUT repos/jandira-tech/jubarte/environments/{env} --input -", log)
            self.assertIn(
                f"gh api -X POST repos/jandira-tech/jubarte/environments/{env}/deployment-branch-policies", log
            )
        # The signing environment keeps the reviewer it had.
        self.assertIn('"reviewers":[{"type":"User","id":7}]', log)
        # GitHub release publication receives a reviewer when it had none.
        self.assertIn('"reviewers":[{"type":"User","id":42}]', log)

    def test_setup_github_deletes_the_policies_outside_the_v_tag(self) -> None:
        # A branch policy left beside `tag v*` is what --check refuses and
        # the PUT alone cannot fix, so the setup deletes every policy that
        # is not the `tag v*` rule and keeps that rule itself.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo "" ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[{"type":"tag","name":"v*","id":3},{"type":"branch","name":"main","id":9}]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api -X DELETE repos/jandira-tech/jubarte/environments/"*"/deployment-branch-policies/"*) ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"id":7}}]}]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/9", log
        )
        self.assertNotIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/3", log
        )

    def test_setup_github_does_not_repost_a_v_tag_policy_it_keeps(self) -> None:
        # Kilo review comments 5000178965/5000192129: the POST ran on every
        # rerun, so an environment that already had `tag v*` ended with two
        # of them — which the exact-match checks and the release's preflight
        # then reject, and no rerun can clear. The `tag v*` rule is added
        # only when the list the setup read has none.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[{"type":"tag","name":"v*","id":3}]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"id":7}}]}]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertNotIn(
            "gh api -X POST repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies", log
        )
        self.assertNotIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/3", log
        )

    def test_setup_github_deletes_a_duplicated_v_tag_policy(self) -> None:
        # CodeRabbit review comment 5002480430: keeping every `tag v*` row
        # left an environment the former unconditional POST had duplicated
        # at `tag v*,tag v*`, which the exact-match checks reject and no
        # rerun could clear. The setup keeps the lowest id and deletes the
        # later copy with the policies outside `tag v*`.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[{"type":"tag","name":"v*","id":9},{"type":"tag","name":"v*","id":5},{"type":"branch","name":"main","id":7}]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api -X DELETE repos/jandira-tech/jubarte/environments/"*"/deployment-branch-policies/"*) ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"id":7}}]}]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        # The later copy (9) and the branch policy (7) go; the kept rule is
        # the lowest id (5), though the payload listed 9 first.
        self.assertIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/9", log
        )
        self.assertIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/7", log
        )
        self.assertNotIn(
            "gh api -X DELETE repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies/5", log
        )
        self.assertNotIn(
            "gh api -X POST repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies", log
        )

    def test_a_failed_policy_read_stops_the_setup_before_the_post(self) -> None:
        # CodeRabbit comments 5002480443/5002664769: the policy list was read
        # in a process substitution whose failure was invisible, so a 503
        # (an expired token, a jq error) looked like an empty list and the
        # setup POSTed `tag v*` over policies it never saw. A failed read
        # must stop with the environment left as it is — no POST, no DELETE.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/"*"deployment-branch-policies"*) echo "HTTP 503: Service Unavailable"; exit 1 ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("cannot read", r.stderr)
        self.assertIn("environment 'release'", r.stderr)
        self.assertIn("deployment-branch-policies", r.stderr)
        log = "\n".join(self.calls())
        self.assertNotIn("POST repos/jandira-tech/jubarte/environments/release/deployment-branch-policies", log)
        self.assertNotIn("-X DELETE", log)

    def test_setup_github_posts_the_v_tag_policy_when_it_is_missing(self) -> None:
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/release/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/signing/deployment-branch-policies"*) printf '%s' '{"branch_policies":[]}' | jq -rc "${@: -1}" ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) printf '%s' '{"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) printf '%s' '{"branch_policies":[],"protection_rules":[]}' | jq -rc "${@: -1}" ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(
            "gh api -X POST repos/jandira-tech/jubarte/environments/github-release/deployment-branch-policies",
            "\n".join(self.calls()),
        )

    def test_a_failed_reviewer_read_stops_the_setup_before_the_put(self) -> None:
        # CodeRabbit review comment 4968528073: any read failure fell back to
        # `[]`, and the github-release branch then put the current user over
        # the reviewers the environment has. A read that did not confirm the
        # environment (anything but 404) must stop before that PUT instead.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) echo "HTTP 503: Service Unavailable"; exit 1 ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("github-release", r.stderr)
        self.assertIn("503", r.stderr)
        log = "\n".join(self.calls())
        # The environment the setup could read is untouched by the guard and
        # the unreadable one is never put over.
        self.assertIn("gh api -X PUT repos/jandira-tech/jubarte/environments/release --input -", log)
        self.assertNotIn("gh api -X PUT repos/jandira-tech/jubarte/environments/github-release", log)

    def test_a_failure_quoting_404_is_not_read_as_a_missing_environment(self) -> None:
        # Kilo review comment 5000178954: the miss was read out of any error
        # text holding "404" or "Not Found", so a 503 whose body quotes a
        # 404 URL read as a confirmed-missing environment and the setup put
        # [] over reviewers it never saw. Only gh's own
        # `Not Found (HTTP 404)` marks the environment as missing.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) echo 'gh: service unavailable — see https://docs.github.com/rest/404-not-found (HTTP 503)'; exit 1 ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn('if env_reviewers github-release; then echo "status=0"; else echo "status=$?"; fi')
        self.assertIn("status=1", r.stdout)
        r = self.run_fn("setup_github")
        self.assertNotEqual(r.returncode, 0, r.stderr)
        self.assertNotIn(
            "gh api -X PUT repos/jandira-tech/jubarte/environments/github-release", "\n".join(self.calls())
        )

    def test_a_missing_github_release_environment_still_gets_a_reviewer(self) -> None:
        # A 404 is a confirmed absence: nothing to preserve, so the current
        # user still becomes the required reviewer (the behavior before the
        # guard).
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/github-release --jq"*) echo '{"message":"Not Found","status":"404"}'; echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        log = "\n".join(self.calls())
        self.assertIn("gh api -X PUT repos/jandira-tech/jubarte/environments/github-release --input -", log)
        self.assertIn('{"reviewers":[{"type":"User","id":42}],"deployment_branch_policy"', log)

    def test_env_reviewers_filters_the_raw_environment_payload(self) -> None:
        # CodeRabbit review comment 4968528086: the stub answered with
        # reviewers already in their final shape, so the jq filter in
        # env_reviewers never ran under test; it must pick the reviewer ids
        # out of the environment payload GitHub actually returns.
        self.gh(self.SET)
        r = self.run_fn("env_reviewers github-release")
        self.assertEqual(r.stdout, '[{"type":"User","id":7}]\n')

    def test_a_wait_timer_rule_is_no_reviewer_and_the_setup_adds_one(self) -> None:
        # The filter takes required_reviewers alone: a wait_timer rule has
        # no reviewers, so --setup-github adds the current user as one.
        self.gh(self.SET, github_env='{"protection_rules":[{"type":"wait_timer","wait_timer":300}]}')
        r = self.run_fn("env_reviewers github-release")
        self.assertEqual(r.stdout, '[]\n')
        r = self.run_fn("setup_github")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(
            'gh api -X PUT repos/jandira-tech/jubarte/environments/github-release --input -\n'
            '{"reviewers":[{"type":"User","id":42}],"deployment_branch_policy"',
            "\n".join(self.calls()),
        )


class AdoptionRows(Base):
    """release.sh refuses a release while docs/adoption labels a row `main`;
    the release flips them to released, as it promotes the changelog."""

    def test_main_rows_become_released_in_every_spelling(self) -> None:
        docs = self.tmp / "docs" / "adoption"
        docs.mkdir(parents=True)
        (docs / "a.md").write_text(
            "| Feature | Status |\n|---|---|\n| MCP | main |\n| Card | `main` |\n"
            "| Skill | **main** |\n| CLI | released |\n| main branch | released |\n"
        )
        r = self.run_fn(f'cd "{self.tmp}"; release_adoption_rows; echo "rc=$?"')
        self.assertIn("rc=0", r.stdout, r.stderr)
        self.assertEqual(
            (docs / "a.md").read_text(),
            "| Feature | Status |\n|---|---|\n| MCP | released |\n| Card | `released` |\n"
            "| Skill | **released** |\n| CLI | released |\n| main branch | released |\n",
        )

    def test_no_adoption_folder_changes_nothing(self) -> None:
        r = self.run_fn(f'cd "{self.tmp}"; release_adoption_rows; echo "rc=$?"')
        self.assertIn("rc=0", r.stdout, r.stderr)


class Signing(Base):
    """#334: self-update trusts a release key the maintainer holds offline."""

    UPDATE = HERE.parent / "crates" / "jubarte-cli" / "src" / "update.rs"

    def setUp(self) -> None:
        super().setUp()
        self.keys = self.tmp / "keys"
        self.update = self.tmp / "update.rs"
        # The updater as it was before --setup-signing: no key trusted.
        rust = re.sub(r"const RELEASE_KEYS: &\[ReleaseKey\] = &\[.*?\];", "const RELEASE_KEYS: &[ReleaseKey] = &[];",
                      self.UPDATE.read_text(), count=1, flags=re.S)
        rust = re.sub(r"const FIRST_SIGNED_RELEASE: Option<&str> = [^;]*;",
                      "const FIRST_SIGNED_RELEASE: Option<&str> = None;", rust, count=1)
        self.update.write_text(rust)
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

    def test_a_failed_signing_reviewer_read_stops_setup_signing_before_the_put(self) -> None:
        # Kilo review comment 5000192220: the mirror guard — any reviewer
        # read failure but a 404 stops instead of putting the maintainer
        # over reviewers it never saw — was exercised only for the
        # github-release read. A 503 on the signing read must stop before
        # the signing environment's PUT and its secret. CodeRabbit comments
        # 5002480463/5002533247: setup_signing calls setup_github first,
        # whose own kept_reviewers read would die on a stub that fails
        # every signing read — so only the read setup_signing's guard makes
        # fails here: the first signing read (setup_github's) answers an
        # empty reviewer list through the real jq filter, the second (the
        # guard's own) is the 503.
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
  "api repos/jandira-tech/jubarte/rulesets"*"--jq"*) echo 11 ;;
  "api repos/jandira-tech/jubarte/rulesets/11"*) echo 'refs/tags/v*' ;;
  "api repos/jandira-tech/jubarte/environments/signing --jq"*)
    if [ "$(grep -c 'environments/signing --jq' "$CALLS")" -le 1 ]; then
      printf '%s' '{"protection_rules":[]}' | jq -rc "${@: -1}"
    else
      echo "HTTP 503: Service Unavailable"; exit 1
    fi ;;
  "api user --jq .id") echo 42 ;;
  *"--jq"*) echo '[]' ;;
  *) cat >> "$CALLS" 2>/dev/null || true ;;
esac
""",
        )
        r = self.run_fn(f'{self.env}; JUBARTE_SIGNING_KEY="{key}" setup_signing 0.21.0')
        self.assertNotEqual(r.returncode, 0)
        # The die is setup_signing's own guard's (kept_reviewers' rerun).
        self.assertIn("--setup-signing", r.stderr)
        log = "\n".join(self.calls())
        # Both signing reads happened: setup_github's, then the guard's.
        self.assertEqual(log.count("gh api repos/jandira-tech/jubarte/environments/signing --jq"), 2)
        # Only setup_github's PUT ran (it writes the signing environment
        # before setup_signing reaches its guard); the secret never does.
        self.assertEqual(log.count("gh api -X PUT repos/jandira-tech/jubarte/environments/signing"), 1)
        self.assertNotIn("gh secret set", log)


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
    def setUp(self) -> None:
        super().setUp()
        self.src = src = self.tmp / "src"
        subprocess.run(["git", "init", "-q", "-b", "work", str(src)], check=True)
        (src / "scripts").mkdir()
        (src / "scripts" / "fetch_fixtures.py").write_text("")
        (src / ".gitignore").write_text("/jubarte-app/\n")
        (src / "CHANGELOG.md").write_text(
            "## [Unreleased]\n\n- a change (#1)\n\n## [0.20.0] - 2026-11-23\n\n"
            "[0.20.0]: https://github.com/jandira-tech/jubarte/releases/tag/v0.20.0\n"
        )
        # Like release.sh: a clean tree first, then a dry run that leaves the
        # version bump uncommitted.
        write_exe(
            src / "scripts" / "release.sh",
            '[ -z "$(git status --porcelain)" ] || { echo "release.sh: dirty tree" >&2; exit 1; }\n'
            'printf "%s\\n" "$@" > "$CALLS"; git rev-parse --abbrev-ref HEAD >> "$CALLS"\n'
            'echo bumped >> CHANGELOG.md\n',
        )
        git("add", "-A", cwd=src)
        git("commit", "-q", "-m", "x", cwd=src)
        self.notes = self.tmp / "notes.md"
        self.notes.write_text("".join(f"## {k}\n{k}\n" for k in ("changelog", "crates", "npm", "pypi", "github", "docs")))
        app_src = self.tmp / "app"
        subprocess.run(["git", "init", "-q", "-b", "main", str(app_src)], check=True)
        (app_src / "jubarte-site").mkdir()
        (app_src / "jubarte-site" / "package.json").write_text("{}")
        git("add", "-A", cwd=app_src)
        git("commit", "-q", "-m", "a", cwd=app_src)
        self.app = self.tmp / "app.git"
        subprocess.run(["git", "clone", "-q", "--bare", str(app_src), str(self.app)], check=True)
        write_exe(self.bin / "pnpm", 'echo "pnpm $* in $PWD" >> "$CALLS.side"\n')
        write_exe(self.bin / "bench", 'echo "bench $*" >> "$CALLS.side"\n')

    def rehearse(self, **env: str) -> subprocess.CompletedProcess[str]:
        """Runs `rehearse 9.9.9` from the source checkout, readiness failing,
        with its work folder, notes and app repository in the test's tmp."""
        return self.run_fn(
            f'cd "{self.src}"; ROOT="{self.src}"; readiness() {{ return 1; }}; NEW_CRATES=""; rehearse 9.9.9',
            JUBARTE_NOTES=str(self.notes),
            JUBARTE_RELEASE_WORK=str(self.tmp / "work"),
            JUBARTE_APP_URL=str(self.app),
            **env,
        )

    def test_a_rehearsal_clones_this_head_and_runs_release_sh_dry(self) -> None:
        r = self.rehearse()
        self.assertEqual(r.returncode, 0, r.stderr)
        calls = self.calls()
        self.assertIn("--dry-run", calls)
        self.assertEqual(calls[-1], "main")
        tree_log = (self.tmp / "work" / "jubarte" / "CHANGELOG.md").read_text()
        self.assertIn("## [9.9.9] - ", tree_log)
        self.assertNotIn("9.9.9", (self.src / "CHANGELOG.md").read_text())
        side = Path(f"{self.log}.side").read_text()
        self.assertIn("pnpm install -s --frozen-lockfile in ", side)
        self.assertIn("jubarte-app/jubarte-site", side)
        self.assertIn(f"bench fetch --repo {self.tmp}/work/jubarte/jubarte-app", side)
        self.assertIn("a rehearsal goes on", r.stdout)
        self.assertIn("xcrun altool --upload-app", r.stdout)

    def test_a_second_rehearsal_starts_from_a_clean_tree(self) -> None:
        # Review of #328: the first dry run's uncommitted bump stopped the
        # second at release.sh's clean-tree check.
        self.assertEqual(self.rehearse().returncode, 0)
        r = self.rehearse()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("--dry-run", self.calls())

    def test_a_rehearsal_needs_no_git_identity(self) -> None:
        # Review of #328: CI's runner has no user.name; the engine stand-in
        # commit failed there.
        empty = self.tmp / "gitconfig"
        empty.write_text("")
        r = self.rehearse(
            GIT_CONFIG_GLOBAL=str(empty), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_COUNT="1",
            GIT_CONFIG_KEY_0="user.useConfigOnly", GIT_CONFIG_VALUE_0="true",
        )
        self.assertEqual(r.returncode, 0, r.stderr)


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
        """Runs sync_upstream in the work checkout against the bare upstream."""
        return self.run_fn(f'cd "{self.work}"; sync_upstream', JUBARTE_UPSTREAM_URL=str(self.up))

    def test_an_upstream_behind_main_is_fast_forwarded(self) -> None:
        r = self.sync()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("fast-forwarded", r.stdout)
        self.assertEqual(self.git("rev-parse", "main", cwd=self.up), self.git("rev-parse", "HEAD", cwd=self.work))

    def hook(self, body: str) -> None:
        """A pre-receive hook on the upstream that runs `body` (bash)."""
        write_exe(self.up / "hooks" / "pre-receive", body)

    def test_a_push_refused_for_another_reason_is_shown_not_routed_to_a_pull_request(self) -> None:
        # gitar on #328: an auth or network failure took the ruleset path.
        self.hook('echo "fatal: boom, not a rule" >&2; exit 1\n')
        write_exe(self.bin / "gh", 'echo "gh $*" >> "$CALLS"\n')
        r = self.sync()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("boom, not a rule", r.stderr)
        self.assertEqual(self.calls(), [])

    def test_a_ruleset_refusal_goes_up_as_a_pull_request(self) -> None:
        self.hook(
            'while read -r _ _ ref; do\n'
            '  [ "$ref" != refs/heads/main ] || { echo "error: GH013: Repository rule violations found for refs/heads/main." >&2; exit 1; }\n'
            'done\n'
        )
        write_exe(self.bin / "gh", 'echo "gh $*" >> "$CALLS"\ncase "$*" in "pr view"*) exit 1 ;; esac\n')
        r = self.run_fn(f'cd "{self.work}"; sync_upstream', JUBARTE_UPSTREAM_URL=str(self.up), PUBLISH_RETRY_SECONDS="0")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(any(c.startswith("gh pr create") for c in self.calls()), self.calls())
        self.assertTrue(any(c.startswith("gh pr merge") for c in self.calls()), self.calls())

    def fork(self) -> Path:
        """A bare origin for the work checkout (the development fork)."""
        fork = self.tmp / "fork.git"
        self.git("init", "-q", "--bare", "-b", "main", str(fork), cwd=self.tmp)
        self.git("remote", "add", "origin", str(fork), cwd=self.work)
        self.git("push", "-q", "origin", "HEAD:main", cwd=self.work)
        return fork

    def release_commit_upstream(self, tag: str = "") -> str:
        """Upstream main moves one commit past this main, as release.sh's
        version bump does, tagged `tag` when given."""
        self.git("push", "-q", str(self.up), "HEAD:main", cwd=self.work)
        other = self.tmp / "rel"
        self.git("clone", "-q", str(self.up), str(other), cwd=self.tmp)
        self.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "bump", cwd=other)
        if tag:
            self.git("-c", "user.name=t", "-c", "user.email=t@t", "tag", "-a", tag, "-m", tag, cwd=other)
            self.git("push", "-q", "origin", tag, cwd=other)
        self.git("push", "-q", "origin", "HEAD:main", cwd=other)
        return self.git("rev-parse", "HEAD", cwd=other)

    def test_a_resumed_release_follows_upstream_first(self) -> None:
        # Review of #328: the release pushed its commits upstream, then the
        # App Store step failed; the rerun stopped at readiness.
        fork = self.fork()
        bump = self.release_commit_upstream("v9.9.9")
        r = self.run_fn(f'cd "{self.work}"; resume_upstream 9.9.9', JUBARTE_UPSTREAM_URL=str(self.up))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.work), bump)
        self.assertEqual(self.git("rev-parse", "main", cwd=fork), bump)

    def test_without_the_version_tag_upstream_is_left_to_readiness(self) -> None:
        self.fork()
        self.release_commit_upstream()
        head = self.git("rev-parse", "HEAD", cwd=self.work)
        r = self.run_fn(f'cd "{self.work}"; resume_upstream 9.9.9', JUBARTE_UPSTREAM_URL=str(self.up))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.work), head)

    def test_a_fast_forward_that_fails_is_reported(self) -> None:
        # Review of #328: `merge && push` let a failed merge through to
        # the "follow" line.
        self.fork()
        other = self.tmp / "o2"
        self.git("clone", "-q", str(self.up), str(other), cwd=self.tmp)
        self.git("pull", "-q", str(self.work), "main", cwd=other)
        (other / "f.txt").write_text("upstream")
        self.git("add", "f.txt", cwd=other)
        self.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "f", cwd=other)
        self.git("push", "-q", "origin", "HEAD:main", cwd=other)
        (self.work / "f.txt").write_text("untracked here")
        r = self.run_fn(f'cd "{self.work}"; follow_upstream', JUBARTE_UPSTREAM_URL=str(self.up))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("cannot fast-forward", r.stderr)
        self.assertNotIn("follow", r.stdout)

    def test_an_upstream_with_commits_main_lacks_is_refused(self) -> None:
        other = self.tmp / "other"
        self.git("clone", "-q", str(self.up), str(other), cwd=self.tmp)
        self.git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x", cwd=other)
        self.git("push", "-q", "origin", "HEAD:main", cwd=other)
        r = self.sync()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not an ancestor", r.stderr)


class Source(Base):
    def setUp(self) -> None:
        super().setUp()
        self.origin = self.tmp / "origin.git"
        git("init", "-q", "--bare", "-b", "main", str(self.origin), cwd=self.tmp)
        self.work = self.tmp / "work"
        git("init", "-q", "-b", "main", str(self.work), cwd=self.tmp)
        git("commit", "-q", "--allow-empty", "-m", "1", cwd=self.work)
        git("remote", "add", "origin", str(self.origin), cwd=self.work)
        git("push", "-q", "origin", "HEAD:main", cwd=self.work)

    def test_the_check_reads_origin_without_writing_to_the_checkout(self) -> None:
        # Review of #328: `git fetch` wrote FETCH_HEAD and origin/main.
        r = self.run_fn(f'cd "{self.work}"; check_source', JUBARTE_UPSTREAM_URL=str(self.origin))
        self.assertIn("ok    source      main matches origin/main", r.stdout)
        self.assertFalse((self.work / ".git" / "FETCH_HEAD").exists())
        git("commit", "-q", "--allow-empty", "-m", "2", cwd=self.work)
        r = self.run_fn(f'cd "{self.work}"; check_source', JUBARTE_UPSTREAM_URL=str(self.origin))
        self.assertIn("FAIL  source      main differs from origin/main", r.stdout)


class ReleaseTree(Base):
    def setUp(self) -> None:
        super().setUp()
        self.up = self.tmp / "up.git"
        git("init", "-q", "--bare", "-b", "main", str(self.up), cwd=self.tmp)
        self.src = self.tmp / "src"
        git("init", "-q", "-b", "main", str(self.src), cwd=self.tmp)
        git("commit", "-q", "--allow-empty", "-m", "1", cwd=self.src)
        git("push", "-q", str(self.up), "HEAD:main", cwd=self.src)
        self.work = self.tmp / "work"

    def tree_with_origin(self, origin: str) -> None:
        git("clone", "-q", str(self.up), str(self.work / "jubarte"), cwd=self.tmp)
        git("remote", "set-url", "origin", origin, cwd=self.work / "jubarte")

    def test_a_live_release_refuses_a_rehearsal_s_tree(self) -> None:
        # Review of #328: the rehearsal's local origin took the live push.
        self.tree_with_origin(f"{self.work}/origin.git")
        r = self.run_fn(f'release_tree "{self.work}"', JUBARTE_UPSTREAM_URL=str(self.up))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("origin", r.stderr)
        self.assertIn(f"{self.work}/jubarte", r.stderr)

    def test_a_rehearsal_refuses_a_live_release_s_tree(self) -> None:
        self.tree_with_origin(str(self.up))
        r = self.run_fn(f'cd "{self.src}"; release_tree "{self.work}" "{self.src}"', JUBARTE_UPSTREAM_URL=str(self.up))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("origin", r.stderr)
        self.assertEqual(git("remote", "get-url", "origin", cwd=self.work / "jubarte"), str(self.up))

    def test_a_rerun_drops_the_bump_a_stopped_run_left(self) -> None:
        # 2026-11-30: release.sh step 1 bumps the tree, step 3 stopped, and
        # the rerun's preflight refused the dirty tree.
        tree = self.work / "jubarte"
        git("clone", "-q", str(self.up), str(tree), cwd=self.tmp)
        (tree / "x").write_text("bumped")
        (tree / "new").write_text("untracked")
        r = self.run_fn(f'drop_stale_bump "{tree}"')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(git("status", "--porcelain", cwd=tree), "")
        self.assertIn("left uncommitted", r.stdout)

    def test_a_rerun_keeps_a_release_commit_not_pushed_yet(self) -> None:
        # release.sh resumes from its own commit: never reset it away.
        tree = self.work / "jubarte"
        git("clone", "-q", str(self.up), str(tree), cwd=self.tmp)
        (tree / "x").write_text("bumped")
        git("add", "x", cwd=tree)
        git("commit", "-q", "-m", "release", cwd=tree)
        (tree / "x").write_text("more")
        head = git("rev-parse", "HEAD", cwd=tree)
        r = self.run_fn(f'drop_stale_bump "{tree}"')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(git("rev-parse", "HEAD", cwd=tree), head)
        self.assertNotEqual(git("status", "--porcelain", cwd=tree), "")

    def test_the_release_tree_must_hold_the_checked_tree(self) -> None:
        # Review of #328: a push to upstream main between the sync and the
        # clone released a commit readiness never checked.
        tree = self.work / "jubarte"
        git("clone", "-q", str(self.up), str(tree), cwd=self.tmp)
        head = git("rev-parse", "HEAD", cwd=self.src)
        r = self.run_fn(f'check_release_tree "{tree}" {head}')
        self.assertEqual(r.returncode, 0, r.stderr)
        git("commit", "-q", "--allow-empty", "-m", "merge, same tree", cwd=tree)
        self.assertEqual(self.run_fn(f'check_release_tree "{tree}" {head}').returncode, 0)
        (tree / "x").write_text("x")
        git("add", "x", cwd=tree)
        git("commit", "-q", "-m", "someone else's", cwd=tree)
        r = self.run_fn(f'check_release_tree "{tree}" {head}')
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("readiness checked", r.stderr)


class AscConfig(Base):
    """Review of #328: the upload reads key_id and issuer_id too."""

    def check(self, record: str) -> str:
        key = self.tmp / "k.p8"
        key.write_text("KEY")
        cfg = self.tmp / "asc.json"
        cfg.write_text(record.replace("KEY_PATH", str(key)))
        r = self.run_fn('check_asc_config; echo "fails=$FAILS"', ASC_CONFIG=str(cfg))
        return r.stdout

    def test_a_complete_record_passes(self) -> None:
        out = self.check('{"key_path": "KEY_PATH", "key_id": "KID", "issuer_id": "ISS"}')
        self.assertIn("ok    app-store", out)
        self.assertIn("fails=0", out)

    def test_a_record_without_issuer_id_fails(self) -> None:
        out = self.check('{"key_path": "KEY_PATH", "key_id": "KID"}')
        self.assertIn("issuer_id", out)
        self.assertIn("fails=1", out)

    def test_a_record_with_an_empty_key_id_fails(self) -> None:
        out = self.check('{"key_path": "KEY_PATH", "key_id": "", "issuer_id": "ISS"}')
        self.assertIn("key_id", out)
        self.assertIn("fails=1", out)


class SetupMcp(Base):
    def test_the_version_is_unset_first_and_written_last(self) -> None:
        # Review of #328: a version written beside an old digest passed
        # readiness. Unset first, written last, it is never half done.
        write_exe(
            self.bin / "gh",
            """echo "gh $*" >> "$CALLS"
case "$*" in
  "release view"*) echo v1.2.3 ;;
  "release download"*) while [ "$1" != -D ]; do shift; done; : > "$2/mcp-publisher_linux_amd64.tar.gz" ;;
esac
""",
        )
        r = self.run_fn("setup_mcp")
        self.assertEqual(r.returncode, 0, r.stderr)
        writes = [c for c in self.calls() if c.startswith("gh variable")]
        self.assertTrue(writes[0].startswith("gh variable delete MCP_PUBLISHER_VERSION"), writes)
        self.assertTrue(writes[-1].startswith("gh variable set MCP_PUBLISHER_VERSION"), writes)
        self.assertEqual(sum("MCP_PUBLISHER_SHA256" in c for c in writes), 1)


class WorkFolder(Base):
    def test_a_relative_work_folder_is_taken_from_the_checkout(self) -> None:
        # Review of #328: a relative folder broke the rehearsal's origin
        # URL and the app folder release.sh is handed.
        r = self.run_fn(f'ROOT="{self.tmp}"; cd /; work_dir 9.9.9 release', JUBARTE_RELEASE_WORK=".scratch/x")
        self.assertEqual(r.stdout, f"{self.tmp}/.scratch/x\n")
        r = self.run_fn(f'ROOT="{self.tmp}"; work_dir 9.9.9 rehearse')
        self.assertEqual(r.stdout, f"{self.tmp}/.scratch/rehearse-v9.9.9\n")


class MainGuards(Base):
    def run_main(self, *args: str, **env: str) -> subprocess.CompletedProcess[str]:
        full = dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}", **env)
        return subprocess.run(["bash", str(PUBLISH), *args], env=full, capture_output=True, text=True,
                              stdin=subprocess.DEVNULL, timeout=60)

    def test_dry_run_is_refused_before_anything_runs(self) -> None:
        # Review of #328: release.sh --dry-run exits 0, after which the
        # live release went on to the App Store.
        r = self.run_main("9.9.9", "--dry-run")
        self.assertEqual(r.returncode, 1)
        self.assertIn("--rehearse", r.stderr)
        self.assertNotIn("Readiness", r.stdout)

    def test_another_release_repository_is_refused(self) -> None:
        # Review of #328: release.sh releases jandira-tech/jubarte alone.
        for env in ({"JUBARTE_UPSTREAM": "someone/fork"}, {"JUBARTE_UPSTREAM_URL": "/tmp/x.git"}):
            r = self.run_main("9.9.9", **env)
            self.assertEqual(r.returncode, 1, env)
            self.assertIn("jandira-tech/jubarte", r.stderr)
            self.assertNotIn("Readiness", r.stdout)


class AppStore(Base):
    def setUp(self) -> None:
        super().setUp()
        self.tree = self.tmp / "tree"
        self.app_origin = self.tmp / "app.git"
        git("init", "-q", "--bare", "-b", "main", str(self.app_origin), cwd=self.tmp)
        self.app = self.tree / "jubarte-app"
        git("clone", "-q", str(self.app_origin), str(self.app), cwd=self.tmp)
        git("commit", "-q", "--allow-empty", "-m", "app", cwd=self.app)
        git("push", "-q", "origin", "HEAD:main", cwd=self.app)
        scripts = self.app / "scripts"
        scripts.mkdir(parents=True)
        self.build = self.tmp / "build"
        write_exe(
            scripts / "build-release-app.sh",
            'echo "build $1 $2 ENGINE_SRC=$ENGINE_SRC" >> "$CALLS"\n'
            'mkdir -p "$2/engine/jubarte-app/dist" && : > "$2/engine/jubarte-app/dist/Jubarte.pkg"\n',
        )
        # asc-build-status.sh, in the app script's own table (newest first):
        # $OTHER rows, no 9.9.9 build before the upload; then one PROCESSING
        # poll, then the state the test asks for.
        write_exe(
            scripts / "asc-build-status.sh",
            'n=$(cat "$CALLS.n" 2>/dev/null || echo 0); echo $((n+1)) > "$CALLS.n"\n'
            "printf '%-10s %-16s %-28s %s\\n' VERSION PROCESSING UPLOADED EXPIRED\n"
            'if grep -q "^upload" "$CALLS" 2>/dev/null; then\n'
            '  [ "$n" -ge 2 ] && s=$FINAL || s=PROCESSING\n'
            "  printf '%-10s %-16s %-28s %s\\n' 9.9.9 \"$s\" 2026-12-01T00:00:00Z False\n"
            'fi\n'
            "printf '%s\\n' ${OTHER:+\"$OTHER\"}\n",
        )
        write_exe(self.bin / "xcrun", 'case "$*" in *--upload-app*) echo "upload $*" >> "$CALLS" ;; esac\n')
        write_exe(self.bin / "uv", 'echo "uv $*" >> "$CALLS"\n')
        write_exe(
            self.bin / "gh",
            'echo "gh $*" >> "$CALLS.gh"\n'
            'case "$*" in "pr view release/v9.9.9 -R arthrod/jubarte-app"*) echo "${PR_STATE:-MERGED}" ;;'
            ' *) exit 9 ;; esac\n',
        )
        self.asc = self.tmp / "asc.json"
        self.asc.write_text('{"key_id": "KID", "issuer_id": "ISS", "key_path": "/k.p8"}')

    def app_store(self, final: str, **env: str) -> subprocess.CompletedProcess[str]:
        """Runs app_store 9.9.9; App Store Connect reports the uploaded build
        PROCESSING once, then `final`."""
        return self.run_fn(
            f'app_store 9.9.9 "{self.tree}"',
            JUBARTE_APP_BUILD=str(self.build),
            ASC_CONFIG=str(self.asc),
            FINAL=final,
            PUBLISH_POLL_SECONDS="0",
            **env,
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

    def test_another_version_that_contains_this_one_is_not_this_build(self) -> None:
        # gitar on #328: 19.9.9 (or 9.9.90) matched 9.9.9 by substring and
        # suppressed the upload.
        other = "19.9.9     VALID            2026-11-01T00:00:00Z         False"
        r = self.app_store("VALID", OTHER=other)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(sum(c.startswith("upload") for c in self.calls()), 1)

    def test_an_open_app_release_pull_request_stops_before_the_build(self) -> None:
        # Review of #328: the app compiles its release branch's facts in, so
        # its release/vVER pull request merges before any build.
        r = self.app_store("VALID", PR_STATE="OPEN")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("release/v9.9.9", r.stderr)
        self.assertFalse(any(c.startswith("build") for c in self.calls()))

    def test_a_merged_pull_request_brings_the_app_checkout_up_to_it(self) -> None:
        other = self.tmp / "app2"
        git("clone", "-q", str(self.app_origin), str(other), cwd=self.tmp)
        git("commit", "-q", "--allow-empty", "-m", "merge release/v9.9.9", cwd=other)
        git("push", "-q", "origin", "HEAD:main", cwd=other)
        r = self.app_store("VALID")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(git("rev-parse", "HEAD", cwd=self.app), git("rev-parse", "HEAD", cwd=other))


if __name__ == "__main__":
    unittest.main()
