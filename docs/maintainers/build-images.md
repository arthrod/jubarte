<!-- SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Build images and tools in the release

`release.yml` builds the shipped Linux binaries and wheels inside containers
(macOS and Windows build on the runner itself). Every
container is named by digest (`image:tag@sha256:…`), so a tag that is moved to
another image changes nothing until a maintainer bumps the pin. Docker ignores
the tag when a digest is present; the tag is there so a reader can tell what
the pin tracks. `scripts/test_release_workflow.py` (`BuildPins`) reads the image of each
`docker run` that runs `scripts/build_*` and every `image=` that build can
take, and fails on one without a digest or on a case arm that names another
architecture's image. Pinned 2026-11-29 (#2559):

| Where | Image | Tag the pin tracks |
| --- | --- | --- |
| `binaries`, glibc x86_64 | `quay.io/pypa/manylinux_2_28_x86_64` | dated tag (`2026.11.27-1`) |
| `binaries`, glibc aarch64 | `quay.io/pypa/manylinux_2_28_aarch64` | dated tag (`2026.11.27-1`) |
| `binaries`, musl (both) | `rust` | `1-alpine` (was `1.100.0-alpine3.24`) |
| `wheels`, manylinux x86_64 / aarch64 | the two manylinux images above | same |
| `wheels`, musllinux x86_64 | `ghcr.io/rust-cross/rust-musl-cross` | `x86_64-musl` |
| `wheels`, musllinux aarch64 | `ghcr.io/rust-cross/rust-musl-cross` | `aarch64-musl` |

The `wheels` images are the ones `PyO3/maturin-action` picks by itself for
each row (its `DEFAULT_CONTAINERS` table at the pinned action commit), and
they are now passed as `container:`. The test checks that each row keeps the
action's choice. The smoke-test images (`ubuntu:20.04`, `debian:10`,
`ubuntu:24.04`, `alpine`, `python:3.12-alpine`) only run the finished
artifact, so they stay on tags.

The same job pins `maturin-version`. Unset, the action installs the newest
maturin that `jubarte-python/pyproject.toml` allows (`>=1.14,<2.0`). The
`sdist` job runs that same maturin (`pipx run --spec maturin==1.16.0`), and
the test fails on any maturin run in `release.yml` that names another version
or none.

`scripts/build_manylinux_binary.sh` checks `rustup-init` 1.28.2 against the
SHA-256 that `static.rust-lang.org/rustup/archive/1.28.2/<target>/rustup-init.sha256`
publishes.

## Bumping a pin

A bump is its own pull request, reviewed like code. It changes what every
later release is built with.

1. Resolve the tag to its digest. For a multi-arch image, take the index
   digest, the one shown at the top of the output:

   ```bash
   docker buildx imagetools inspect quay.io/pypa/manylinux_2_28_x86_64:2026.12.05-1
   ```

   The pypa images are one image per arch, so their digest is the manifest's.
   The quay.io tag list (`https://quay.io/repository/pypa/manylinux_2_28_x86_64?tab=tags`)
   shows the dated tags.
2. Replace the `@sha256:` (and the dated tag) in every place the image appears
   in `release.yml`: the `binaries` step and the `wheels` matrix row both name
   the manylinux images.
3. Run `uv run --no-project --python 3.12 --with pyyaml python scripts/test_release_workflow.py`.
4. Say in the pull request what changed in the image (the pypa and rust-cross
   release notes). A digest from a fork or a mirror is not a bump.

To bump maturin, change `maturin-version` to the new `vX.Y.Z` tag of
`PyO3/maturin`, the `sdist` job's `maturin==X.Y.Z`, and every
`maturin==X.Y.Z` in `scripts/release.sh` (its `uvx --from` and
`uv run --with` commands, the local publish path). All of them name one
version, inside the `pyproject.toml` range. The test in step 3 checks that
they agree.

## What is still fetched unpinned

Inside the wheel containers, maturin-action itself runs these steps. The
action is pinned by commit, but the steps download from the network with no
checksum:

- rustup: `curl https://sh.rustup.rs | sh` on the manylinux images, which ship
  no Rust. The rust-musl-cross images ship rustup and install `stable` with it.
- the maturin binary from `github.com/PyO3/maturin/releases`, now one fixed
  version;
- `uv` (`curl https://astral.sh/uv/install.sh | sh`) when the image lacks it,
  and `uv tool install patchelf` when the image has no `patchelf`;
- `pip install --user cffi`.

All of these go over HTTPS from the projects' own hosts. Closing them means
replacing maturin-action with a script like `scripts/build_manylinux_binary.sh`
that checksums each download. That is out of scope for #2559.

The `sdist` job also runs `pipx run uv build jubarte-python/compat`: `uv` is
the newest release, and it fetches the compat package's build backend from
PyPI at the newest version its `pyproject.toml` allows (`uv_build>=0.9,<0.14`).
