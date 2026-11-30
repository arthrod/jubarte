#!/bin/sh
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
# Both builds run sequentially. Preserve full before slim overwrites target/skill.
set -eu
target=${1:?Rust target triple}
exe=${2:?executable filename}
export CARGO_BUILD_JOBS=4
case "$target" in
  *-unknown-linux-musl)
    # Same native rust:alpine setup as build_musl_binary.sh.
    apk add --no-cache gcc musl-dev
    rustup target add "$target"
    env_target=$(printf '%s' "$target" | tr 'a-z-' 'A-Z_')
    export "CARGO_TARGET_${env_target}_RUSTFLAGS=-C target-feature=+crt-static"
    ;;
esac
mkdir -p .scratch/skill-binaries/full .scratch/skill-binaries/slim
cargo build --locked --profile skill --bin jubarte --target "$target" --features mcp
cp "target/$target/skill/$exe" ".scratch/skill-binaries/full/$exe"
cargo build --locked --profile skill --bin jubarte --target "$target" --no-default-features --features cli,mcp,fast-alloc
cp "target/$target/skill/$exe" ".scratch/skill-binaries/slim/$exe"
chmod a+rx ".scratch/skill-binaries/full/$exe" ".scratch/skill-binaries/slim/$exe"
