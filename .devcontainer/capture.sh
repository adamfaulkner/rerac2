#!/usr/bin/env bash
# Bounded, frame-exact renderer smoke test using Weston or offscreen rendering.
set -euo pipefail

if [[ $# != 2 ]]; then
    echo "Usage: .devcontainer/capture.sh {vulkan|gl|gles31} output-directory" >&2
    exit 2
fi

unset MESA_GL_VERSION_OVERRIDE MESA_GLES_VERSION_OVERRIDE
case "$1" in
    vulkan|gl) export WGPU_BACKEND="$1" ;;
    gles31)
        export WGPU_BACKEND=gl
        # Force wgpu's EGL fallback to ES on Mesa and cap ES at exactly 3.1.
        export MESA_GL_VERSION_OVERRIDE=3.2 MESA_GLES_VERSION_OVERRIDE=3.1
        ;;
    *) echo "Unknown backend $1" >&2; exit 2 ;;
esac

binary=$(realpath -e -- "${RERAC2_BIN:-target/debug/rerac2}")
binary_dir=$(dirname -- "$binary")
if [[ -f "$binary_dir/libbevy_dylib.so" || -d "$binary_dir/deps" ]]; then
    # Cargo normally provides the development library paths to `cargo dev`.
    rust_lib=$(command -v rustc >/dev/null && rustc --print target-libdir || true)
    export LD_LIBRARY_PATH="$binary_dir:$binary_dir/deps${rust_lib:+:$rust_lib}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

mkdir -p -- "$(dirname -- "$2")"
mkdir -- "$2"
out=$(realpath -- "$2")
export RERAC2_WESTON_LOG="$out/weston.log"
export RC_SETTINGS_FILE=0 RC_SAVE_DIR=0 RC_CACHE=0 RC_AUDIO=0 RC_FULLSCREEN=0
export RC_RESOLUTION="${RC_RESOLUTION:-416}" RC_ASPECT=4:3
export RC_SCREENSHOT_FRAME="${RC_SCREENSHOT_FRAME:-120}" RC_SCREENSHOT="$out/frame.png"
if [[ ${RC_CAPTURE_WINDOW:-0} == 1 ]]; then
    window_size=${RC_WINDOW_SIZE:-1024x768}
    width=${window_size%x*} height=${window_size#*x}
else
    height=$RC_RESOLUTION
    width=$(((height * 4 + 1) / 3))
fi

runner=(.devcontainer/with-validation-display.sh)
if [[ ${RC_HEADLESS:-0} == 1 ]]; then
    runner=(env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET)
    export EGL_PLATFORM=surfaceless
fi
if ! "${runner[@]}" timeout --kill-after=10s "${RERAC2_CAPTURE_TIMEOUT:-180s}" "$binary" >"$out/game.log" 2>&1; then
    tail -n 50 "$out/game.log" >&2
    echo "Game capture failed. See $out/game.log" >&2
    exit 1
fi

python3 - "$out" "$1" "$width" "$height" <<'PY'
import re
import sys
from pathlib import Path

from PIL import Image

out, backend, width, height = sys.argv[1:]
out = Path(out)
ansi = re.compile(r"\x1b\[[0-9;]*m")
log = ansi.sub("", (out / "game.log").read_text(errors="replace"))
adapter = re.search(r"AdapterInfo \{[^\n]*backend: (Vulkan|Gl)\b[^\n]*", log)
expected_backend = "Vulkan" if backend == "vulkan" else "Gl"
if not adapter or adapter[1] != expected_backend:
    raise SystemExit(f"Expected a {expected_backend} adapter. See {out / 'game.log'}")
if backend == "gles31" and not re.search(r'driver_info: "OpenGL ES 3\.1\b', adapter[0]):
    raise SystemExit(f"Expected OpenGL ES 3.1. Saw {adapter[0]}")
if backend == "gles31":
    # The Mesa desktop cap intentionally rejects wgpu's desktop context probes.
    # Skip only that diagnostic before the confirmed ES adapter. Keep the full log.
    before, rejected = re.subn(
        r"^.*\bERROR +wgpu_hal::gles::egl: EGL 'eglCreateContext' code 0x3009: dri2_create_context[ \t]*$",
        "",
        log[:adapter.start()],
        flags=re.MULTILINE,
    )
    log = before + log[adapter.start():]
    if rejected:
        print(f"Mesa rejected {rejected} desktop context probes before selecting OpenGL ES.")
if re.search(r"\bERROR\b|\bpanicked at\b|Validation Error|GL_INVALID_|Device (?:Lost|is lost)", log):
    raise SystemExit(f"Game reported errors. See {out / 'game.log'}")
with Image.open(out / "frame.png") as capture:
    capture.load()
    if capture.format != "PNG" or capture.size != (int(width), int(height)):
        raise SystemExit(f"Unexpected capture format or size: {capture.format} {capture.size}")
    if all(lo == hi for lo, hi in capture.convert("RGB").getextrema()):
        raise SystemExit("Capture is a flat color")
print(adapter[0])
print(f"Capture passed at {width}x{height}. Review {out / 'frame.png'}")
PY
