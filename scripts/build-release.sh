#!/usr/bin/env bash
# Build without disclosing checkout, toolchain or registry paths.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd -P)
sysroot=$(rustc --print sysroot)
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$root=/src"$'\x1f'"--remap-path-prefix=$sysroot=/rust"$'\x1f'"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"$'\x1f'"--remap-path-prefix=$HOME=/build"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build"
unset DECYRA_UNIT_COMMIT
target=${CARGO_TARGET_DIR:-target}
bin="$target/release/decyra-unit"
if [[ $(uname -s) == Darwin ]]; then
  # Use the platform linker tools so paths in Mach-O debug symbols are removed.
  cargo rustc --release --locked -p decyra-unit --bin decyra-unit -- -C strip=none
  tmp=$(mktemp -d "$target/release/stage.XXXXXXXX")
  trap 'rm -f "$tmp/decyra-unit"; rmdir "$tmp"' EXIT
  strip -S -x -o "$tmp/decyra-unit" "$bin"
  codesign --force --sign - "$tmp/decyra-unit"
  codesign --verify "$tmp/decyra-unit"
  bin="$tmp/decyra-unit"
else
  cargo build --release --locked -p decyra-unit --bin decyra-unit
fi
python3 scripts/check-release.py "$bin"
output=${DECYRA_DIST_DIR:-$target/dist}
mkdir -p "$output"
install -m 755 "$bin" "$output/decyra-unit"
