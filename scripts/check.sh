#!/bin/sh
# Everything that has to hold before a change goes into main or a version goes out. Runs on
# this computer alone. See docs/releasing.md.
set -u
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root" || exit 1
built=${CARGO_TARGET_DIR:-target}
windows=x86_64-pc-windows-gnu
linux=x86_64-unknown-linux-musl
work=$(mktemp -d) || exit 1
trap 'rm -rf "${work:?}"' EXIT
commit=$(git rev-parse HEAD)
clean=$(git status --porcelain)
failed=
skipped=

# One step fails without hiding what the next ones would say.
step() {
    name=$1
    shift
    start=$(date +%s)
    if "$@" > "$work/log" 2>&1; then
        echo "ok      $name ($(($(date +%s) - start)) s)"
    else
        failed="$failed
  $name"
        echo "FAILED  $name"
        grep -E '^(error|warning|test .*FAILED|failures:|thread .*panicked|---- )' -A 6 "$work/log" | tail -n 80
        tail -n 15 "$work/log"
    fi
}
skip() {
    skipped="$skipped
  $1"
    echo "skipped $1"
}

step "format" cargo fmt --check
step "clippy" cargo clippy --profile checked --all-targets --locked -- -D warnings
# As fast as the released program, but a number that leaves its range stops it.
step "tests" cargo test --profile checked --all-targets --no-fail-fast --locked
step "examples in the documentation" cargo test --profile checked --doc --locked
# The same results without the instructions that only newer processors have.
step "tests for older processors" env MATDESK_PLAIN=1 \
    cargo test --profile checked --lib --test frozen --test grouping --no-fail-fast --locked

# Paths of the building machine stay out of the program; the release scripts build the same.
cargo=${CARGO_HOME:-$HOME/.cargo}
flags="-C strip=symbols --remap-path-prefix=$cargo=/cargo --remap-path-prefix=$root=/matdesk"
target() { rustup target list --installed 2>/dev/null | grep -qx "$1"; }
build() {
    RUSTFLAGS="$flags $2" cargo build --release --locked --bin matdesk --example windows_check --target "$1"
}
# The maps of nine materials as each program makes them.
maps() { "$1/release/examples/windows_check" --expect "$1/release/matdesk"; }
use() {
    folder=$work/use
    mkdir "$folder" "$folder/materials" &&
        "$1" examples/marked_crate.matdesk --pbr 128 128 "$folder/maps" &&
        [ -s "$folder/maps/base_color.png" ] &&
        printf '%s\n' \
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}' \
            '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
            '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"write_graph","arguments":{"path":"a.matdesk","source":"graph A()\nout height = noise(7,4)"}}}' |
        "$1" --mcp "$folder/materials" > "$folder/answer" &&
        grep -q 'Saved a.matdesk' "$folder/answer" && [ -s "$folder/materials/a.matdesk" ]
}
same() { maps "$1" > "$work/maps" && diff "$work/linux" "$work/maps"; }

if target $linux; then
    step "Linux program" build $linux ""
    step "Linux program in use" use "$built/$linux/release/matdesk"
    maps "$built/$linux" > "$work/linux" 2>/dev/null
    step "ordinary Linux build" cargo build --release --locked --bin matdesk --example windows_check
    step "same maps from it" same "$built"
    step "same maps with one thread" env MATDESK_PLAIN=1 sh -c '
        for file in weathered_steel marble/slab models/crate; do
            "$1" examples/$file.matdesk --pbr 200 200 "$2/one" --threads 1 --bits 16 &&
                env -u MATDESK_PLAIN "$1" examples/$file.matdesk --pbr 200 200 "$2/many" --threads 16 --bits 16 &&
                diff -r "$2/one" "$2/many" && rm -r "$2/one" "$2/many" || exit 1
        done' check "$built/$linux/release/matdesk" "$work"
else
    skip "Linux program: rustup target add $linux"
fi
if target $windows && command -v x86_64-w64-mingw32-gcc >/dev/null; then
    step "Windows program" build $windows "-C link-arg=-Wl,--no-insert-timestamp"
    wine=$(command -v wine64 || ls /usr/lib/wine/wine64 2>/dev/null || command -v wine || true)
    if [ -n "$wine" ] && [ -s "$work/linux" ]; then
        # Windows ends its lines another way.
        try() {
            mkdir "$work/wine"
            env -i LANG=C.UTF-8 HOME="$work" PATH="$PATH" WINEPREFIX="$work/wine" WINEDEBUG=-all \
                "$wine" "$built/$windows/release/examples/windows_check.exe" \
                --expect "$built/$windows/release/matdesk.exe" < /dev/null | tr -d '\r' > "$work/maps"
            diff "$work/linux" "$work/maps"
        }
        step "same maps from the Windows program" try
    else
        skip "same maps from the Windows program: needs Wine"
    fi
else
    skip "Windows program: rustup target add $windows, and mingw-w64"
fi

[ -z "$skipped" ] || echo "Not checked here:$skipped"
if [ -n "$failed" ]; then
    echo "Failed:$failed"
    exit 1
fi
# The release scripts ask for this. A changed checkout is no commit.
[ -n "$clean" ] || [ "$(git rev-parse HEAD)" != "$commit" ] || echo "$commit" > "$built/checked-commit"
echo "All checks passed."
