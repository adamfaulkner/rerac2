#!/usr/bin/env bash
# Play ReRAC2 with the H700 graphics settings on a Linux desktop.
set -euo pipefail

if [[ $# != 1 || $1 == --help ]]; then
    echo "Usage: $0 DATA_DIRECTORY"
    echo "Use RERAC2_BIN to select a build and RERAC2_SOFTWARE=1 to use Mesa software rendering."
    [[ $# == 1 && $1 == --help ]]
    exit
fi

data=$(realpath -e -- "$1")
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
if [[ -n ${RERAC2_BIN:-} ]]; then
    binary=$(realpath -e -- "$RERAC2_BIN")
else
    binary=$repo/target/debug/rerac2
    if [[ ! -x "$binary" ]]; then
        binary=$repo/work/handheld/local-engine/rerac2
    fi
fi
if [[ ! -x "$binary" ]]; then
    echo "Build ReRAC2 with cargo dev-build --locked or set RERAC2_BIN." >&2
    exit 1
fi
binary_dir=$(dirname -- "$binary")
if [[ -d "$binary_dir/deps" ]]; then
    rust_lib=$(command -v rustc >/dev/null && rustc --print target-libdir || true)
    export LD_LIBRARY_PATH="$binary_dir:$binary_dir/deps${rust_lib:+:$rust_lib}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

state=${RERAC2_SIM_STATE:-$repo/work/handheld/play-state}
mkdir -p -- "$state"
state=$(realpath -- "$state")
export RC_SAVE_DIR="$state/memcard" RC_SETTINGS_FILE="$state/settings.toml"
export RC_HEADLESS=0 RC_WINDOW_SIZE=640x480 RC_RESOLUTION=416 RC_ASPECT=4:3 RC_MSAA=0 RC_FULLSCREEN=0
export WGPU_BACKEND=gl RC_GL_VERTEX_DATA_TEXTURES=1
export MESA_GL_VERSION_OVERRIDE=3.2 MESA_GLES_VERSION_OVERRIDE=3.1
if [[ ${RERAC2_SOFTWARE:-0} == 1 ]]; then
    export LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
fi
exec "$binary" --data-dir "$data"
