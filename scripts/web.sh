#!/bin/sh
# Build the web pages of web/ into a folder: sh scripts/web.sh [FOLDER], target/web by default.
# Two sites come out, each complete by itself: FOLDER/live and FOLDER/try. See web/README.md.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
out=${1:-$root/target/web}
built=$root/target/web-engine
cargo=${CARGO_HOME:-$HOME/.cargo}
paths="--remap-path-prefix=$cargo=/cargo --remap-path-prefix=$root=/matdesk"
command -v node >/dev/null || { echo "needs Node.js"; exit 1; }
for kind in wasm32-wasip1 wasm32-wasip1-threads; do
    rustup target list --installed | grep -qx $kind || { echo "needs: rustup target add $kind"; exit 1; }
done
engine() {
    RUSTFLAGS="$paths $2" CARGO_TARGET_DIR="$built/$1" \
        cargo build --release --locked --quiet --target "$3" --manifest-path "$root/web/engine/Cargo.toml"
}
engine wide "-C target-feature=+simd128" wasm32-wasip1 &
wide=$!
engine plain "" wasm32-wasip1 &
plain=$!
cargo build --release --locked --quiet --manifest-path "$root/Cargo.toml" --bin matdesk
wait $wide
wait $plain
engine wide "-C target-feature=+simd128" wasm32-wasip1-threads
node "$root/web/build.mjs" "$root" "$out" "$built"
node "$root/web/check.mjs" "$root" "$out"
