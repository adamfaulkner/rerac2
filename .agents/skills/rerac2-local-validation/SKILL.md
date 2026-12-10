---
name: rerac2-local-validation
description: Build and compare native ReRAC2 rendering on an isolated local Linux display, including capped OpenGL ES 3.1.
---

Use the rootless Podman environment in
[local porting](../../../docs/workflows/local-porting.md). Use the verified
NTSC-U v2.00 extraction from the disc used on the RG40XX H. Run paired
backend captures and timing measurements individually on each GPU. For
campaign problems, find a focused controller replay in the
[level exploration skill](../rerac2-level-exploration/SKILL.md) and capture it
under the fixed 640×480 handheld profile. Use the offscreen campaign runner
for parallel cases that only need gameplay and final-frame evidence.

1. Build with `podman exec rerac2-dev cargo dev-build --locked`. Keep the
   executable and its matching shaders together when freezing a reference.
2. Capture the same scene on Vulkan and GLES, with the same frame number,
   resolution, graphics settings and `RC_PLAY_SCRIPT`. Pass the backend and a
   fresh output directory to `.devcontainer/capture.sh`. The private display
   leaves the host desktop alone.
3. Confirm the game's adapter and driver version and inspect the full game log.
   Open the PNGs and check the world, actors, lighting, effects and HUD. For a
   presentation check also capture with `RC_CAPTURE_WINDOW=1`. Cover different
   materials with several scenes and exercise any affected graphics settings.
   Use `RC_GL_VERTEX_DATA_TEXTURES=1` to validate the zero-storage path on Mesa.
   Confirm that the engine reports zero requested storage buffers.
4. Pair captures at the same rendered tick and camera pose. Use one
   simulation tick per frame for short timing-sensitive replays and repeat
   loading or presentation issues on the normal game clock. Record the source
   revision plus executable and extraction manifest hashes with the commands
   and full logs under `work/`. Commit the replay recipe and verified fix.
   Keep local captures and disc content outside Git.
5. Run Rust regressions through `cargo xtask test-*` and use
   `cargo check-all` for compile coverage.
