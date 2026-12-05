#!/usr/bin/env bash
# Run in the pinned ReRAC ARM cross-builder with ReRAC2 as the checkout.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

out=$(realpath -m -- "$1")
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
cd "$repo"
target=aarch64-unknown-linux-gnu
target_dir=$(realpath -m -- "${CARGO_TARGET_DIR:-target}")
mkdir -- "$out"
export CARGO_PROFILE_RELEASE_DEBUG=1
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C target-cpu=cortex-a53"
git rev-parse HEAD >"$out/commit.txt"
git status --porcelain=v1 --untracked-files=all >"$out/source-status.txt"
git diff --binary HEAD >"$out/source.diff"
rustc -Vv >"$out/rustc.txt"
cargo build --locked --release --target-dir "$target_dir" --target "$target" \
    -p rc-engine -p rc-extract --bins 2>&1 | tee "$out/build.log"

mkdir -- "$out/symbols"
for binary in rerac2 rerac2-extract; do
    cp -- "$target_dir/$target/release/$binary" "$out/$binary"
    (
        cd "$out"
        aarch64-linux-gnu-objcopy --only-keep-debug "$binary" "symbols/$binary.debug"
        aarch64-linux-gnu-objcopy --strip-debug --add-gnu-debuglink="symbols/$binary.debug" "$binary"
        LC_ALL=C aarch64-linux-gnu-readelf -W -h -l -d -V "$binary" >"$binary.elf.txt"
    )
done
cp -R -- crates/rc-engine/assets "$out/assets"
(
    cd "$out"
    { printf '%s\0' rerac2 rerac2-extract; find assets symbols -type f -print0; } |
        sort -z | xargs -0 sha256sum > SHA256SUMS
)
