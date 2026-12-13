#!/usr/bin/env bash
# Run inside the pinned ARM builder from a clean release tag.
set -euo pipefail
if [[ $# != 3 ]]; then
    echo "Usage: $0 HANDHELD_TAG SEATD_SOURCE_TARBALL NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

tag=$1
seatd=$(realpath -e -- "$2")
out=$(realpath -m -- "$3")
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
cd "$repo"
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
if [[ $tag != "handheld-v$version-r"* || ${tag##*-r} != [1-9]* || ${tag##*-r} == *[!0-9]* ]]; then
    echo "Expected a handheld-v$version-rN tag with a positive package revision." >&2
    exit 2
fi
commit=$(git rev-parse --verify "refs/tags/$tag^{commit}")
if [[ $(git rev-parse HEAD) != "$commit" || -n $(git status --porcelain --untracked-files=all) ]]; then
    echo "Check out $tag in a clean working tree before building a release." >&2
    exit 2
fi

unset RERAC2_ARM_PROFILE RERAC2_ARM_QA
export CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH=$(git show -s --format=%ct "$commit")

mkdir -- "$out"
tools/handheld/build-bridge.sh vendor/rerac-handheld-bridge "$seatd" "$out/bridge"
tools/handheld/build-arm.sh "$out/arm"
python3 -B tools/package/portmaster.py --player-setup --release-tag "$tag" \
    "$out/arm" "$out/bridge" "$out/portmaster"
(cd "$out/portmaster" && sha256sum -c SHA256SUMS)
