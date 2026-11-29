# Release-chain security: minimum plan (SC1–SC4)

Date: 2026-11-25. Basis: `main` at f4766d707, plus the live settings of jandira-tech/jubarte read with `gh api` today.
Status: Arthur decided 2026-11-29: **public issues**, and **`'self-hosted'` stays the first-option fallback** (SC2 is an accepted, documented risk; no runner-default change).

> **As built, 2026-11-29.** Read this before the rest. Where the sections below disagree with this box, this box is right.
>
> - **SC5 / L1 withdrawn: my finding was wrong.** The verifier has 17 tests (`tests/it_cli/self_update_signature.rs`, fixtures in `tests/data/self_update/`, signed by zipsign 0.2.2). My grep missed the repo-root `tests/`. Evidence: the suite passes 17/17. All fixtures re-signed with zipsign 0.2.1 and fresh keys also pass 17/17. Mutating the verifier to always return Ok fails 12/17. #2557 is closed as not planned. "An empty key set returns Err" was also dropped: an empty set returning Ok is deliberate, because the caller verifies only when a key is shipped.
> - **L2 (#2558) → arthrod/jubarte#204, branch `sec/01-ci-hygiene`.** It is not the step split below. Processes are reaped when the job ends, not between steps, so a leftover build process could read a later step's `/proc/<pid>/environ`. zipsign is therefore built by its own secret-free `zipsign` job and handed over as an artifact. `sign` runs `scripts/sign_archives.sh` on `ubuntu-latest` in environment `signing`. `ci_policy.py` was not written: the measurers are a `Signing` class in the existing `scripts/test_release_workflow.py`, with RED 9 → GREEN 57/57. `scripts/release.sh` step 0 refuses a repository-level `ZIPSIGN_PRIVATE_KEY` and an unprotected `signing` environment.
> - **L3 (#2559) → arthrod/jubarte#205, branch `sec/02-build-pins`.** The rustup-init checksum was **already on main** (13518d656), so that half of the issue was wrong too. Its hashes match static.rust-lang.org. The images were also not all as I listed: the musllinux wheels build in `ghcr.io/rust-cross/rust-musl-cross:{x86_64,aarch64}-musl`, not musllinux images. The five build images are now digest-pinned, the wheel rows pass the action's own default image as `container:`, and `maturin-version: v1.16.0` is pinned (it used to float within `>=1.14,<2.0`). The measurer is `BuildPins` in the same test file: RED 3 → GREEN 61/61, plus a registry check of all 5 digests. **Still unpinned:** inside the wheel containers, maturin-action pipes `sh.rustup.rs`, the uv installer, patchelf and cffi. Closing that means replacing the action, which is out of the minimum and documented in `docs/maintainers/build-images.md`.
> - **A1–A6 (#2560) and L4 (#2561) are waiting on Arthur.** L4 needs `keys/release-signing.pub`. L4's AC2 uses the existing `tests/data/self_update/signed-a.*` fixtures, since there are no L1 fixtures. Until A1/A2 are done, the next release run creates `signing` with no protection.

This plan is the smallest set of changes that closes the four release-chain findings. It replaces Tasks 2 and 3 of `PLAN.md` for these items. F11 and F12 (the updater decoy and its size cap) stay in Task 3 as hardening. They are not in the minimum: once signatures are enforced, a decoy or swapped archive fails the signature check anyway.

---

## 1. Corrections to the inspection (read this first)

Four things I wrote earlier were wrong or overstated:

| # | What I said | What is true |
|---|---|---|
| C1 | SC1: "CI signs releases, but the client ignores it." | **No release has ever been signed.** `ZIPSIGN_PRIVATE_KEY` is not set anywhere: not as a repo secret, and not on the `release` environment. The v0.18.0 run log says "the archives stay unsigned (checksum only)". The client ignores signatures *and* there are none to check. |
| C2 | SC2 is live: PR CI and the publish jobs share a persistent self-hosted runner. | **Not live on jandira-tech.** `LINUX_RUNNER=ubuntu-latest` is set, and there are no self-hosted runners registered. What remains is a *latent* fallback: 28 places on current main say `vars.LINUX_RUNNER \|\| 'self-hosted'`. Delete the variable or fork the repo, and every job, PR CI included, targets a `self-hosted` label. |
| C3 | PLAN Task 2 AC4 and the preflight item "Arthur creates trusted-publisher entries". | **OIDC trusted publishing already exists (#1642).** The crates.io, PyPI and npm jobs run on `environment: release` with `id-token: write` and no long-lived tokens. AC4 and that preflight item are obsolete. |
| C4 | My warning that a public plan would disclose these findings. | **Overstated.** All four are readable in public code today. `update.rs:50` says `RELEASE_KEYS = &[]`, and the workflows are public. A public issue makes them easier to find but reveals nothing new. |

Two new findings from today's checks are now in the minimum:

| # | Finding | Why it is in the minimum |
|---|---|---|
| **SC5** | `crates/jubarte-cli/src/update/zipsign.rs` is a hand-written verifier: 216 lines that parse tar and zip signature blocks and check ed25519ph over SHA-512. **It has no tests.** Nothing in the repo has ever run it against an archive that zipsign actually signed. | SC1's fix turns this code on for every user. A verifier that has never run on real input either rejects every good release, which bricks self-update, or accepts something it should not. Either way, enforcing it untested is worse than not enforcing it. |
| **SC6** | The `release` environment has **no required reviewers**. Its only rule is a branch policy: tags `v*`. The GitHub-release job, which signs the archives, runs **outside** that environment on purpose (`release.yml:318-320`), so its OIDC token cannot satisfy a registry's trusted publisher. | (a) Anyone with write access can push a `v*` tag and ship, and from SC1 on, sign. (b) `docs/SELF_UPDATE.md` step 3 says to store the key as a *repository* secret. That makes it readable by every workflow on every branch, PR CI included. An *environment* secret on `release` would not reach the signing job at all. Section 4 fixes this with a separate `signing` environment. |

One smaller discrepancy: `docs/SELF_UPDATE.md:126` shows `include_bytes!("../keys/release-signing.pub")`, but the doc comment at `update.rs:43` shows `../../../keys/…`. The second one is correct, since `keys/` is at the repo root. The wrong path fails the build loudly, so it is not a security bug, but Layer 4 fixes the doc.

---

## 2. Threat in one paragraph

Today `jubarte self-update` installs whatever archive the latest GitHub release of jandira-tech/jubarte holds, checked only against `SHA256SUMS.txt` from **the same release**. Anyone who can change release assets, through a stolen maintainer token, a compromised workflow, or a moved base-image tag that poisons the build, can ship a binary that every installed client accepts. The fix: sign the archives in CI with a key that only a reviewed, tag-gated job can reach. Build them from inputs pinned by digest. Have the client enforce the signature from a named release onward, using a verifier that has been tested against real signed archives.

**What the minimum cannot fix.** Clients at ≤ 0.20.0 have no key and will never verify anything. Protection starts from the first keyed release (call it 0.21.0). Every user's one update *to* 0.21.0 is checksum-only. This is inherent, so say it in `docs/SELF_UPDATE.md` and in the 0.21.0 release notes.

---

## 3. Order and why

```
L1  sec/01-verifier-tests     SC5  #2557       (code only; no secrets)
L2  sec/02-ci-hygiene         SC3  #2558       (must merge BEFORE the key exists)
L3  sec/03-pin-build-inputs   SC4  #2559       (before the first signed release)
--  Arthur: key + environment (A1–A6)    SC6, SC1 prerequisites  #2560
L4  sec/04-enforce-signatures SC1  #2561       (needs the public key from A4)
--  Release 0.21.0, then verify          (the only CI wait)
```

L1–L3 do not depend on each other's code, but they are stacked with `gh stack` (one stack, one layer each). L4 must come last: it is the only layer that changes what users run. Arthur's steps A1–A6 fit between L3 and L4, and **A3 (creating the secret) must not happen before L2 is merged**.

---

## 4. Layers

Every layer follows the same steps:

1. Issue first. The body's first line is `@coderabbitai plan`. If Arthur chooses the private-advisory route (§6), use a draft GHSA instead.
2. RED measurer on `main`.
3. Failing test.
4. Fix.
5. GREEN measurer.
6. Local suite.
7. Commit and `gh stack`.
8. A reviewer from another corpus runs the measurers.
9. Close the issue.

There is no CI wait except after the release.

### L1 · `sec/01-verifier-tests`: test the verifier (SC5) — WITHDRAWN 2026-11-29, see the box at the top

**Change.**
- Add test fixtures under `crates/jubarte-cli/tests/fixtures/zipsign/`, generated once with the **real** `zipsign 0.2.1` CLI and a throwaway key that is committed as a *test* key:
  - `signed.tar.gz` and `signed.zip`, each holding a dummy `jubarte` member;
  - `unsigned.tar.gz` and `unsigned.zip`;
  - `tampered.tar.gz`: signed, then one payload byte flipped;
  - `tampered.zip`: signed, then one byte flipped;
  - `wrong-key.tar.gz`: signed with a second throwaway key.
- Add `scripts/make_zipsign_fixtures.sh`, which regenerates the fixtures into `.scratch/`, so a reviewer can rebuild them and diff.
- Add unit tests in `zipsign.rs`:
  - signed with the test key → `Ok`;
  - unsigned → `Err`;
  - tampered → `Err`;
  - wrong key → `Err`;
  - signed, and the key set holds `[other, test]` → `Ok`, which tests key rotation;
  - an empty key set → `Err`, which shows the check fails closed.
- No production code changes, unless a test finds a bug. If one does, fix it in this layer and say so in the PR.

**Acceptance criteria.**
- [ ] **AC1:** `cargo nextest run -p jubarte-cli --features self-update -E 'test(/zipsign/)'` runs ≥ 6 tests and all pass. On `main` it runs **0** tests (RED = no tests exist).
- [ ] **AC2:** The fixtures come from the real CLI. Measure: `scripts/make_zipsign_fixtures.sh .scratch/zs && zipsign verify tar .scratch/zs/signed.tar.gz .scratch/zs/test.pub` exits 0, and the same command on `tampered.tar.gz` exits non-zero. This is an independent check that the fixtures mean what the tests claim.
- [ ] **AC3:** The tests in AC1 must fail if verification is broken. Measure: temporarily make `verify_signature` return `Ok(())` and run AC1. At least 4 tests must fail. Revert the change afterwards; the reviewer runs this.

### L2 · `sec/02-ci-hygiene`: keep the key away from untrusted code (SC3) — built differently, see the box at the top

**Change.**
- `release.yml` "Sign archives":
  - Split it into **Install zipsign**: `cargo install zipsign --locked --version 0.2.1`, with **no** secret in its env.
  - Then **Sign archives**, which receives `ZIPSIGN_PRIVATE_KEY` and runs only the installed binary.
  - Move the signing shell into `scripts/sign_archives.sh` so it can be run locally.
- Move the signing step into a **new job `sign`**:
  - `needs: [binaries]`;
  - `environment: signing`;
  - `permissions: contents: read`, with no `id-token`;
  - it downloads the archive artifacts, signs them, and re-uploads them;
  - the GitHub-release job then `needs: sign`.

  This lets the key be an environment secret on `signing` with a required reviewer (A2). The `release` job keeps its "no environment claim" property, and `signing`'s claim does not match any registry's trusted publisher (those are bound to `release`).
- The `vars.LINUX_RUNNER || 'self-hosted'` fallback stays as it is in all 28 places (27 at f4766d707; a ci.yml job added since) (Arthur, 2026-11-29). The new `sign` job runs on `ubuntu-latest`, hard-coded, like the existing GitHub-release job (`release.yml:316`): the job that holds the key is never on a persistent box.
- Record SC2 as an accepted risk in `docs/maintainers/` (one paragraph): the fallback sends every job, fork PRs included, to a `self-hosted` label when `LINUX_RUNNER` is unset; what keeps fork code off such a runner is the fork-PR approval policy `all_external_contributors`, which must stay.

**Acceptance criteria.**
- [ ] **AC1:** No step that runs `cargo install` or `cargo build` can see a secret. Measure: `uv run --with pyyaml scripts/ci_policy.py secrets-in-build .github/workflows`. It exits 1 on `main`, naming `release.yml` "Sign archives", and 0 after the change. The script flags any step whose `env` references `secrets.*` and whose `run` contains `cargo install`, `cargo build`, `pip install`, `uv pip` or `pnpm install`.
- [ ] **AC2:** `ZIPSIGN_PRIVATE_KEY` is referenced in exactly one job, and that job has `environment: signing`. Measure: `ci_policy.py secret-scope ZIPSIGN_PRIVATE_KEY signing` exits 0.
- [ ] **AC3:** The `sign` job never lands on a self-hosted runner. Measure: `ci_policy.py runs-on .github/workflows/release.yml sign` prints `ubuntu-latest`, and `rg -c "'self-hosted'" .github/workflows` still equals its count on main (28 at 7881cb6f0; unchanged, by decision).
- [ ] **AC4:** `actionlint` exits 0.
- [ ] **AC5:** Signing works end to end without CI. Measure: `scripts/sign_archives.sh` with a throwaway key generated into `.scratch/sig/`, over a dummy tar.gz and zip, then `zipsign verify` on both, exits 0. Tamper with one byte and it must fail.

### L3 · `sec/03-pin-build-inputs`: build from pinned inputs (SC4) — built, see the box at the top

Pin only the inputs that end up in **shipped** artifacts. The smoke-test images (`ubuntu:20.04`, `debian:10`, `ubuntu:24.04`, `alpine`, `python:3.12-alpine`) only run the finished binary. They are out of the minimum.

**Change.**
- `release.yml:109-110`: `quay.io/pypa/manylinux_2_28_{x86_64,aarch64}@sha256:<digest>`.
- `release.yml:123`: `rust:1-alpine@sha256:<digest>`. Use the multi-arch index digest, so that the same pin works on the arm runner.
- Wheels (`PyO3/maturin-action`, `:224-262`): set `container:` per matrix row to the same digest-pinned manylinux image, and to the musllinux_1_2 image by digest. Today the action picks its image by tag.
- `scripts/build_manylinux_binary.sh:23-24`: check `rustup-init` 1.28.2 against a pinned SHA-256 (one per target) before running it. Today it is only fetched over HTTPS.
- In `docs/maintainers/`, add one paragraph: how to bump a digest (`docker buildx imagetools inspect <image>:<tag>`), and that a bump is its own reviewed PR.

**Acceptance criteria.**
- [ ] **AC1:** Every image used to build shipped artifacts is pinned by digest. Measure: `ci_policy.py digests --scope build .github/workflows/release.yml` exits 0. On `main` it exits 1 and lists 5 images.
- [ ] **AC2:** A wrong rustup hash stops the build. Measure: run `scripts/build_manylinux_binary.sh` in the pinned image with the expected hash set to zeros. It must exit non-zero before `rustup-init` runs. (This is local docker; on macOS use the aarch64 image.)
- [ ] **AC3:** A digest is a real image, not a typo. Measure: `docker manifest inspect <each pinned ref>` exits 0 for all of them.
- [ ] **AC4:** The pinned build still produces all 7 archives and all wheels. Measured at the 0.21.0 release (§5), the only CI wait.

### Arthur-only steps (between L3 and L4; nothing here can be done from this session)

- [ ] **A1:** Create the environment `signing` on jandira-tech/jubarte. Deployment branch policy: tags `v*`.
- [ ] **A2:** Add a **required reviewer** (yourself, at least) to **both** `signing` and `release`. Consider "prevent self-review" if a second maintainer exists. This closes SC6(a): a pushed tag no longer ships, or signs, without a click.
- [ ] **A3:** **Only after L2 is merged:** run `zipsign gen-key ~/secure/jubarte-release-signing.key keys/release-signing.pub` on your machine. Then store the private key, base64 on one line, as an **environment** secret:

  ```bash
  base64 < ~/secure/jubarte-release-signing.key | tr -d '\n' | gh secret set ZIPSIGN_PRIVATE_KEY --env signing --repo jandira-tech/jubarte
  ```

- [ ] **A4:** Hand over `keys/release-signing.pub`, which holds 32 bytes and is public.
- [ ] **A5:** Make an offline backup of the private key, kept apart from the machine that generated it. Losing it means a key rotation, which `docs/SELF_UPDATE.md` covers. A leak means an emergency rotation.
- [ ] **A6:** Check that the secret is where it should be. `gh secret list --repo jandira-tech/jubarte` must **not** list it. `gh secret list --env signing --repo jandira-tech/jubarte` must list it.

### L4 · `sec/04-enforce-signatures`: turn the check on (SC1)

**Change.**
- Commit `keys/release-signing.pub` (from A4).
- `update.rs:50`: `const RELEASE_KEYS: &[ReleaseKey] = &[*include_bytes!("../../../keys/release-signing.pub")];`
- `update.rs:54`: `const FIRST_SIGNED_RELEASE: Option<&str> = Some("0.21.0");`, or whatever the next version is. Never raise it later.
- `docs/SELF_UPDATE.md`:
  - fix the `include_bytes!` path;
  - change step 3 to the `--env signing` command;
  - add a paragraph saying that ≤ 0.20.0 cannot verify, and that the update *to* 0.21.0 is checksum-only.
- Release notes for 0.21.0 say the same thing.

**Acceptance criteria.**
- [ ] **AC1:** The existing `the_shipped_key_set_and_threshold_agree` test and the `signature_required` tests (`update.rs:1293-1343`) pass with the real key.
- [ ] **AC2:** The shipped key rejects the L1 test fixtures (`signed.tar.gz` was signed by the *test* key). Measure: a new test, `shipped_key_rejects_test_signed_fixture`, passes. This proves that the build's key is not the test key.
- [ ] **AC3:** `jubarte self-update --version 0.20.0 --yes`, run from a 0.21.0 build in `.scratch/`, prints the "predates signed releases" note and installs. This is the downgrade path, which is checksum-only by design.
- [ ] **AC4 (post-release):**
  - `gh release download v0.21.0 -D .scratch/rel` and `zipsign verify` on each of the 7 archives against `keys/release-signing.pub` all exit 0;
  - the `sign` job log shows 7 "signed" lines;
  - the run waited for an approval on `signing`. Measure: `gh api repos/jandira-tech/jubarte/actions/runs/<id>/approvals` is non-empty.
- [ ] **AC5 (post-release):** A 0.21.0 binary refuses a forged update. Measure:
  - start a local HTTPS mock of the release API with a re-signed `v0.21.1` archive (signed with the L1 test key) and a matching `SHA256SUMS`;
  - point `self-update` at the mock through its test hook. If none exists, run the same scenario as an integration test on the `verify_archive` closure;
  - it must exit non-zero and leave the binary unchanged (same `sha256` before and after).

---

## 5. The one CI wait

After L4 merges: cut 0.21.0 with `scripts/release.sh`, approve `signing` and `release`, and wait at most 10 minutes per checkpoint. Then run L3 AC4 and L4 AC4–AC5. If a hosted runner is blocked by billing, the local measurers from L1–L4 are the evidence, and the release waits. **Do not cut 0.21.0 without signatures**: once `FIRST_SIGNED_RELEASE = 0.21.0` ships, an unsigned 0.21.0 is refused by the clients that would install it, so the release must be signed.

---

## 6. Disclosure route (decided: public issues, 2026-11-29)

- **Option A, public issues as usual** (your "issues are the method" rule). This is reasonable here because every finding is already readable in public code (C4). The cost is that it advertises the window until 0.21.0 ships.
- **Option B, a private GitHub security advisory** (GHSA draft on jandira-tech/jubarte) for SC1, SC5 and SC6, with public issues for SC2–SC4. This follows the usual convention and lets you publish after 0.21.0. The cost is that it breaks the `@coderabbitai plan` flow for those three, because CodeRabbit does not see draft advisories.

My recommendation is **B for SC1/SC5/SC6 and A for the rest**, but the gain over A is small, because the code already tells anyone who looks.

---

## 7. Out of the minimum (deliberately)

- F11 (the updater decoy) and F12 (download cap tuning): Task 3 hardening.
- Digest pins for the smoke-test images: they never ship.
- Moving off `cargo install zipsign` (for example, to a pinned release binary with a checksum): L2 already denies it the key, so the remaining risk is a broken signature, which L2 AC5 and L4 AC4 catch.
- Sigstore/cosign, or a second signature over `SHA256SUMS`: worthwhile later, not needed to close SC1.
- Changing the `'self-hosted'` fallback (SC2): kept by decision; see L2's accepted-risk note.
- Raising the fork-PR approval policy on arthrod/jubarte (`first_time_contributors`): it has no runners and no secrets.

## 8. Effort

L1 about 2 h. L2 about 3 h, mostly `ci_policy.py` and the job split. L3 about 1.5 h. L4 about 1 h. A1–A6 take about 15 minutes of Arthur's time. Then one release.
