#!/usr/bin/env bash
# Run in the pinned ARM cross-builder.
set -euo pipefail
packaging_args=()
if [[ ${1:-} == --player-setup ]]; then
    packaging_args+=(--player-setup)
    shift
fi
if [[ $# != 2 ]]; then
    echo "Usage: $0 [--player-setup] RERAC_BRIDGE_CANDIDATE NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

bridge=$(realpath -e -- "$1")
out=$(realpath -m -- "$2")
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
test -f "$bridge/build-info.json"
mkdir -- "$out"
"$repo/tools/handheld/build-arm.sh" "$out/arm"
python3 "$repo/tools/package/portmaster.py" "${packaging_args[@]}" "$out/arm" "$bridge" "$out/portmaster"
