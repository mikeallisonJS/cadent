#!/bin/sh
# usage: build.sh <release-dir> <llama-dir> <out-dir> [version]   the version is rust/Cargo.toml's unless given
#   <release-dir>  cargo's release directory, holding cadent, cadent-speech and cadent-settings built with the
#                  preview's identity compiled in (identity.env beside this script; `. identity.env` before cargo)
#   <llama-dir>    llama.cpp's published Ubuntu Vulkan build, unpacked: llama-server, its libraries and its LICENSE
#   <out-dir>      where the directory of files, the tarball and the AppImage are written
# With APPIMAGETOOL and APPIMAGE_RUNTIME naming appimagetool and the type-2 runtime file, the AppImage is made too.
# It installs nothing, signs nothing and publishes nothing.
set -eu
REL=$1; LLAMA=$2; OUT=$3
H=$(cd "$(dirname "$0")" && pwd); RUST=$(cd "$H/../.." && pwd); REPO=$(cd "$RUST/.." && pwd)
# One number for the files' names and the About page: the crate's, unless one is given.
VERSION=${4:-$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$RUST/Cargo.toml" | head -1)}
. "$H/identity.env"
NAME=cadent-rs-$VERSION-x86_64; APP=$OUT/$NAME
for exe in cadent cadent-speech cadent-settings; do [ -x "$REL/$exe" ] || { echo "no $exe in $REL" >&2; exit 2; }; done
[ -x "$LLAMA/llama-server" ] || { echo "no llama-server in $LLAMA" >&2; exit 2; }
[ "$("$REL/cadent" desktop-entry x | sed -n 's/^Icon=//p')" = "$CADENT_APP_ID" ] || { echo "$REL/cadent was not built with identity.env" >&2; exit 2; }
rm -rf "$APP" "$OUT/AppDir"; mkdir -p "$APP/llama-server"
install -m755 "$REL/cadent" "$APP/cadent-rs"
install -m755 "$REL/cadent-speech" "$REL/cadent-settings" "$APP/"
# Of a llama.cpp release, only what llama-server loads: the server, the libraries it names, every CPU variant and the Vulkan backend.
cp -a "$LLAMA"/llama-server "$LLAMA"/libllama-server-impl.so* "$LLAMA"/libllama.so* "$LLAMA"/libllama-common.so* "$LLAMA"/libmtmd.so* \
  "$LLAMA"/libggml.so* "$LLAMA"/libggml-base.so* "$LLAMA"/libggml-vulkan.so* "$LLAMA"/libggml-cpu-*.so "$APP/llama-server/"
python3 "$RUST/packaging/notices.py" "$APP/licenses" --target x86_64-unknown-linux-gnu --llama-server "$LLAMA"
# Slint draws the windows under its royalty-free licence, which the About page meets; its three texts ship with it.
[ "$(find "$APP/licenses/crates" -path '*/slint-*/LICENSES/*' -type f | wc -l)" -ge 3 ] || { echo "slint's licence texts are not in the package" >&2; exit 1; }
# What a package installs system-wide. A tarball or an AppImage that is simply run writes its own on first run instead.
mkdir -p "$APP/share/applications"
"$APP/cadent-rs" desktop-entry /opt/cadent-rs/cadent-rs > "$APP/share/applications/$CADENT_APP_ID.desktop"
for size in 48 128 256; do
  install -Dm644 "$REPO/packaging/icons/png/cadent-$size.png" "$APP/share/icons/hicolor/${size}x${size}/apps/$CADENT_APP_ID.png"
done
tar -C "$OUT" --sort=name --owner=0 --group=0 --numeric-owner -I 'zstd -19 -T4' -cf "$OUT/$NAME.tar.zst" "$NAME"
if [ -n "${APPIMAGETOOL:-}" ] && [ -n "${APPIMAGE_RUNTIME:-}" ]; then
  D=$OUT/AppDir; mkdir -p "$D"
  cp -a "$APP" "$D/app"; rm -rf "$D/app/share"
  ln -s app/cadent-rs "$D/AppRun"
  "$APP/cadent-rs" desktop-entry cadent-rs > "$D/$CADENT_APP_ID.desktop"
  cp "$REPO/packaging/icons/png/cadent-256.png" "$D/$CADENT_APP_ID.png"; ln -s "$CADENT_APP_ID.png" "$D/.DirIcon"
  ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream --runtime-file "$APPIMAGE_RUNTIME" --comp zstd \
    "$D" "$OUT/Cadent_Rust-$VERSION-x86_64.AppImage"
fi
echo '-- what each executable needs to start'
"$H/needs.sh" "$APP"
echo '-- the directory of files'
part() { printf '%-38s %4s files %7.1f MiB\n' "$1" "$(find $2 -type f | wc -l)" "$(find $2 -type f -printf '%s\n' | awk '{s+=$1} END{print s/1048576}')"; }
part 'resident process (cadent-rs)' "$APP/cadent-rs"
part 'speech worker (cadent-speech)' "$APP/cadent-speech"
part 'windows (cadent-settings)' "$APP/cadent-settings"
part 'llama-server' "$APP/llama-server"
part 'licences' "$APP/licenses"
part 'launcher entry and icons' "$APP/share"
part 'all of it' "$APP"
echo '-- what was made'
ls -l "$OUT"/*.tar.zst "$OUT"/*.AppImage 2>/dev/null | awk '{printf "%8.1f MiB  %s\n", $5/1048576, $9}'
