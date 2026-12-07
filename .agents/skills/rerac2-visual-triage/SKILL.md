---
name: rerac2-visual-triage
description: Inspect ReRAC2 gameplay evidence for unknown visual, animation, and camera problems. Use when reviewing 640×480 QA captures, a level survey, or a handheld screenshot or clip.
---

Run `python3 -B tools/handheld/qa.py report <run>` to assemble contact sheets
and locate suspicious samples. Read each case's coverage alongside the
images. Inspect full-size frames around promising locations.

- First establish usable output. Validate dimensions, usable colours, the HUD and active gameplay. If every view is black, cross-check the screenshot path with the physical display or another renderer.
- Examine world silhouettes and materials as Ratchet moves and the camera turns. Look for separated branches and trunks, sudden holes in terrain, water obscuring pickups, unstable skies or shadows, and over-dark paths. Readability is judged at 640×480.
- Compare adjacent frames for flicker, frozen actors, disappearing meshes, and lingering effects. Request a denser replay at the suspect camera position if frame spacing leaves the cause unclear. Inspect mission and actor state to establish what should be changing.
- A screenshot's tick and camera fields describe the rendered update. Its `triggers` list gives the separate stall and recovery ticks that prompted it. Several triggers can share one screenshot when the replay batches simulation ticks.
- For each confirmed issue, save the earliest useful tick, the level and position, an image pair or short sequence, the expected behavior, and the shortest reliable replay. Use a visually matched reference or authored asset behavior when intent is ambiguous.
- Record the views inspected and any area the controller never reached. Camera motion, fades, darkness, and the automatic pixel flags are leads for review.
