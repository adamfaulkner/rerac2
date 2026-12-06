#!/usr/bin/env bash
# Run inside the development container with a private GPU-backed Wayland output.
set -euo pipefail

if [[ $# == 0 ]]; then
    echo "Usage: .devcontainer/with-validation-display.sh command [arguments...]" >&2
    exit 2
fi

weston_log=${RERAC2_WESTON_LOG:-work/render-validation/weston.log}
mkdir -p -- "$(dirname -- "$weston_log")"
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
export WAYLAND_DISPLAY=wayland-validation DISPLAY=

weston_pid=
cleanup() {
    if [[ -n "$weston_pid" ]]; then
        kill "$weston_pid" 2>/dev/null || true
        wait "$weston_pid" 2>/dev/null || true
    fi
    rm -rf -- "$XDG_RUNTIME_DIR"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

width=1280
height=960
if [[ ${RERAC2_QA_HANDHELD:-0} == 1 ]]; then
    width=640
    height=480
fi
weston --backend=headless --renderer=gl --width="$width" --height="$height" \
    --idle-time=0 --socket="$WAYLAND_DISPLAY" --no-config --log="$weston_log" &
weston_pid=$!
for _ in {1..100}; do
    [[ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]] && break
    kill -0 "$weston_pid" 2>/dev/null || break
    sleep 0.05
done
if [[ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
    echo "Weston did not start. See $weston_log" >&2
    exit 1
fi
"$@"
