# Immortal gameplay QA

Use the [level exploration skill](../../.agents/skills/rerac2-level-exploration/SKILL.md)
to drive Ratchet through the game's normal controls and the
[visual triage skill](../../.agents/skills/rerac2-visual-triage/SKILL.md) to inspect
the resulting footage at 640×480. The QA build suppresses combat damage and
resumes from the last checkpoint after a fatal fall. Enemy AI, collisions,
triggers, pickups and mission scripting still run. Every case uses fresh test
state. The handheld runner stages its own executable in RAM and uses the
already installed PortMaster runtime and game data.

## Test coverage

| Case | What to exercise | Evidence to require |
| --- | --- | --- |
| Level entry | Boot each of the 27 extracted entries, including revisits and ship stages. | The expected world loads, gameplay starts, frames are captured and the process exits cleanly. |
| Route and branches | Walk the main path and revisit optional areas from known checkpoints. Use short controller replays for conversations, gadget gates, racing, bosses and other authored interactions. | Ordered waypoints, checkpoint or objective transitions, the game tick at the last covered landmark, and any leg still unvisited. |
| Encounters | Drive the same short combat and interaction sequences over successive builds. | Actor state or motion across several frames, encounter completion, pickup consumption and expected HUD updates. |
| Visual survey | Capture approaches, turns, transitions and suspect areas, with denser captures at repeatable positions. | Paired frames at matched camera poses for flicker, pop-in, missing geometry and water ordering. Review authored motion with actor state and adjacent frames. |
| Handheld | Run the same cases with the native game clock on MuOS. | ARM executable identity, case outcomes, game logs, 640×480 frames and return to the menu. |

Autonomous exploration supplies coverage leads. A successful case meets its
declared checkpoints or objective milestones. Monotonic progress stops, a crash,
or a missing milestone provide a tick and a position for a short replay. A
visual anomaly becomes a regression once it can be reproduced and paired with
an expected state or comparable image. Keep incomplete route coverage visible
in the report, including cases that ran out of time during opening scenes.
Follow up the entry sweep with checkpoint-area surveys using
`--checkpoints-from <entry-run>`. The extracted game's own checkpoint positions
give each run a map of uncovered areas. Keep the established progression paths
as pad replays with ordered milestones.

## First recorded sweep

The NTSC-U v2.00 baseline attempted 27 level entries and three guided branches
using the RG40XX H profile on Mesa OpenGL ES 3.1. It ran at 640×480 for 1,850
game ticks per case, with four ticks per rendered update. It captured 375 frames
and 26 of the 30 cases reached their time budget. To repeat it, use the local
recipe in the exploration skill with `--ticks 1850 --timeout 135`, keeping
`--levels 0-26 --branches --frame-exact`.

| Area | Recorded observation | Evidence under `work/handheld/` |
| --- | --- | --- |
| Boldan 13, Aranos revisit 14 and Damosel 18 | Startup fails because a mapped index buffer violates `COPY_BUFFER_ALIGNMENT`. Ordinary launches reproduced all three failures. | `qa-followup/control-{13,14,18}/game.log` |
| Dobbo 9 | A debug build panics after a checkpoint recovery near tick 862. The particle renderer overflows while subtracting projected radius from integer view depth. | `qa-v200/level-09/game.log` and `qa-followup/replay/level-09/game.log` |
| Barlow 4 | An early survey frame is missing scenery. The warmed renderer shows terrain and structures at the same coordinates. | `qa-v200/level-04/frames/level-04-tick-000039.png` and `qa-v200/barlow-warm-view/frame.png` |

The Aranos-to-Oozla branch reached Oozla. Opening scenes used most of Tabora's
budget, and the gameplay-only rerun reached 14 spatial cells. The Oozla swamp
case still needs a route to both waypoints. The local report and contact sheets
are under `work/handheld/qa-v200/`.

The ARM QA image built from the initial controller work passed the Cortex-A53
ABI and launcher checks in `work/handheld/qa-arm-verify.log`. The handheld
connection attempt ended with SSH reporting no route to the device. A physical
sweep starts from the idle MuOS menu using the recipe in the exploration skill.

## Focused follow-ups

- The Aranos entry sweep found four authored checkpoints and did not activate
  any of them. Four generated follow-up cases each reached between 5 and 11
  spatial cells. See `work/handheld/qa-coverage-entry/` and
  `work/handheld/qa-coverage-checkpoints/`.
- The Oozla ambush replay identified the frozen baseline and observed the
  visible struggle, rescue reaction and dive on the fixed build. The travel
  replay reached playable Oozla. See `work/handheld/qa-routes-v200/`.
- The same Dobbo reset reached tick 862 again and completed with no overflow.
  Eight matched post-startup images are identical to the baseline. See
  `work/handheld/qa-fix-dobbo/validation.md`.
- Boldan, the Aranos revisit and Damosel now reach normal gameplay on the
  GLES profile with dedicated index buffers. The Boldan capture matches the
  shared-buffer control pixel for pixel. See
  `work/handheld/qa-index-buffers/results.json`.
- The first visible scenery was complete in the Barlow, Joba, Snivelak,
  Grelbin, Yeedil and level 26 startup replays. The renderer now finishes the
  initial draws before revealing the scene and starting gameplay. The title
  accepted Start and Aranos-to-Oozla resumed play after landing. See
  `work/handheld/qa-first-frames/`.

The post-fix sweep in `work/handheld/qa-final-v200/` completed all 30 cases,
captured 430 images and passed the automated assertions. The level-entry cases
activated 20 of the 114 authored checkpoints they found. The Oozla scientist
was visibly moving before the fight and animated through his dive. The swamp
exit remains an uncovered waypoint. A separate gameplay replay of Tabora
reached 25 cells and activated one checkpoint after skipping its opening
scenes. See `work/handheld/qa-final-tabora/`.

The ARM QA image in `work/handheld/qa-arm-render-ready/` passed the firmware
ABI audit and Cortex-A53 version and missing-data checks. The native queue
uses a 5,400-tick entry survey, then visits unobserved checkpoint areas with
900-tick cases. The queue was awaiting a reachable idle MuOS menu when the
local recheck finished. See `work/handheld/qa-handheld-queue.log`.
