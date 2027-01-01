#!/bin/sh
# Build the Windows zip on Linux, and a zip that tries it on a real computer. Publishes nothing.
# See docs/windows.md.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
say() { echo "release-windows: $*" >&2; }
stop() { say "$*"; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
target=x86_64-pc-windows-gnu
linux=x86_64-unknown-linux-musl
zip=matdesk-windows-x86_64.zip
test=matdesk-windows-test.zip
[ -z "$(git status --porcelain)" ] || stop "commit or put away the changes first"

# A version that is out keeps its program. Notes and the test may be newer.
program=$(git rev-parse --short HEAD)
if git rev-parse -q --verify "refs/tags/v$version" > /dev/null; then
    git diff --quiet "v$version" HEAD -- src library fonts examples Cargo.toml Cargo.lock \
        ':!examples/windows_check.rs' ||
        stop "$version is out and the program has changed since; set a new version"
    program=$(git rev-parse --short "v$version^{commit}")
fi

# Nothing goes out that has not passed every check at this commit.
[ "$(cat "${CARGO_TARGET_DIR:-target}/checked-commit" 2>/dev/null)" = "$(git rev-parse HEAD)" ] ||
    sh scripts/check.sh >&2 || stop "the checks failed"

# Paths of the building machine stay out of the program.
cargo=${CARGO_HOME:-$HOME/.cargo}
flags="-C strip=symbols --remap-path-prefix=$cargo=/cargo --remap-path-prefix=$root=/matdesk"
# No time of the build in the file, so that the same commit gives the same program.
RUSTFLAGS="$flags -C link-arg=-Wl,--no-insert-timestamp" \
    cargo build --release --locked --bin matdesk --example windows_check --target "$target"
RUSTFLAGS="$flags" \
    cargo build --release --locked --bin matdesk --example windows_check --target "$linux"
built=${CARGO_TARGET_DIR:-target}
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

# Only what every Windows 10 has.
x86_64-w64-mingw32-objdump -p "$built/$target/release/matdesk.exe" |
    sed -n 's/^.*DLL Name: //p' | tr 'A-Z' 'a-z' > "$work/libraries"
other=$(grep -vxE '(kernel32|msvcrt|ntdll|userenv|ws2_32|bcryptprimitives|api-ms-win-core-[a-z0-9-]+)\.dll' "$work/libraries" || true)
[ -z "$other" ] || stop "the program needs $other"

dir=$work/new/matdesk
mkdir -p "$dir/docs/research" "$dir/fonts"
install -m755 "$built/$target/release/matdesk.exe" "$dir/matdesk.exe"
cp LICENSE THIRD_PARTY.md "$dir/"
sed "s/^This is one program/Matdesk $version, commit $program. &/" docs/connect-windows.md > "$dir/CONNECT.md"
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
(cd "$work/new" && zip -qrX "$work/$zip" matdesk)

# The same program again, with something to open that tries it.
kit=$work/kit/matdesk-windows-test
mkdir -p "$kit"
unzip -q "$work/$zip" -d "$kit"
install -m755 "$built/$target/release/examples/windows_check.exe" "$kit/matdesk-check.exe"
"$built/$linux/release/examples/windows_check" --expect "$built/$linux/release/matdesk" > "$kit/expected.txt"
# Notepad needs the mark to see Arabic, and older ones the line ends.
{ printf '\357\273\277'; sed 's/$/\r/' docs/windows-test.txt; } > "$kit/READ ME FIRST.txt"
(cd "$work/kit" && zip -qrX "$work/$test" matdesk-windows-test)

wine=$(command -v wine64 || ls /usr/lib/wine/wine64 2>/dev/null || true)
if [ -n "$wine" ]; then
    mkdir "$work/try" "$work/wine"
    unzip -q "$work/$test" -d "$work/try"
    # Wine needs none of the variables of this shell, but one to write Arabic names here.
    env -i LANG=C.UTF-8 HOME="$work" PATH="$PATH" WINEPREFIX="$work/wine" WINEDEBUG=-all \
        "$wine" "$work/try/matdesk-windows-test/matdesk-check.exe" --no-questions </dev/null ||
        stop "the check found problems"
else
    say "no Wine here, so nothing was tried"
fi
out=${OUT:-$built/release-zip}
mkdir -p "$out"
mv -f "$work/$zip" "$work/$test" "$out/"
(cd "$out" && sha256sum "$zip" > "$zip.sha256" && sha256sum "$zip" "$test")
say "built $out/$zip and $out/$test"
