#!/usr/bin/env bash
# Run in the pinned ReRAC ARM cross-builder with ReRAC2 as the checkout.
set -euo pipefail
engine_only=0
if [[ ${1:-} == --engine-only ]]; then
    engine_only=1
    shift
fi
if [[ $# != 1 ]]; then
    echo "Usage: RERAC2_ARM_PROFILE=FILE $0 --engine-only NEW_OUTPUT_DIRECTORY" >&2
    echo "       $0 [--engine-only] NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

out=$(realpath -m -- "$1")
profile=${RERAC2_ARM_PROFILE:-}
if [[ -n $profile ]]; then
    profile=$(realpath -e -- "$profile")
    if [[ $engine_only != 1 || ! -f $profile || ! -s $profile ]]; then
        echo "Profile-guided builds require --engine-only and a nonempty profile from the pinned compiler." >&2
        exit 2
    fi
fi
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
cd "$repo"
target=aarch64-unknown-linux-gnu
target_dir=$(realpath -m -- "${CARGO_TARGET_DIR:-target}")
mkdir -- "$out"
export CARGO_PROFILE_RELEASE_DEBUG=1
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-1}"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C target-cpu=cortex-a53"
printf 'target=%s\nrustflags=%s\nlto=%s\ncodegen-units=%s\n' \
    "$target" "$CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS" \
    "$CARGO_PROFILE_RELEASE_LTO" "$CARGO_PROFILE_RELEASE_CODEGEN_UNITS" >"$out/build-options.txt"
if [[ -n $profile ]]; then
    read -r digest _ < <(sha256sum -- "$profile")
    printf 'profile-sha256=%s\n' "$digest" >>"$out/build-options.txt"
fi
git rev-parse HEAD >"$out/commit.txt"
git status --porcelain=v1 --untracked-files=all >"$out/source-status.txt"
git diff --binary HEAD >"$out/source.diff"
# New source files are absent from git diff until they enter the index.
git ls-files --others --exclude-standard -z -- crates packaging tools vendor |
    while IFS= read -r -d '' file; do
        status=0
        git diff --no-index --binary -- /dev/null "$file" >>"$out/source.diff" || status=$?
        if (( status > 1 )); then exit "$status"; fi
    done
rustc -Vv >"$out/rustc.txt"
# Match the shader tree to the source captured at build start.
cp -R -- crates/rc-engine/assets "$out/assets"
if (( engine_only )); then
    binaries=(rerac2)
    packages=(-p rc-engine --bin rerac2)
else
    binaries=(rerac2 rerac2-extract)
    packages=(-p rc-engine -p rc-extract --bins)
    mkdir -- "$out/symbols"
fi
args=(--locked --release --target-dir "$target_dir" --target "$target" "${packages[@]}" --features rc-engine/rg40xxh)
if [[ ${RERAC2_ARM_QA:-0} == 1 ]]; then
    args+=(--features rc-engine/qa)
    printf 'qa=1\n' >>"$out/build-options.txt"
fi
if [[ -n $profile ]]; then
    cargo rustc "${args[@]}" -- "-Cprofile-use=$profile" 2>&1 | tee "$out/build.log"
else
    cargo build "${args[@]}" 2>&1 | tee "$out/build.log"
fi

for binary in "${binaries[@]}"; do
    (
        cd "$out"
        source="$target_dir/$target/release/$binary"
        strip_options=(--strip-unneeded)
        if (( ! engine_only )); then
            aarch64-linux-gnu-objcopy --only-keep-debug "$source" "symbols/$binary.debug"
            strip_options+=(--add-gnu-debuglink="symbols/$binary.debug")
        fi
        aarch64-linux-gnu-objcopy "${strip_options[@]}" "$source" "$binary"
        LC_ALL=C aarch64-linux-gnu-readelf -W -h -l -d -V "$binary" >"$binary.elf.txt"
    )
done
(
    cd "$out"
    { printf '%s\0' "${binaries[@]}"; find assets -type f -print0; if [[ -d symbols ]]; then find symbols -type f -print0; fi; } |
        sort -z | xargs -0 sha256sum > SHA256SUMS
)
