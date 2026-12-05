# GLES multisampling dependency patches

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
