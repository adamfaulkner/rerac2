# ReRAC2 PortMaster build for RG40XX H

The initial port targets AArch64 on muOS 2601.0 Jacaranda. It uses the same
Westonpack, private seatd, X11/EGL handoff and muOS controller mapping as the
first ReRAC port. ReRAC2 requests its GLES integer-texture renderer at 640×480,
416 internal lines, with audio enabled. It keeps its own data, memory card and
settings on SD2.

## Build the archive

Use the first ReRAC port's pinned `localhost/rerac-handheld:bringup-2601.0`
image. Set `bridge` to a frozen ReRAC bridge runtime `candidate/` from the
backup. It needs `build-info.json`, `seatd.aarch64`, the runtime helpers and
`runtime/compat/libcrusty-cleanup.so`. The validated candidate available with
the reference checkout is `work/handheld/20261205T204816Z-build-bridge-runtime-7ffe24a668b6/candidate/`.

From the ReRAC2 checkout:

```sh
mkdir -p work/handheld
podman run --rm --pull=never --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" -v "$bridge:/bridge:ro" \
  -v rerac-handheld-cargo:/home/dev/.cargo -w /workspace/rerac2 \
  localhost/rerac-handheld:bringup-2601.0 \
  env CARGO_TARGET_DIR=/workspace/rerac2/target/handheld \
  tools/handheld/build-portmaster.sh /bridge work/handheld/rg40xxh-port
```

The build freezes the ARM engine, extractor and separate debug symbols in
`work/handheld/rg40xxh-port/arm/`. The install archive is
`work/handheld/rg40xxh-port/portmaster/rerac2.zip`. It contains the launch
script, runtime helpers, binaries, shaders and metadata. Supply the player's
verified disc extraction separately. [PortMaster packaging](https://portmaster.games/contribute/porting/packaging/)

Before installing, run `tools/handheld/check-arm.sh` on the `arm/` directory
with the pinned muOS rootfs and the user's verified data. The command and
runtime inputs are in the [ARM validation workflow](h700-local.md#arm-candidate-and-qemu).

## Install on SD2

Set the Ports install location to SD2 and install the ZIP from SD2's
`ports/autoinstall/` directory.
Use the Westonpack 0.2 runtime recorded for muOS 2601.0. Copy the extracted
Going Commando data folder contents into the installed `rerac2/data/` and
launch **ReRAC2** from **Ports**. Hold **Start + Select** for two seconds to
exit. The package README also records the controls and session log locations.
Mali presentation, controls and clean menu return still need a handheld run.
[PortMaster installation](https://portmaster.games/installation/installing-ports/)
