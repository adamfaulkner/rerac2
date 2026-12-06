# ReRAC2 on the RG40XX H

The target is the H700's Cortex-A53 CPU and Mali-G31 GPU under muOS, with
640×480 output and an OpenGL ES 3.1 renderer. The desktop reference is
`1c455b32`, with the frozen binary and shaders in
`work/render-validation/frozen-gles31-1c455b32/`. Mesa exercised the
integer-texture path with zero shader storage buffers, the limit the first
ReRAC port measured on Mali. Use NTSC-U v2.00 for the first ARM baseline
because upstream's game data and reference work use it. Keep v1.01 in the
disc regression tests. Both revisions passed the local format, save and
effect-table checks. [Local verification](../workflows/local-porting.md)

Use the [local H700 validation workflow](../workflows/h700-local.md) for ARM ABI
and loader checks. Measure gameplay, presentation, thermals and native menu
return on the RG40XX H. The handheld build uses 640×480 internally and on the
panel. Its graphics profile is fixed at launch and the in-game display options
are absent.

Use the [immortal gameplay QA suite](immortal-qa.md) for automated exploration
and visual review of the handheld build.

## 1. Build and qualify ARM64 locally

- Adapt the first port's pinned Podman cross-builder, firmware rootfs and ELF
  audit for ReRAC2. Build a release `rerac2` for
  `aarch64-unknown-linux-gnu` with `target-cpu=cortex-a53`. Build the
  extractor for ARM as an ABI check, and keep the host extractor as the
  initial data-preparation route. Freeze the engine, shaders, separate
  symbols, dependency inventory, commit and executable SHA-256.
- Audit the interpreter, recursive shared-library dependencies and symbol
  versions against the pinned muOS runtime. Use the firmware's graphics
  libraries for Mali. In the existing Cortex-A53 QEMU/PRoot setup, check
  `--version-json`, valid and invalid data directories, and the portable
  format and save tests. Replay the Oozla route and capture the physical
  display on the handheld.
- Reuse the Raspberry Pi's ReRAC snapshot
  (`backups/ratchet/2026-11-23T174500Z/`) for the pinned muOS image and
  runtime rootfs. Start from the first port's
  `workspace/rerac/tools/handheld/README.md`,
  `workspace/rerac/docs/workflows/handheld.md` and subsequent
  `codex-handoff.md` entries. Carry over compatible build and lifecycle
  tooling with ReRAC2 paths and receipts.

## 2. Prove the game on Mali

Begin physical tests after handheld access is authorized. Match the booted
firmware and libraries to the selected runtime and confirm the idle native
menu and actual SD2 mount. Reuse the original port's native muOS application
handoff and install the PortMaster entry on SD2. Transfer the verified v2.00
dataset once, then reuse its receipt. Keep trial engines, shader caches and
logs in RAM and stream evidence to the host. Preserve the installed data and
saves when promoting a verified executable and launcher.

1. Run the offscreen ES 3.1 integer-texture probe through the target runtime
   and check exact packed-word readback. Run the native EGL window probe
   separately at 640×480. Confirm visible output, unforced exit and stable
   return to the native menu. Record the Mali adapter, driver and actual
   context version, and keep the renderer within the ES 3.1 feature set.
2. Run Aranos at native 640×480, 4:3,
   `WGPU_BACKEND=gl RC_MSAA=0 RC_AUDIO=0`. Capture the actual window and
   check the world, lighting, HUD and integer-data log. Repeat with the
   arrival cutscene and its ship screen, then an Oozla walk and jump.
3. Boot the title normally. Test controls and camera, New Game, pause,
   audio, save and load on a disposable card, a level transition and
   unforced exit to the native menu. Check two successive launches and
   compare the capture and SD2 inventories with the preflight.

## 3. Measure before tuning

Use normal clocks and the same input route, data, settings and shader-cache
state for control and candidate. Run the Aranos interior, the Oozla walk and
jump and camera sweeps around Maktar and Endako. Separate timed runs from
framebuffer captures.
Use the first port's five-second warmup, 45-second screen and 90-second
confirmation. Record successful EGL presents, p5 FPS and p95/p99 frame
intervals, fixed and actual gameplay ticks, CPU and GL time, memory peaks,
thermal trend and native menu return. Track process and graphics memory
through level loads and transitions. Start the timed diagnostic with audio
off and repeat the retained preset with audio on.

| Evidence | First change to test |
| --- | --- |
| The GPU is stalled on world or effects draws | Keep native 640×480 and simplify shadow, lighting, foliage and effect passes. Compare performance and the physical display. |
| GLES texture updates or draw submission dominate the slow frames | Count uploaded bytes, update calls and wait time. Test skipping unchanged or invisible updates, then batching compatible draws while preserving blend order. |
| Fixed updates consume the frame budget | Profile actor updates, visibility and animation. Shorten the measured hot paths while checking the reference replay and gameplay tick rate. |
| Level changes or long sessions stall or run short of memory | Measure process and graphics peaks around level loading and transitions. Shorten staging lifetimes and cap caches where the measurements show pressure. |

Interleave an unchanged control for optimizations whose effect is unclear.
Confirm the shipping build on all four routes with audio. The overall measured
rate and each of the last three five-second windows must reach 20 FPS.
Fixed and gameplay clocks must stay within 57–63 Hz. Keep the raw timing and
scripted input receipts with the install artifact.

## 4. Promote a playable package

Confirm the selected preset with audio, saves and repeated transitions on
both disc revisions, a longer thermal run, and a render sweep across
playable levels. Review captures for darkness, flicker, missing effects and
HUD readability. Package the release only after those checks and a stable
return to muOS. Keep per-run manifests, build commands, captures, raw
timing and cleanup receipts under `work/handheld/`. Use the ReRAC
runtime with the [ReRAC2 PortMaster build](../workflows/portmaster.md) and
retain a known-good ReRAC2 release for rollback.

## Oozla handheld regression replays

Use the fixed RG40XX H profile and the local GLES 3.1 capture workflow. Start
on level 1 with `RC_SCENES=0`, `RC_GIVE_ITEMS=10`, and
`RC_MOBY_TRACE=47 RC_MOBY_TRACE_EVERY=1`. An outbound throw enters wrench
state 10 and a returning throw enters state 11.

| Replay | `RC_PLAY_SCRIPT` | Capture frame |
| --- | --- | ---: |
| Square after Ratchet crouches | `70-125:press R1,76:press SQUARE` | 155 |
| R1 and Square on the same tick | `70:press R1+SQUARE` | 180 |
| Four throws without releasing R1 | `70-560:press R1,76:press SQUARE,210:press SQUARE,340:press SQUARE,470:press SQUARE` | 560 |
| L1 aim and subsequent throw | `50-500:press L1,92-140:rstick 0 -0.55,180:press SQUARE` | 135 and 290 |

Each throw in the held-R1 replay should reach states 10 and 11, then put
Ratchet back in his crouch in time for the next Square press.

Use a private 640×480 Weston output for `RC_CAPTURE_WINDOW=1` so the
capture includes the handheld display lift. The Oozla spawn overlooks
the factory facade. Use `RC_HERO_AT=273,383,121,-2.20` to check the
nearby nanotech crate in the same profile.

Set `RC_PLAY_FLY=1 RC_CAM=226,479,110,229.7,478.5,109` to frame
the scientist on the route to the Dynamo. Capture frames 155 and 185
with `RC_MOBY_TRACE=0b1a`. The swamp scientist starts sequence 2
and cycles between 1 and 2 while Ratchet is elsewhere. Set
`RC_HERO_AT=229.07791,476.53198,108.8,0` to exercise the trigger.
The scientist should play sequence 3 and leave the scene.

The second scientist is the one surrounded by five spitters. Set
`RC_PLAY_FLY=1 RC_CAM=262,501,112,268.4,505.8,110.2 RC_HERO_AT=263,502,109,0.61`
with `RC_MOBY_TRACE=0b1a,0b2b`. The second scientist plays sequence 4.
Use `RC_GIVE_ITEMS=42` and
`RC_PLAY_SCRIPT='20:press TRIANGLE,45:press CIRCLE,110:press CIRCLE,180:press CIRCLE'`
to replay the fight. He should play sequences 11 and 3, then leave by
frame 370.

Frame 85 at `RC_CAM=256,447,120,322,507,120` frames the terraces and their
hanging foliage. At `RC_CAM=238,466,116,330,540,122`, check the tree
silhouettes and the cliffs above the Dynamo route.

For the platinum bolt, set `RC_HERO_AT=295,337,118,-2.4` with
`RC_PLAY_FLY=1 RC_CAM=294.5,336.7,119.6,290.5,334.2,118.2`.
Frame 148 shows a glint above the bolt and one drifting toward its base.

Use the close scientist view to check for a yellow or white flash where
the swamp crosses the near clip plane. For the sky, capture a camera
sweep with `RC_PLAY_SCRIPT='85-375:rstick 0.7 0.4'`.
