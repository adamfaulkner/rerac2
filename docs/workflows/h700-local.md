# H700 local simulation

From the ReRAC2 checkout, launch the desktop port with the handheld graphics
settings and the verified NTSC-U v2.00 extraction. The launcher opens the
title in a 640×480 window at 416 internal lines, with GLES 3.1, integer
vertex textures, and anti-aliasing off. It keeps the simulated memory
card and settings under `work/handheld/play-state/`.

```sh
tools/handheld/play-local.sh work/render-validation/data-v200
```

The launcher uses `target/debug/rerac2` or the local bundle in
`work/handheld/local-engine/`. Set `RERAC2_BIN` to use another build. Build
through the [local porting environment](local-porting.md) if needed. Pass
`RERAC2_SOFTWARE=1` to render with Mesa llvmpipe on a desktop with no available
GPU. Enter is Start, Space is Cross, WASD moves, and comma/period turn the
camera. Close the window to exit. The desktop launch accepts a gamepad.

## Offscreen replay

Run an Oozla walk and jump even on a host without a window system. Use a new
output directory for each run. The helper checks the adapter and decoded frame
before reporting success and keeps the full engine log.

```sh
RERAC2_BIN=work/handheld/local-engine/rerac2 \
RC_DATA_DIR="$PWD/work/render-validation/data-v200" \
LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe RC_HEADLESS=1 \
RC_WINDOW_SIZE=640x480 RC_GL_VERTEX_DATA_TEXTURES=1 RC_MSAA=0 \
RC_LEVEL=1 RC_SCENES=0 RC_PLAY_TRACE=1 \
RC_PLAY_SCRIPT='45-100:stick 0 -1,70:press X' \
.devcontainer/capture.sh gles31 work/handheld/oozla-replay
```

For actual presentation, omit `RC_HEADLESS` and set `RC_CAPTURE_WINDOW=1` in
the development container. For the Aranos ship scene, use `RC_LEVEL=0` and
`RC_SCREENSHOT_FRAME=300`, leaving `RC_SCENES` unset. To exercise the normal
title, leave `RC_LEVEL` unset and use `RC_FRONT_END_TRACE=1` with the scripted
menu input. [Engine switches](dev-switches.md)

## ARM candidate and QEMU

Use the first ReRAC port's pinned cross-builder image and muOS runtime index
from the snapshot named in the [H700 plan](../plan/h700-bring-up.md). Its
Debian SDK is the build environment. The extracted muOS rootfs supplies the
runtime loader and libraries for the ABI checks.

```sh
mkdir -p work/handheld
podman run --rm --pull=never --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" -v rerac-handheld-cargo:/home/dev/.cargo \
  -w /workspace/rerac2 localhost/rerac-handheld:bringup-2601.0 \
  env CARGO_TARGET_DIR=/workspace/rerac2/target/handheld \
  tools/handheld/build-arm.sh work/handheld/arm-candidate
```

The candidate keeps the engine, extractor, matching shaders, separate debug
symbols, source revision, build log, ELF metadata and SHA-256 inventory. Run
the check in an environment with GNU `readelf` (or `aarch64-linux-gnu-readelf`) and `qemu-aarch64`
or `qemu-aarch64-static`. Supply paths to the read-only restored ReRAC
checkout, firmware runtime rootfs and its index.

```sh
tools/handheld/check-arm.sh work/handheld/arm-candidate \
  "$runtime_rootfs" "$runtime_index" "$first_rerac_checkout" \
  work/render-validation/data-v200
```

This resolves the shared-library and symbol-version closure against the
firmware inventory, then runs the version, missing-data and verified-data
contracts under QEMU Cortex-A53 userspace. For graphics in the generic ARM
system VM, run these commands inside the cross-builder. `vm_inputs` is the
first port's archived `vm-prepare` directory. `minimal_initrd` is the
`minimal-initrd.cpio.gz` from its `bridge-vm` run.

```sh
handheld-linker -O2 tools/render/gles31-probe.c \
  -o work/handheld/gles31-probe.aarch64 -lEGL -lGLESv2
tools/handheld/probe-arm-vm.sh "$vm_inputs" "$minimal_initrd" /opt/handheld/sysroot \
  work/handheld/gles31-probe.aarch64 work/handheld/arm-vm-probe
```

The probe uses the muOS loader with the SDK's software Mesa, checks exact
integer-texture readback and verifies clean guest shutdown. Gameplay
performance, Mali presentation and muOS menu return still require the RG40XX H.

## Local verification

The host software renderer exercised the GLES 3.1 integer-texture path with
zero storage buffers. All 121 scripted Oozla gameplay trace entries matched
software Vulkan. The Aranos ship-screen capture showed the cutscene and its
monitor. On v1.01, New Game entered Aranos from the title and opened the pause
menu. On v2.00, the pause menu wrote an Oozla save to a disposable card. Loading
it from a fresh title boot switched levels from Aranos to Oozla and rendered
the loaded scene. The extractor verified both disc revisions.

QEMU user-mode and system-mode runs both returned `[36, 64, 128, 255]` from the
ARM GLES probe. The system guest booted the generic ARM kernel with the pinned
muOS userspace and powered off after clean unmounts. The full ARM engine build
and interactive desktop presentation remained unverified in the restricted
validation session. The local logs, traces and images are under `work/handheld/`.
