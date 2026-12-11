---
name: rerac2-visual-triage
description: Inspect ReRAC2 gameplay evidence for unknown visual, animation, and camera problems. Use when reviewing 640×480 QA captures, a level survey, or a handheld screenshot or clip.
---

Run `python3 -B tools/handheld/qa.py report <run>` to assemble contact sheets
and locate suspicious samples. Read each case's coverage alongside the
images. Inspect full-size frames around promising locations.

- First establish usable output. Validate dimensions, usable colours, the HUD and active gameplay. If every view is black, cross-check the screenshot path with the physical display or another renderer.
- Examine world silhouettes and materials as Ratchet moves and the camera turns. Look for separated branches and trunks, sudden holes in terrain, water obscuring pickups, unstable skies or shadows, and over-dark paths. Readability is judged at 640×480.
- Compare adjacent frames for flicker, frozen actors, disappearing meshes, and lingering effects. Use a short focused replay at one tick per rendered update when frames are too far apart. For actor bugs, trace the same placement through its idle and active states and pair the sequence and frame data with the visible poses.
- A screenshot's tick and camera fields describe the rendered update. Its `triggers` list records the events that prompted it. Several triggers can share one screenshot when the replay batches simulation ticks. Compare actor traces to the view's level tick and mission events to its journey tick.
- For each confirmed issue, save the earliest useful tick, the level and position, an image pair or short sequence, the expected behavior, and the shortest reliable replay. Match baseline and fixed runs by camera pose, gameplay state and build profile. Use the current disc extraction or a comparable reference view when intent is ambiguous.
- Record the views inspected and any area the controller never reached. Camera motion, fades, darkness, and the automatic pixel flags are leads for review.

## Dense stationary captures

The report records `temporal_render` in each case's `summary.json` entry. It compares dense gameplay frames at a stationary camera, with at most four simulation ticks between captures. Sparse sequences, camera movement and an unstable reference can leave the check skipped. Review the reason and keep the ordinary image flags separate.

Use `qa.py local --stationary-entry --frame-exact --offscreen --jobs 3` with the active v2.00 extraction for a dense pass over the selected level entries. The controller holds neutral input for 120 ticks and captures every fourth tick. Read the number of checked windows and the reasons for skipped cases in the report. Ship entries and moving entry cameras may need another fixture. Use a separate moving survey for route coverage and a focused replay for findings away from the spawn.

Give focal visual cases both a pan with ordinary camera input and a hold long enough for the temporal comparison to run. The `jamming-array-sky-pan` case requires a stationary comparison and measures abrupt colour changes across a clear part of the sky in the same frames on each build. Review the moving frames at matched poses for other persistent problems. A clean temporal comparison covers changes over time.

For first-visible-frame regressions, use a normal-clock 640×480 window dump with `RC_DUMP_REALTIME=1`, `RC_CAPTURE_WINDOW=1`, `RC_PLAY_FLY=1`, `RC_SCENES=0`, a fixed `RC_CAM` and no pad script. Record the capture environment as `{"env": { ... }}` in `fixture.json` beside `frames/`. Run `python3 -B tools/handheld/qa_render.py <report-dir> <fixture-dir>` to keep the measurements and peak annotated pair. For an existing archive, pass `--archived-fixed-view` only after verifying that its camera and scene stayed fixed.

The check looks for a large connected patch that differs from later stable world tiles. Loading black is expected. A moving camera, a persistent omission, and a small actor change require other evidence. Barlow's old startup defect appeared in one normal window run and did not reproduce in two other fixed-camera runs, so retain the actual flagged frame even when a replay looks clean.
