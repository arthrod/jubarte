<!--
SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC

SPDX-License-Identifier: Apache-2.0
-->

# Publishing a release: one command

`scripts/publish.sh` publishes a release to every channel in one run:

| Channel | Packages | Who publishes |
|---|---|---|
| crates.io | the ten workspace crates (`scripts/publish_crates.sh`'s order) | `release.yml`, through OIDC. A crate crates.io has never seen goes up once from this machine with a token. |
| npm | `jubarte-wasm`, `jubarte-redlines` (the `npx` CLI) | `release.yml`, through OIDC |
| PyPI | `jubarte-docx` (seven wheels and the sdist), `jubarte-redlines` (the shim) | `release.yml`, through OIDC |
| MCP Registry | `server-*.json`, one record per `.mcpb` bundle (`io.github.jandira-tech/…`) | `release.yml`'s `publish-mcp-registry` job (`mcp-publisher`, GitHub OIDC) |
| GitHub release | CLI archives, wheels, skill ZIPs, plugin ZIPs, `.mcpb` bundles, checksums, provenance | `release.yml` |
| Mac App Store | the Jubarte app (`arthrod/jubarte-app`), as a signed `.pkg` | this script: build, upload, wait for VALID, version record. "Submit for Review" stays a human click. |

Directories that mirror the MCP Registry, PulseMCP among them, take the
records from it, so nothing else needs to be uploaded for them.

## The release

```sh
scripts/publish.sh --check 0.21.0        # readiness only: changes nothing, exits 1 on any FAIL
scripts/publish.sh --init-notes 0.21.0   # writes .scratch/release-v0.21.0/notes.md
$EDITOR .scratch/release-v0.21.0/notes.md
scripts/publish.sh 0.21.0                # the release
```

Run it from the canonical checkout, on `main`, with a clean tree. The script
never builds or tags in that checkout. In order, it:

1. **Checks readiness.** The same report as `--check`. Any FAIL stops the run
   before anything leaves the machine.
2. **Syncs upstream.** It fast-forwards `jandira-tech/jubarte` main to this
   checkout's main, through a pull request when a ruleset refuses the push.
   The trusted publishers of crates.io, npm and PyPI, and the MCP Registry's
   `io.github.jandira-tech` namespace, accept only that repository's
   `release.yml`.
3. **Makes the release tree.** It clones `jandira-tech/jubarte` (with the
   corpus submodule and `fetch_fixtures.py`) into `.scratch/release-vX.Y.Z/`,
   puts `arthrod/jubarte-app` beside it, and copies the app's provisioning
   profiles across from your app checkout.
4. **Runs `scripts/release.sh` in that tree** with the six summaries from
   the notes file. It adds `--local-publish-crates` when a crate is new on
   crates.io. `release.sh` keeps its own gates and its type-the-tag
   confirmation (the point of no return), then waits for `release.yml` to
   publish every registry and checks each one.
5. **Publishes to the App Store.** It runs the app's `build-release-app.sh`,
   uploads the signed `Jubarte.pkg` with `xcrun altool`, polls
   `asc-build-status.sh` until the build is VALID, and runs
   `asc-new-version.py --apply`.
6. **Brings the fork back up to date.** This main, and its `origin`, move
   to the upstream's main. The script then prints what is left for you:
   - a trusted publisher on crates.io for any crate that was new;
   - the App Store listing refresh, then "Submit for Review"
     (`MAC_APP_STORE_RELEASE.md` in the app repository).

A rerun resumes: every step skips what is already done. That covers a
version a registry already holds, a pkg already built, and a build App Store
Connect already has. `--skip-app-store` and `--skip-upstream-sync` leave those
phases out. Any other flag passes through to `release.sh`, for example
`--local-publish` when a trusted publisher fails.

## One-time setup

`--check` reports each of these as a FAIL until it is done:

- **GitHub:** `gh auth login` as a maintainer of `jandira-tech/jubarte`. The
  `release` environment exists for registry trusted publishing, and the
  `github-release` environment requires a reviewer for GitHub publication.
- **MCP Registry:** `scripts/publish.sh --setup-mcp` sets the three
  variables `release.yml` reads:
  - `MCP_REGISTRY_NAMESPACE` (`io.github.jandira-tech`);
  - `MCP_PUBLISHER_VERSION`;
  - `MCP_PUBLISHER_SHA256`, the newest `mcp-publisher` release pinned by
    its archive's sha256.

  Rerun it to move to a newer `mcp-publisher`.
- **Release protection:** `scripts/publish.sh --setup-github` adds a tag
  ruleset that lets only admins push a `v*` tag, and gives the `release`,
  `github-release` and `signing` environments a deployment policy of `v*`
  tags only. It adds the current maintainer as `github-release`'s required
  reviewer when none exists and preserves all other reviewers. `release.yml`
  also refuses a lightweight tag and a tag whose commit is not on main,
  before any other job runs.
- **Signed self-update:** `scripts/publish.sh --setup-signing 0.21.0`, once,
  before the first signed release. It generates the zipsign key pair, keeps
  the private key outside the repository
  (`~/.config/jubarte/release-signing.key`, or `JUBARTE_SIGNING_KEY`),
  stores it as the `signing` environment's `ZIPSIGN_PRIVATE_KEY` with you as
  its required reviewer, and commits `keys/release-signing.pub` with the
  updater's `RELEASE_KEYS` and `FIRST_SIGNED_RELEASE`. Until then
  `self-update` trusts `SHA256SUMS.txt` alone, which whoever can replace a
  release asset can replace too. Back the private key up offline:
  `docs/SELF_UPDATE.md`, Signed releases.
- **crates.io:** `cargo login` with a token that can publish new crates,
  while any crate is new (`jubarte-mcp` until its first release). After that
  first publish, add its trusted publisher: repository
  `jandira-tech/jubarte`, workflow `release.yml`, environment `release`.
- **Release evidence:** `release_info/` must hold the version's six files
  from the bench's `jubarte_release_info` flow (`release_info/README.md`).
  They need Word, so they are made on the bench machine before the release.
- **The changelog:** `## [Unreleased]` holds the release's changes, and cites every user-facing PR merged since the last release (release.sh step 2 checks the citations). The release turns that section into the dated `## [X.Y.Z]` section and adds its link footer. `--promote-changelog X.Y.Z` previews the change.
- **bench-ops:** `uv tool install git+https://github.com/arthrod/bench-ops` gives `bench`; a clone of bench-ops gives it its `repos.toml`: at its default root, `$HOME/T/bench`, or wherever `BENCH_ROOT` names. `bench fetch` pins the site's benchmark release in the app checkout.
- **App Store, on an Apple silicon Mac:**
  - Xcode, with its license accepted (`sudo xcodebuild -license`). `release.sh`'s app gate builds the app's StoreKit library with it, and the upload uses its `altool`. `publish.sh` uses `/Applications/Xcode.app` even when `xcode-select` names the Command Line Tools;
  - the "Apple Distribution" and "3rd Party Mac Developer Installer"
    certificates of Jandira Technologies in the login keychain;
  - `~/.appstoreconnect/jubarte.json` with `key_path`, `issuer_id` and
    `key_id`;
  - the provisioning profiles `embedded.provisionprofile` and
    `finder.provisionprofile` in `jubarte-app/src-tauri/` of your app
    checkout. Set `JUBARTE_APP_DIR` when that checkout is elsewhere.

`scripts/test_publish_sh.py` tests the script. The network and Apple
commands (`curl`, `gh`, `security`, `xcrun`, the app's scripts, `pnpm`,
`bench`, `uv`) are stubs. `git` and `jq` are the real ones, on throwaway
repositories, so the tests need both installed.
