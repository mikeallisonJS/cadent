#!/bin/sh
# usage: build_app.sh <release-dir> <llama-dir> <out-dir> [version]   the version is rust/Cargo.toml's unless given
# Lays out "Cadent Rust.app" from binaries that are already built, and signs it ad hoc. It builds nothing, downloads nothing,
# installs nothing and looks for no signing identity. The licence texts are the shared packaging/notices.py's, which
# needs cargo on the PATH and fails the build when a linked crate has no text.
#   <release-dir>  cargo's release directory, holding cadent, cadent-speech and cadent-settings
#   <llama-dir>    llama.cpp's published macOS build, unpacked: llama-server, its libraries and its LICENSE
# The bundle has an identifier, a name and a data folder of its own, so it can sit beside an installed Cadent:
#   com.mikeallisonjs.cadent-rs, "Cadent Rust", ~/Library/Application Support/Cadent Rust
set -e
REL=$1; LLAMA=$2; OUT=$3
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$HERE/../../.." && pwd)
# One number for the bundle, the disk image's name and the About page: the crate's, unless one is given.
VERSION=${4:-$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$REPO/rust/Cargo.toml" | head -1)}
[ -x "$REL/cadent" ] && [ -x "$REL/cadent-speech" ] && [ -x "$REL/cadent-settings" ] || { echo "no built binaries in $REL" >&2; exit 2; }
[ -x "$LLAMA/llama-server" ] || { echo "no llama-server in $LLAMA" >&2; exit 2; }
APP="$OUT/Cadent Rust.app"; C="$APP/Contents"
mkdir -p "$OUT"
[ ! -e "$APP" ] || mv "$APP" "$OUT/previous-$(date +%s).app"
mkdir -p "$C/MacOS/llama-server" "$C/Resources/licenses"
cp "$REL/cadent" "$REL/cadent-speech" "$REL/cadent-settings" "$C/MacOS/"
cp "$LLAMA/llama-server" "$C/MacOS/llama-server/"
for lib in $(otool -L "$LLAMA/llama-server" | awk '/@rpath/{print $1}' | sed 's|@rpath/||'); do
  cp -L "$LLAMA/$lib" "$C/MacOS/llama-server/$lib"
done
cp "$REPO/packaging/icons/cadent.icns" "$C/Resources/cadent.icns"
python3 "$REPO/rust/packaging/notices.py" "$C/Resources/licenses" --target aarch64-apple-darwin \
  --cargo-arg=--no-default-features --cargo-arg=--features=cadent/metal --llama-server "$LLAMA" > "$OUT/notices.log" 2>&1 \
  || { tail -5 "$OUT/notices.log" >&2; echo "the licence texts could not be gathered; no bundle was made" >&2; mv "$APP" "$OUT/failed-$(date +%s).app"; exit 1; }
tail -2 "$OUT/notices.log"
MINOS=$(for code in "$C"/MacOS/cadent* "$C"/MacOS/llama-server/*; do otool -l "$code" | awk '/minos/{print $2}'; done | sort -t. -k1,1n -k2,2n | tail -1)
sed "s/@VERSION@/$VERSION/g; s/@MINOS@/$MINOS/g" "$HERE/Info.plist" > "$C/Info.plist"
echo "the highest minimum macOS among its binaries: $MINOS"
plutil -lint "$C/Info.plist" >/dev/null
for code in "$C"/MacOS/llama-server/*.dylib "$C/MacOS/llama-server/llama-server" "$C/MacOS/cadent-speech" "$C/MacOS/cadent-settings"; do
  codesign --force --sign - "$code" 2>/dev/null
done
codesign --force --sign - "$APP" 2>/dev/null
codesign --verify --deep --strict "$APP" && echo "signed ad hoc: $APP"
du -sk "$C/MacOS/cadent" "$C/MacOS/cadent-speech" "$C/MacOS/cadent-settings" "$C/MacOS/llama-server" "$C/Resources" "$APP" | awk '{printf "%8.1f MiB  %s\n", $1/1024, $2 " " $3 " " $4}'
