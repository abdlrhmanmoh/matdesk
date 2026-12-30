#!/bin/sh
# Build a standalone Linux folder, tarball and optional AppImage.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
arch=$(uname -m)
out=${OUT:-$root/target/package}
name=matdesk-$version-linux-$arch
stage=$out/$name
dir=$stage
appimage=$out/matdesk-$version-$arch.AppImage

cargo build --manifest-path "$root/Cargo.toml" --release --bin matdesk
rm -rf "$stage" "$appimage"
mkdir -p "$dir/usr/bin" "$dir/usr/share/applications" \
    "$dir/usr/share/icons/hicolor/scalable/apps" \
    "$dir/usr/share/icons/hicolor/256x256/apps" "$dir/usr/share/matdesk"

install -m755 "$root/target/release/matdesk" "$dir/usr/bin/matdesk"
ln -s usr/bin/matdesk "$dir/matdesk"
install -m644 "$root/docs/images/matdesk.png" "$dir/matdesk.png"
ln -s matdesk.png "$dir/.DirIcon"
install -m644 "$root/docs/images/matdesk.svg" \
    "$dir/usr/share/icons/hicolor/scalable/apps/matdesk.svg"
install -m644 "$root/docs/images/matdesk.png" \
    "$dir/usr/share/icons/hicolor/256x256/apps/matdesk.png"

cat > "$dir/matdesk.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Matdesk
Comment=Write a material as text. Bake it into seamless PBR maps.
Exec=matdesk
Icon=matdesk
Terminal=true
Categories=Graphics;3DGraphics;
EOF
install -m644 "$dir/matdesk.desktop" "$dir/usr/share/applications/matdesk.desktop"

cat > "$dir/AppRun" <<'EOF'
#!/bin/sh
exec "$APPDIR/usr/bin/matdesk" "$@"
EOF
chmod 755 "$dir/AppRun"

cp -R "$root/examples" "$dir/usr/share/matdesk/examples"
find "$dir/usr/share/matdesk/examples" -type f ! -name '*.matdesk' -delete
cp -R "$root/library" "$dir/usr/share/matdesk/library"
ln -s usr/share/matdesk/examples "$dir/examples"
ln -s usr/share/matdesk/library "$dir/library"
mkdir -p "$dir/usr/share/matdesk/docs"
cp "$root"/docs/*.md "$dir/usr/share/matdesk/docs/"
cp "$root/README.md" "$root/LICENSE" "$root/THIRD_PARTY.md" "$dir/usr/share/matdesk/"

tar -C "$out" -czf "$out/$name.tar.gz" "$name"

tool=${APPIMAGETOOL:-$(command -v appimagetool || true)}
if [ -n "$tool" ]; then
    ARCH="$arch" "$tool" "$dir" "$appimage"
else
    echo "appimagetool not found; skipped $appimage (set APPIMAGETOOL or add appimagetool to PATH)" >&2
fi
echo "$stage"
echo "$out/$name.tar.gz"
