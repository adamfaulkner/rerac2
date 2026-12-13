# Renderer dependency patches

Bevy Render is the published 0.19.1 source from Bevy revision
`b56fc29d3016e641754765244b5ba3f9cc504671`. The crate archive's SHA-256 is
`fc86a32b2eef9859e1e7d323c6d1a9150fe77aa17c30fd05abebc12f645929dc`, and its
MIT and Apache 2.0 licenses are included. The allocator aligns the mapped
capacity of dedicated mesh slabs and tracks the logical element range separately.
This lets meshes with an odd number of 16-bit indices use dedicated buffers.

## GLES multisampling and performance

Naga and wgpu-hal are the published 29.0.4 sources used by Cargo.lock, from
gfx-rs/wgpu revision `e99f5305ded96ff7006f0714d043a7f735bd45c2`. Their
upstream metadata and MIT and Apache 2.0 license texts are included.

The published crate archive SHA-256 values are:

- Naga `b2bf919621e7975acb27d881bae2fb993e0d45c8e0446e85e6272971e00dc8df`
- wgpu-hal `97ace1c17727311c22a46e4e3faf56ea6de81af99dcc839bdfb54857b94d448d`

[gles.patch](gles.patch) can be applied to those archives unpacked as
`vendor/naga` and `vendor/wgpu-hal`. The patches come from the first ReRAC
port. Naga converts the signed GL sample ID to WGSL's unsigned sample index.
The GL HAL allocates and binds the sampled shadow-count texture with
`GL_TEXTURE_2D_MULTISAMPLE` and avoids ordinary mip and filter state on
that target. Both changes preserve the existing per-sample shadow resolve.

The HAL also recognizes the extension name `GL_OES_sample_variables`
reported by GLES 3.1 drivers, allowing Naga to validate the sample index.
The PortMaster launcher can opt into EGL symbol lookup through the process
with `WGPU_GLES_USE_GLOBAL_EGL=1`. This lets the Westonpack cleanup shim
interpose on EGL context binding and teardown.

The Linux EGL backend also exposes an opt-in callback after a surface
swap and context release succeed. ReRAC2 uses it to time the handheld
benchmark without counting app updates as presents.

The native GLES queue can keep identical framebuffer attachments within a
submit with `WGPU_GLES_FRAMEBUFFER_REUSE=1`. The optimization from the
original port skips detaching and reattaching textures that are already
bound. `WGPU_GLES_SKIP_EMPTY=1` also skips graphics state resets for empty
and debug-marker-only command buffers.

The native GLES program cache uses `WGPU_GLES_PROGRAM_CACHE_DIR`. It
validates the source, bindings, and driver identity before loading a binary
and falls back to compilation on a miss. Device trials use a RAM directory
and create their own Going Commando programs.

`WGPU_GLES_CPU_STAGING=1` uses CPU-backed pure upload buffers for native
GLES. The queue still uses regular GL buffers for resources that the GPU
reads or writes directly.


## Handheld bridge

[`rerac-handheld-bridge/`](rerac-handheld-bridge/) carries the six Python
helpers and two C shims from first-ReRAC revision
`de470c622f237cb34f9c48b3fa2e7a0ee1db765f`, together with that project's
ISC license. The files preserve their upstream layout and their original
bytes. [The source inventory](../tools/handheld/bridge-sources.sha256)
pins the exact files used to build the tested bridge. The build also takes
the pinned seatd source archive described in the
[handheld build guide](../docs/workflows/portmaster.md#build-the-player-package).
