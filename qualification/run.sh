#!/usr/bin/env bash
# Keep the old implementation and its parser out of the library dependency graph.
set -euo pipefail
cd "$(dirname "$0")"
sha=9ebf3c3d336835adc4c13b026de904a9fc45effe
src=${TUI_LIPAN:-target/upstream}
mkdir -p target
if [[ ! -v TUI_LIPAN ]]; then
    git init --quiet "$src"
    if ! git -C "$src" cat-file -e "$sha^{commit}" 2>/dev/null; then
        git -C "$src" fetch --quiet --depth=1 https://github.com/tui-lipan/tui-lipan.git "$sha"
    fi
fi
git -C "$src" archive "$sha" crates/lipan-vt tests/fixtures/terminal-corpus | tar -xf - -C target
# Fail if the declared difference no longer applies exactly.
patch --quiet --fuzz=0 -d target -p1 < height-resize.patch
# Cargo needs distinct package identities even when comparing the baseline to itself.
manifest=target/crates/lipan-vt/Cargo.toml
sed 's/^name = "lipan-vt"$/name = "reference"/' "$manifest" > "$manifest.tmp"
mv "$manifest.tmp" "$manifest"
cargo run --locked --release -- "$@"
