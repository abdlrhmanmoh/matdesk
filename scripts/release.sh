#!/bin/sh
# Build and check the Linux zip of a release; with --publish NOTES.md also put it on GitHub.
# See docs/releasing.md.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
notes=
case "${1:-}" in
    "") ;;
    --publish) notes=${2:?"usage: release.sh [--publish NOTES.md]"}; [ -s "$notes" ] ;;
    *) echo "usage: release.sh [--publish NOTES.md]" >&2; exit 2 ;;
esac
say() { echo "release: $*" >&2; }
stop() { say "$*"; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
tag=v$version
target=x86_64-unknown-linux-musl
zip=matdesk-linux-x86_64.zip
commit=$(git rev-parse HEAD)
[ -z "$(git status --porcelain)" ] || stop "commit or put away the changes first"

if [ -n "$notes" ]; then
    # From https://github.com/OWNER/NAME.git or git@github.com:OWNER/NAME.git
    repo=${REPO:-$(git remote get-url origin | sed 's/\.git$//; s#/*$##; s#.*[:/]\([^/]*/[^/]*\)$#\1#')}
    [ "$(gh api "repos/$repo/commits/main" --jq .sha)" = "$commit" ] ||
        stop "this is not main on GitHub"
    if gh api "repos/$repo/git/ref/tags/$tag" >/dev/null 2>&1; then
        stop "$tag is already out; set a new version in Cargo.toml"
    fi
fi

# Nothing goes out that has not passed every check at this commit.
[ "$(cat "${CARGO_TARGET_DIR:-target}/checked-commit" 2>/dev/null)" = "$commit" ] ||
    sh scripts/check.sh >&2 || stop "the checks failed"

# Paths of the building machine stay out of the program.
cargo=${CARGO_HOME:-$HOME/.cargo}
RUSTFLAGS="-C strip=symbols --remap-path-prefix=$cargo=/cargo --remap-path-prefix=$root=/matdesk" \
    cargo build --release --locked --bin matdesk --target "$target"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir=$work/new/matdesk
mkdir -p "$dir/docs/research" "$dir/fonts"
install -m755 "${CARGO_TARGET_DIR:-target}/$target/release/matdesk" "$dir/matdesk"
cp LICENSE THIRD_PARTY.md "$dir/"
sed "s/^This is one program/Matdesk $version, commit $(git rev-parse --short HEAD). &/" docs/connect.md > "$dir/CONNECT.md"
# Licenses of everything that is compiled in.
cp docs/png-notices.md docs/libm-notices.md "$dir/docs/"
cp docs/research/MaterialMaker-MIT.md "$dir/docs/research/"
cp fonts/README.md fonts/*OFL.txt "$dir/fonts/"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$dir/docs/rust-library-notices.html"
# Graphs and the drawings and models they read, without their rendered maps.
git ls-files examples | grep -E '\.(matdesk|svg|glb)$' | while IFS= read -r file; do
    mkdir -p "$dir/$(dirname "$file")"
    cp "$file" "$dir/$file"
done
out=${OUT:-${CARGO_TARGET_DIR:-target}/release-zip}
mkdir -p "$out"
rm -f "$out/$zip"
out=$(CDPATH= cd -- "$out" && pwd)
(cd "$work/new" && zip -qrX "$out/$zip" matdesk)

# Try a zip as someone who has only that.
try() {
    rm -rf "$work/try"
    mkdir -p "$work/try/materials"
    unzip -q "$1" -d "$work/try"
    program=$work/try/matdesk/matdesk
    [ "$("$program" --version)" = "matdesk $version" ] || stop "the zip has another version"
    "$program" "$work/try/matdesk/examples/marked_crate.matdesk" --pbr 128 128 "$work/try/maps" >/dev/null
    [ -s "$work/try/maps/base_color.png" ] || stop "the program in the zip makes no maps"
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"release","version":"1"}}}' \
        '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
        '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' |
        "$program" --mcp "$work/try/materials" > "$work/try/answer"
    for tool in find_nodes write_graph look export_maps; do
        grep -q "\"$tool\"" "$work/try/answer" || stop "the agent server does not offer $tool"
    done
}
try "$out/$zip"
# The installer compares the zip with this and runs here on what was just built.
(cd "$out" && sha256sum "$zip" > "$zip.sha256")
mkdir "$work/home"
HOME=$work/home MATDESK_DIR= MATDESK_FROM=file://$out sh scripts/install.sh > "$work/installed" ||
    stop "the installer fails on this zip"
[ "$("$work/home/apps/matdesk/matdesk" --version)" = "matdesk $version" ] || stop "the installer put another version"
say "built and tried $out/$zip"
[ -n "$notes" ] || exit 0

# A draft is seen by nobody else until the last line publishes it.
id=$(gh api "repos/$repo/releases" -f tag_name="$tag" -f target_commitish="$commit" \
    -f name="Matdesk $version" -F body=@"$notes" -F draft=true --jq .id)
say "draft $id; if anything below fails, delete it before trying again"
for file in "$zip" "$zip.sha256"; do
    asset=$(gh api "https://uploads.github.com/repos/$repo/releases/$id/assets?name=$file" \
        -H 'Content-Type: application/octet-stream' --input "$out/$file" --jq .id)
    gh api "repos/$repo/releases/assets/$asset" -H 'Accept: application/octet-stream' > "$work/back"
    cmp "$out/$file" "$work/back" || stop "the uploaded $file is not the one that was built"
done
gh api -X PATCH "repos/$repo/releases/$id" -F draft=false --jq .html_url
