#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
# SPDX-License-Identifier: Apache-2.0
#
# build-npm.sh [--only TARGET]... [--no-opt]
#
# Rebuild every wasm-pack target and assemble the publishable npm package
# under npm/. Build from a CLEAN tree (the engine commit is stamped into the
# package). release.yml publishes it; npm refuses an incomplete one
# (npm/prepublish-check.mjs).
#
# The built files (npm/<target>/jubarte_wasm*, npm/ENGINE_COMMIT.txt) are not
# tracked: CI builds them for its tests and at the release tag for npm.
# npm/package.json (version, exports) and npm/README.md are tracked and
# hand-maintained; this script only writes the built files and the stamp.
#
# --only TARGET (node, web, node-slim, web-slim, node-redlines, web-redlines,
# node-pdf, web-pdf; repeatable) builds those targets alone, for a test or a
# docs run that needs one. Such a package is incomplete, so the stamp is
# removed: check_engine_commit.sh will not vouch for it, and npm refuses to
# publish it (npm/prepublish-check.mjs).
#
# --no-opt skips wasm-opt (the -O3 pass in Cargo.toml), for CI's tests only:
# on a shared runner that pass takes 4 to 20 minutes a target, over an hour
# for the eight, and the job hit its timeout. The output behaves the same,
# larger and slower. The release builds without it.
set -euo pipefail
cd "$(dirname "$0")"

ALL_TARGETS=(node web node-slim web-slim node-redlines web-redlines node-pdf web-pdf)
ONLY=()
WASM_OPT=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --only)
      [[ $# -ge 2 ]] || { echo "usage: $0 [--only TARGET]... [--no-opt]" >&2; exit 2; }
      known=0
      for t in "${ALL_TARGETS[@]}"; do
        [[ "$t" != "$2" ]] || known=1
      done
      [[ "$known" = 1 ]] || { echo "ERROR: unknown target '$2' (one of: ${ALL_TARGETS[*]})" >&2; exit 2; }
      ONLY+=("$2")
      shift 2
      ;;
    --no-opt) WASM_OPT=(--no-opt); shift ;;
    *) echo "usage: $0 [--only TARGET]... [--no-opt]" >&2; exit 2 ;;
  esac
done
if [[ ${#ONLY[@]} -gt 0 ]]; then
  TARGETS=("${ONLY[@]}")
  PARTIAL=1
else
  TARGETS=("${ALL_TARGETS[@]}")
  PARTIAL=0
fi

# `git diff --quiet HEAD` does not see untracked files, so an untracked source
# file or `include_bytes!` asset could change the package while ENGINE_COMMIT.txt
# records a commit the artifacts cannot be rebuilt from.
if [[ "$PARTIAL" = 1 ]]; then
  : # no stamp is written, so a dirty tree makes no false claim
elif [[ -n "$(git status --porcelain --untracked-files=all -- . ..)" ]]; then
  if [[ "${ALLOW_DIRTY:-0}" = "1" ]]; then
    echo "WARNING: working tree is dirty — the ENGINE_COMMIT.txt stamp will lie (ALLOW_DIRTY=1)." >&2
  else
    echo "ERROR: working tree is dirty — the ENGINE_COMMIT.txt stamp would lie and the" >&2
    echo "       published artifacts could not be reproduced from the recorded commit." >&2
    echo "       Commit first, or rerun with ALLOW_DIRTY=1 to override deliberately." >&2
    exit 1
  fi
fi

# Bare invocations only: RUSTFLAGS must come from .cargo/config.toml (see README).
# A RUSTFLAGS in the environment would replace that recipe, and the remap below.
if [[ -n "${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
  echo "ERROR: RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS is set; it would replace the" >&2
  echo "       .cargo/config.toml recipe. Unset it and rerun." >&2
  exit 1
fi

# The font files the pack manifest names and the pack does not have, one per
# line. The pack (jubarte-fonts) is the folder the npm package loads its
# fonts from; the files are a build output and are not in git.
font_pack_missing() {
  python3 - "jubarte-fonts" <<'PY'
import json
import os
import sys

pack = sys.argv[1]
with open(os.path.join(pack, "manifest.json"), encoding="utf-8") as handle:
    manifest = json.load(handle)
missing = []
for entry in manifest.get("fonts", []):
    # Several families can stand for one file: name it once.
    if entry["file"] in missing:
        continue
    if not os.path.isfile(os.path.join(pack, entry["file"])):
        missing.append(entry["file"])
for name in missing:
    print(name)
PY
}

# The font pack must be whole before the npm package is assembled: the
# package loads the pack, and a manifest whose font files are missing is an
# incomplete package. The font files are a build output (they are not in
# git): build_fonts.py makes them from the pinned google/fonts sources the
# pack lock names. A build that fails is fatal, not a warning.
ensure_font_pack() {
  local missing
  missing=$(font_pack_missing)
  if [[ -z "$missing" ]]; then
    return 0
  fi
  echo "jubarte-fonts: building the font files the manifest names and the pack lacks:"
  echo "$missing" | sed 's/^/  /'
  if ! command -v uv >/dev/null 2>&1; then
    echo "ERROR: uv is not on PATH, and the font pack must be built before the npm" >&2
    echo "       package is packed (its font files are a build output, not in git)." >&2
    echo "       Install uv (https://docs.astral.sh/uv/), or build the pack by hand:" >&2
    echo "         uv run --no-build --script jubarte-fonts/build_fonts.py" >&2
    exit 1
  fi
  # --no-build: the dependencies install from wheels only, so no package
  # setup script runs while the pack is built.
  if ! uv run --no-build --script "jubarte-fonts/build_fonts.py"; then
    echo "ERROR: the font pack could not be built (the command above failed)." >&2
    echo "       The npm package would ship a manifest whose fonts are missing." >&2
    exit 1
  fi
  local still
  still=$(font_pack_missing)
  if [[ -n "$still" ]]; then
    echo "ERROR: the font pack was built, but these files are still missing:" >&2
    echo "$still" | sed 's/^/  /' >&2
    exit 1
  fi
}
ensure_font_pack

# Every panic location keeps its source path: the engine crate's (a path
# dependency outside this workspace), each registry crate's and the
# toolchain's. Remap the home directory and this checkout away so the package
# names neither (#1480). The target's own variable merges with the config
# file's rustflags instead of replacing them; rustc applies the last prefix
# that matches, so the checkout, inside the home, comes after it.
repo_logical=$(cd .. && pwd -L)
repo_physical=$(cd .. && pwd -P)
case "$HOME$repo_logical$repo_physical" in
  *[[:space:]]*)
    echo "ERROR: whitespace in \$HOME or the checkout path; cargo splits the rustflags list on it." >&2
    exit 1
    ;;
esac
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="--remap-path-prefix=$HOME=~ --remap-path-prefix=$repo_logical=jubarte-redlines --remap-path-prefix=$repo_physical=jubarte-redlines"

# The font pack (jubarte-wasm/jubarte-fonts) is an optional dependency of the
# npm package: the built JavaScript loads it when it is installed. Only the
# builds with the renderer can register a font, so only they get the loader
# (the full build and the pdf one, in each kind). The slim and redlines
# builds have no renderer, and their JavaScript must not change.
apply_jubarte_fonts() {
  local target=$1
  case "$target" in
    node|node-pdf)
      cat npm/jubarte-fonts-node.js >> "npm/$target/jubarte_wasm.js"
      ;;
    web|web-pdf)
      # The web build's default export is the wasm-bindgen init: the wrapper
      # takes it and hands back an init that loads the pack. The built file
      # keeps its own exports; only the default one is wrapped.
      python3 -c '
import re
import sys

built, template = sys.argv[1], sys.argv[2]
with open(built, encoding="utf-8") as handle:
    javascript = handle.read()
# wasm-bindgen exports the init as "export { initSync, __wbg_init as default };",
# and older builds as a plain "export default init;". Wrap whichever the
# build carries.
default, keep = None, []
match = re.search(r"^export \{([^}]*)\};$", javascript, re.M)
if match is not None:
    for name in match.group(1).split(","):
        name = name.strip()
        if not name:
            continue
        if name.endswith(" as default"):
            default = name.split(" as ")[0].strip()
        else:
            keep.append(name)
    if default is None:
        match = None
if match is not None:
    rest = ("export { " + ", ".join(keep) + " };\n") if keep else ""
    javascript = javascript[: match.start()] + rest + "export default __jubarteFontPackInit(" + default + ");" + javascript[match.end():]
else:
    match = re.search(r"^export default ([A-Za-z_$][\w$]*);?$", javascript, re.M)
    if match is None:
        sys.exit("jubarte-fonts: " + built + " has no default export to wrap")
    javascript = javascript[: match.start()] + "export default __jubarteFontPackInit(" + match.group(1) + ");" + javascript[match.end():]
with open(template, encoding="utf-8") as handle:
    javascript = javascript.rstrip("\n") + "\n" + handle.read()
with open(built, "w", encoding="utf-8") as handle:
    handle.write(javascript)
' "npm/$target/jubarte_wasm.js" npm/jubarte-fonts-web.js
      # The wrapped init takes the font pack's options: say so in the typings.
      python3 ../scripts/patch_web_init_types.py "npm/$target/jubarte_wasm.d.ts"
      ;;
  esac
}

# The wasm-pack arguments of each target. `node` and `web` are the full
# builds (default features: every layer and the PDF renderer). `slim` is
# every layer except the renderer, fonts included (plan T5.1). `redlines` is
# compare, accept, reject and list revisions, with no doc, edit or render
# layer (plan T5.2). `pdf` is the bare `pdf` feature, which Cargo.toml
# defines as the renderer plus the render side of whichever layers are on;
# with no other layer on, that is the renderer and its fonts alone
# (docxToPdf, pdfPageCount, renderPdf). npm serves it as both
# `jubarte-wasm/pdf` and `jubarte-wasm/convert`.
build_target() {
  local target=$1 out kind features=()
  case "$target" in
    node) out=pkg ;;
    web) out=pkg-web ;;
    node-*) out=pkg-${target#node-} ;;
    web-*) out=pkg-web-${target#web-} ;;
  esac
  case "$target" in node*) kind=nodejs ;; *) kind=web ;; esac
  case "$target" in
    *-slim) features=(-- --no-default-features --features "slim,console-panic") ;;
    *-redlines) features=(-- --no-default-features --features "redlines,console-panic") ;;
    *-pdf) features=(-- --no-default-features --features "pdf,console-panic") ;;
  esac
  wasm-pack build --target "$kind" --release ${WASM_OPT[@]+"${WASM_OPT[@]}"} --out-dir "$out" \
    ${features[@]+"${features[@]}"}
  # Each npm/ directory's own package.json ({"type": ...}) is tracked.
  mkdir -p "npm/$target"
  for f in jubarte_wasm.js jubarte_wasm.d.ts jubarte_wasm_bg.wasm jubarte_wasm_bg.wasm.d.ts; do
    cp "$out/$f" "npm/$target/"
  done
  apply_jubarte_fonts "$target"
}
for target in "${TARGETS[@]}"; do
  build_target "$target"
done
cp ../LICENSE npm/LICENSE
cp ../NOTICE npm/NOTICE
# npm/THIRD_PARTY_NOTICES.md is tracked: scripts/sync_license_files.py writes
# it with the engine's notices and the licence texts of the fonts the full
# and pdf builds embed.
python3 ../scripts/check_npm_paths.py npm
if [[ "$PARTIAL" = 1 ]]; then
  rm -f npm/ENGINE_COMMIT.txt
  echo "built ${TARGETS[*]} into npm/ (incomplete package: no engine stamp)"
  exit 0
fi
git rev-parse HEAD > npm/ENGINE_COMMIT.txt

echo "assembled npm/ at engine $(cat npm/ENGINE_COMMIT.txt)"
