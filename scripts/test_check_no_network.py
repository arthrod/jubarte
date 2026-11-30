#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
"""Tests for check_no_network.py (#2018)."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_no_network


def run(*args: str) -> tuple[int, str, str]:
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = check_no_network.main(list(args))
    return code, out.getvalue(), err.getvalue()


CLEAN_TREE = """jubarte-redlines v0.17.0 (/x)
clap v4.5.0
mimalloc v0.1.43
zip v8.0.0
"""


class Crates(unittest.TestCase):
    def test_mcp_allows_only_sdk_runtime_dependencies(self):
        tree = "tokio v1.0.0\nmio v1.0.0\nsocket2 v0.6.0\n"
        self.assertEqual(check_no_network.network_crates(tree, "cli,mcp"), [])
        self.assertEqual(check_no_network.network_crates(tree), ["mio", "socket2", "tokio"])
        for name in ["reqwest", "rustls", "ureq", "hyper", "openssl"]:
            self.assertEqual(check_no_network.network_crates(tree + f"{name} v1.0.0\n", "cli,mcp"), [name])


    def test_a_network_crate_is_found_at_any_depth_and_prefix(self) -> None:
        tree = "jubarte-redlines v0.17.0\n├── ureq v2.10.0\n│   └── rustls v0.23.1\n"
        self.assertEqual(check_no_network.network_crates(tree), ["rustls", "ureq"])

    def test_a_name_that_only_contains_a_network_crate_is_not_one(self) -> None:
        tree = "hyperlink-rs v1.0.0\nmy-ureq-shim v0.1.0\n"
        self.assertEqual(check_no_network.network_crates(tree), [])


class Sources(unittest.TestCase):
    def test_spaced_network_paths_in_literals_stay_literal(self):
        for literal in ['"tokio :: net"', 'r#"tokio :: net"#', '"socket2 :: Socket"', '"text\\\n tokio :: net"']:
            src = self.tree({"jubarte-mcp/src/confinement.rs": f"let s = {literal};"})
            self.assertEqual(check_no_network.network_uses(src), [])
            src = self.tree({"jubarte-mcp/src/confinement.rs": f"let s = {literal}; tokio :: net :: lookup_host(x);"})
            self.assertEqual(len(check_no_network.network_uses(src)), 1)

    def test_whitespace_qualified_network_paths(self):
        for code in ["tokio :: net :: lookup_host(address)", "socket2 :: Socket :: new_dgram_ipv4()",
                     "tokio \n :: net :: lookup_host(address)"]:
            with self.subTest(code=code):
                src = self.tree({"jubarte-mcp/src/confinement.rs": code})
                self.assertEqual(len(check_no_network.network_uses(src)), 1)
        src = self.tree({"jubarte-mcp/src/confinement.rs": "tokio :: sync :: Semaphore;\nlet x = 1;\nuse socket2 :: Socket;"})
        self.assertEqual(check_no_network.network_uses(src),
                         ["src/jubarte-mcp/src/confinement.rs:3: use socket2 :: Socket;"])

    def test_mcp_runtime_and_stdio_only(self):
        safe = "tokio::runtime::Builder::new_current_thread();\ntokio::io::stdin();\ntokio::io::stdout();\n"
        src = self.tree({"jubarte-mcp/src/lib.rs": safe})
        self.assertEqual(check_no_network.network_uses(src), [])
        other = self.tree({"jubarte-doc/src/lib.rs": safe})
        self.assertEqual(len(check_no_network.network_uses(other)), 3)
        for code in ["tokio::net::TcpStream", "tokio::net::UnixStream", "use tokio::{net};",
                     "use tokio;", "tokio::runtime::Builder; reqwest::get(url)",
                     "rustls::ClientConfig", "std::net::UdpSocket", "use hyper::Client", "openssl::ssl",
                     # Review of #287: the dependency check allows mio for the runtime.
                     "mio::net::UnixStream::connect(path)", "use mio::net::TcpStream;"]:
            with self.subTest(code=code):
                src = self.tree({"jubarte-mcp/src/lib.rs": code})
                self.assertEqual(len(check_no_network.network_uses(src)), 1)


    def test_mcp_runtime_is_allowed_when_src_is_the_crate_itself(self):
        # Review of #289: `--src crates/jubarte-mcp` scans the same crate.
        safe = "tokio::runtime::Builder::new_current_thread();\ntokio::io::stdin();\n"
        src = self.tree({"jubarte-mcp/src/lib.rs": safe})
        self.assertEqual(check_no_network.network_uses(src / "jubarte-mcp"), [])
        bad = self.tree({"jubarte-mcp/src/lib.rs": "tokio::net::TcpStream"})
        self.assertEqual(len(check_no_network.network_uses(bad / "jubarte-mcp")), 1)

    def test_path_separators_are_normalized_in_linear_time(self):
        # Review of #289: one pass, not one rebuild of the file per `::`.
        import time
        body = "\n".join(f'let s{i} = "a :: b"; std :: path :: Path::new("x");' for i in range(20000))
        src = self.tree({"jubarte-doc/src/lib.rs": body + "\nstd :: net :: TcpStream::connect(a);\n"})
        started = time.monotonic()
        uses = check_no_network.network_uses(src)
        self.assertLess(time.monotonic() - started, 5.0)
        self.assertEqual(len(uses), 1)
        self.assertTrue(uses[0].split(":")[1] == "20001", uses)

    def test_mcp_confinement_runtime_apis_are_scoped(self):
        # Filesystem integration: the scanner walks real temporary source trees.
        safe = "\n".join([
            "use tokio::sync::{OwnedSemaphorePermit, Semaphore};",
            "tokio::select! { biased; }",
            "tokio::spawn(async {});",
            "tokio::task::spawn_blocking(move || {});",
        ])
        for location in ["jubarte-mcp/src/confinement.rs", "jubarte-mcp/tests/job_lifetime.rs"]:
            with self.subTest(location=location):
                self.assertEqual(check_no_network.network_uses(self.tree({location: safe})), [])
                for bad in ["tokio::net::TcpStream", "use tokio::{sync, net};", "tokio::syncx::bad", "tokio::task::spawn_blocking_elsewhere()"]:
                    self.assertEqual(len(check_no_network.network_uses(self.tree({location: bad}))), 1)
        self.assertEqual(len(check_no_network.network_uses(self.tree({"jubarte-doc/src/lib.rs": safe}))), 4)


    def tree(self, files: dict[str, str]) -> Path:
        root = Path(tempfile.mkdtemp()) / "src"
        for name, text in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return root

    def test_the_self_update_code_may_use_the_network(self) -> None:
        # The self-update code lives in the jubarte-cli crate (plan T4.8).
        src = self.tree(
            {
                "jubarte-cli/src/update.rs": "use self_update::backends::github;\n",
                "jubarte-cli/src/update/zipsign.rs": "let s = std::net::TcpStream::connect(a);\n",
                "jubarte-cli/src/lib.rs": "fn hyperlink() {} // std::net is named in a comment only\n",
            }
        )
        self.assertEqual(check_no_network.network_uses(src), [])

    def test_a_network_api_elsewhere_is_named_with_its_line(self) -> None:
        src = self.tree(
            {
                "lib.rs": "fn a() {}\nuse std::net::TcpStream;\n",
                "bin/jubarte.rs": "let r = ureq::get(url).call();\n",
            }
        )
        self.assertEqual(
            check_no_network.network_uses(src),
            [
                "src/bin/jubarte.rs:1: let r = ureq::get(url).call();",
                "src/lib.rs:2: use std::net::TcpStream;",
            ],
        )

    def test_a_url_in_a_string_hides_nothing_after_it(self) -> None:
        # `//` inside a string literal is no comment (pi review, 2026-10-31).
        src = self.tree({"lib.rs": 'let u = "http://x"; use std::net::TcpStream;\n'})
        self.assertEqual(len(check_no_network.network_uses(src)), 1)

    def test_block_comments_are_comments_and_keep_line_numbers(self) -> None:
        src = self.tree({"lib.rs": "/* use ureq::get;\n std::net */\nfn a() {}\nuse tokio::net::TcpStream;\n"})
        self.assertEqual(
            check_no_network.network_uses(src),
            ["src/lib.rs:4: use tokio::net::TcpStream;"],
        )

    def test_a_command_that_fetches_is_a_network_use(self) -> None:
        src = self.tree({"lib.rs": 'let s = Command::new("curl").arg(u).output();\n'})
        self.assertEqual(len(check_no_network.network_uses(src)), 1)

    def test_a_raw_string_and_a_char_literal_do_not_open_a_comment(self) -> None:
        src = self.tree({"lib.rs": "let a = r#\"//\"#; let b = '/'; use ureq::get;\n"})
        self.assertEqual(len(check_no_network.network_uses(src)), 1)

    def test_a_function_named_after_self_update_is_not_a_use(self) -> None:
        src = self.tree({"bin/jubarte.rs": "fn run_self_update() {}\n"})
        self.assertEqual(check_no_network.network_uses(src), [])


class Tree(unittest.TestCase):
    def test_every_shipped_feature_set_on_every_target(self) -> None:
        self.assertIn("cli,mcp", check_no_network.FEATURE_SETS)
        commands = [check_no_network.tree_command(f) for f in check_no_network.FEATURE_SETS]
        self.assertTrue(all("--target" in c and "all" in c for c in commands))
        self.assertEqual([c.count("--features") for c in commands], [0, 1, 1, 1])
        self.assertNotIn("self-update", " ".join(check_no_network.FEATURE_SETS))

    def test_the_tree_may_resolve_other_targets_crates(self) -> None:
        # `--target all` needs the manifests of crates no host build fetched
        # (crunchy, under half on spirv); `--offline` failed CI there (#301).
        for features in check_no_network.FEATURE_SETS:
            self.assertNotIn("--offline", check_no_network.tree_command(features))


class Main(unittest.TestCase):
    def write(self, text: str) -> Path:
        path = Path(tempfile.mkdtemp()) / "tree.txt"
        path.write_text(text, encoding="utf-8")
        return path

    def test_a_clean_tree_and_sources_pass(self) -> None:
        src = Sources.tree(Sources(), {"lib.rs": "fn a() {}\n"})
        code, out, _ = run("--tree", str(self.write(CLEAN_TREE)), "--src", str(src))
        self.assertEqual(code, 0, out)

    def test_a_network_crate_fails(self) -> None:
        src = Sources.tree(Sources(), {"lib.rs": "fn a() {}\n"})
        code, out, _ = run("--tree", str(self.write(CLEAN_TREE + "reqwest v0.12.0\n")), "--src", str(src))
        self.assertEqual(code, 1)
        self.assertIn("network crate without self-update: reqwest", out)

    def test_usage_errors_exit_2(self) -> None:
        self.assertEqual(run("--bogus")[0], 2)
        self.assertEqual(run("--src", "/nonexistent/dir")[0], 2)
        self.assertEqual(run("--tree", "/nonexistent/tree.txt")[0], 2)

    def test_this_repository_passes(self) -> None:
        code, out, err = run()
        self.assertEqual(code, 0, out + err)


if __name__ == "__main__":
    unittest.main()
