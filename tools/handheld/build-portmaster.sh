#!/usr/bin/env bash
# Run in the pinned ARM cross-builder.
set -euo pipefail
packaging_args=()
if [[ ${1:-} == --player-setup ]]; then
    packaging_args+=(--player-setup)
    shift
fi
from_source=0
if [[ ${1:-} == --bridge-source ]]; then
    from_source=1
    shift
fi
if (( $# != 2 + from_source )); then
    echo "Usage: $0 [--player-setup] RERAC_BRIDGE_CANDIDATE NEW_OUTPUT_DIRECTORY" >&2
    echo "       $0 [--player-setup] --bridge-source RERAC_SOURCE_DIR SEATD_SOURCE_TARBALL NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
if (( from_source )); then
    out=$(realpath -m -- "$3")
    bridge="$out/bridge"
    mkdir -- "$out"
    "$repo/tools/handheld/build-bridge.sh" "$1" "$2" "$bridge"
else
    bridge=$(realpath -e -- "$1")
    out=$(realpath -m -- "$2")
    test -f "$bridge/build-info.json"
    mkdir -- "$out"
fi
"$repo/tools/handheld/build-arm.sh" "$out/arm"
python3 "$repo/tools/package/portmaster.py" "${packaging_args[@]}" "$out/arm" "$bridge" "$out/portmaster"
