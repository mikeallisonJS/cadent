#!/bin/sh
# usage: cross-check.sh   type-check and lint the Linux and Windows code from a Mac
# Nothing is linked: the engine's build script is pointed at an empty install
# prefix, and a stand-in pkg-config answers for ALSA.
# The downloader's TLS library and the bundled SQLite compile C for the target,
# so this also needs a C cross-compiler for each.
S=${CADENT_SCRATCH:-$HOME/bench-agentx}
mkdir -p $S/stub-engine/lib $S/stub-bin
echo '{"shared": false, "libraries": [], "system_libs": []}' > $S/stub-engine/lib/transcribe-link.json
printf '#!/bin/sh\ncase "$*" in *--version*) echo 0.29.2;; *--modversion*) echo 1.2.12;; *--variable*) echo;; *) echo "-lasound";; esac\n' > $S/stub-bin/pkg-config
chmod +x $S/stub-bin/pkg-config
cd "$(dirname "$0")/../.."
for target in x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
  rustup target add $target >/dev/null 2>&1
  echo "== $target"
  TRANSCRIBE_DIR=$S/stub-engine PKG_CONFIG_ALLOW_CROSS=1 PATH=$S/stub-bin:$PATH CARGO_TARGET_DIR=$S/target-cross \
    cargo clippy --target $target --all-targets -- -D warnings 2>&1 | tail -3
done
