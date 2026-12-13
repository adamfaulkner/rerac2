# Immortal gameplay QA

Use the [level exploration skill](../../.agents/skills/rerac2-level-exploration/SKILL.md)
to drive Ratchet through the game's normal controls and the
[visual triage skill](../../.agents/skills/rerac2-visual-triage/SKILL.md) to inspect
the resulting footage at 640×480. The QA build suppresses combat damage and
resumes from the last checkpoint after a fatal fall. Enemy AI, collisions,
triggers, pickups and mission scripting still run. Every case uses fresh test
state. The handheld runner stages its own executable in RAM and uses the
already installed PortMaster runtime and game data.

Use only the RG40XX H's NTSC-U v2.00 disc for new QA runs. The results below
record earlier validation. [Development reference](../workflows/game-data.md#development-reference)

## Test coverage

| Case | What to exercise | Evidence to require |
| --- | --- | --- |
| Level entry | Boot each of the 27 extracted entries, including revisits and ship stages. | The expected world loads, gameplay starts, frames are captured and the process exits cleanly. |
| Route and branches | Walk the main path and revisit optional areas from known checkpoints. Use short controller replays for conversations, gadget gates, racing, bosses and other authored interactions. | Ordered waypoints, checkpoint or objective transitions, the game tick at the last covered landmark, and any leg still unvisited. |
| Required mechanics | Repeat a jump, traversal tool or interaction from the same approach with neutral and opposing controller inputs. Apply the inputs during the action. | A measurable response before the landing or objective flag, then a clean end-to-end replay through the next obstacle. |
| Level-specific UI | Exercise help dismissal, alternate views and their exit buttons during ordinary gameplay. | The expected panel or view appears, closes, stays closed and returns control. |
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

## Checkpoint survey and replay accuracy

The first follow-up covered all 94 unvisited checkpoint starts and captured
654 frames. The capture and movement review exposed three QA harness issues.

- A recovery could label a screenshot with state from before the checkpoint
  reset. Frame metadata now follows the rendered update. The listed triggers
  keep their event ticks, including when two events share one frame. The
  repeated Dobbo reset verified both sides of the render-update boundary.
  See `work/handheld/qa-frame-metadata/validation.md`.
- A developer checkpoint seed used the follow camera from the level's standard
  entry. The seeded hero and follow camera now start together. At Aranos
  checkpoints 83 and 85 and Maktar checkpoint 289, matched views show how the
  old eye ended up behind the playable surfaces. Normal death and respawn
  resumed at the same coordinates in both builds. See
  `work/handheld/qa-checkpoint-camera/findings.md`.
- The autonomous controller could open the arena's vendor and stay in its
  menu. The controller now exits it through the Triangle control and also
  dismisses the arena selection it returned to. Joba checkpoint 160 and Maktar
  checkpoint 291 both resume movement. An explicit vendor replay still follows
  its supplied input. See `work/handheld/qa-swamp-route/vendor-findings.txt`.

The former Oozla swamp fixture spawned above quicksand and aimed at a
free-camera coordinate. Separate replays verify the swamp scientist rescue and
the Dynamo pickup from solid ground. The pickup case records an inventory
acquisition after the scene. The longer Endako and Tabora replays confirmed gameplay after
their authored scenes. See `work/handheld/qa-retuned-oozla-v200/`,
`work/handheld/qa-endako-scene-checkpoint/` and
`work/handheld/qa-tabora-scene-checkpoint/`.

Grelbin checkpoint starts in other terrain sections looked like fall loops when
the survey used the starting section's collision. QA checkpoint starts now use
the level's authored variant planes and load that section before the first
gameplay tick. Grelbin checkpoints 99, 101, 102 and 103 stood on their expected
surfaces in the focused replays. The regular teleporter replays also reached
checkpoints 99 and 101 through controller input. See
`work/handheld/qa-grelbin-checkpoints/validation.md`.

Tabora's mission controller selects the desert for checkpoints 157–159 once
Ratchet has his first wrench upgrade. Those checkpoint cases seed the upgraded
wrench row in disposable QA state. Both extracted disc revisions retained the
desert section and completed the three focused replays without a recovery.

The rerun in `work/handheld/qa-routes-and-entries-v200/` completed all 27 level
entries and four authored routes with 487 captures and zero automated failures.
The four route assertions also passed against v1.01 in
`work/handheld/qa-retuned-branches-v101/`. Longer probes took the Endako,
Tabora and Boldan checkpoint scenes through their return to gameplay. The
Aranos revisit recovery probe reproduced the falls with properly labeled
frames and usable gameplay images.

The final follow-up in `work/handheld/qa-all-checkpoints-variants-v200/`
completed 94 checkpoint starts with 634 captures and zero automated
failures. Of the five visual flags, one shows Ratchet swimming in deep
water and four show the Grelbin camera following fatal falls. The
follow-up below reproduces the Grelbin falls on supported terrain.
Three checkpoint probes spent most of their 900 ticks
in scenes, and Grelbin checkpoint 104 stalled at a metal divider.
These starts provide partial route coverage.

The updated image at `work/handheld/qa-arm-chunk-aware/engine.squashfs` passed
the firmware ABI and Cortex-A53 runtime checks. The queue in
`work/handheld/qa-handheld-chunk-aware-queue.log` waits for idle MuOS, then
runs the entry and checkpoint suites with the native clock.

## Regression replays

The repeated-wrench case holds R1 throughout three Square presses and
requires each throw to launch, reverse and return to Ratchet's hand. The
archived interrupted catch missed the second press. The current replay
completes all three throws on both tested disc revisions and on the
elapsed game clock. See `work/handheld/qa-wrench-repeat-v200/`,
`work/handheld/qa-wrench-repeat-v101/` and
`work/handheld/qa-wrench-repeat-elapsed/`.

The Grelbin fall captures led to a second collision finding. The lower
cave has floor under each recorded fall, but the 48-unit probe extended
below the collision grid. The capsule could touch ground and still leave
Ratchet in the fall state. The same failure occurs after the ordinary
south teleporter. The hero's ground probes now clip to the grid along the
actual ray, including the second probe through a liquid. The fixed
teleporter replay grounds Ratchet on both tested disc revisions, and the
checkpoint 102 replay lands on the lit stairs. The two automated cases
pass on both disc revisions and fail on the earlier binary at the missing
grounding or jump milestone. Three of the teleporter captures show its
authored black fade. See `work/handheld/qa-grelbin-route/`,
`work/handheld/qa-teleporter-fixed-v200/` and
`work/handheld/qa-stairs-fixed-v200/`.

The temporal render check found the known partial world draws in dense
fixed-camera sequences for Barlow, Joba, Yeedil and level 26. None of
the matched corrected sequences crossed the alert threshold. The
report records skipped sampling windows explicitly. A fresh baseline
replay reproduced the Yeedil omission, while the timing of the Barlow
omission varied across repeats. See
`work/handheld/qa-temporal-render/findings.md`.

The swamp replay now continues from the scientist to the floating bridge
and far island. All five ordered assertions passed with zero recoveries on
both disc revisions in exact-tick and elapsed-clock runs. A second replay
starts at lily checkpoint 259 and covers the flower encounter, both raised
platforms, the facility checkpoint and Dynamo acquisition. Both clocks
passed on both disc revisions, and the elapsed-clock case passed with the
committed ground-probe fix. The original tests left a gap from the far
island to checkpoint 259 because camera and landing differences made the
timed input brittle. The waypoint controller reached the takeoff area
and also missed the first lily in a focused replay. See
`work/handheld/qa-swamp-route/runner-exact-v200/` and
`work/handheld/qa-swamp-route/dynamo-runner-ground-stable-v200/` and
`work/handheld/qa-oozla-guided-lilies/trial-v200/`.

A trial steering strategy remembered directions that stalled. Across the
same 94 starts, it recorded 138 stalls versus 229 in the existing controller,
while distinct checkpoint activations dropped from 67 to 65 and total
sampled route cells dropped from 1,060 to 1,036. The suite retains the
existing steering. See
`work/handheld/qa-blocked-heading-sweep/comparison.json`.

## Ground-probe rerun and handheld queue

The committed engine completed the 27 entry surveys and seven route
checks with 459 captures and zero automated failures. The broader entry
run used the former short Dynamo replay. The extended flower-to-Dynamo
replay has its own passing result on the same engine. The matched
900-tick Grelbin checkpoint 102 recheck went from four recoveries and
four visual flags to zero of either. The corresponding deep-water
control still shows its swimming frame. See
`work/handheld/qa-ground-stable-entries-v200/` and
`work/handheld/qa-ground-grid-controls-v200/`.

The final checkpoint rerun completed all 94 starts with 623 captures
and zero automated failures. The only visual flag was the deep-water
swimming frame. The Endako, Tabora and Boldan scene-limited starts
and Grelbin checkpoint 104 still provided partial route coverage.
See `work/handheld/qa-ground-stable-checkpoints-v200/`.

Tabora's three opening scenes run for almost 3,600 game ticks. The
5,400-tick follow-up used the same budget as the handheld plan and
recorded 1,821 active gameplay ticks, 17 route cells and one activated
checkpoint. See `work/handheld/qa-ground-tabora-5400/`.

The ARM image in `work/handheld/qa-arm-ground-stable/` passed the pinned
MuOS firmware ABI checks and Cortex-A53 loader tests. Its waiting service
is recorded in `work/handheld/qa-handheld-ground-stable-queue.log`.

## Ledge and platform control

The ordinary Todano entry reached the ship-ramp ledge at tick 224 and
spent the rest of the original run hanging there. Cross climbed the
same ledge in a paired manual replay. The survey now sends that input
while Ratchet hangs, and the timed script retains control when a case
supplies one. The entry rerun climbed at tick 226 and reached 24 route
cells, up from five. The focused ship-ramp case passed on both disc
revisions with exact and elapsed clocks. See
`work/handheld/qa-ground-stable-triage/findings.md` and
`work/handheld/qa-guided-platforms/todano-climb/`. A paired scripted
control matched the sampled hero and camera state with the prior build.
The focused regression failed on the prior binary while Ratchet still
hung from the ramp. The two later recoveries in the longer Todano
survey occurred after Ratchet ran off the authored deck edges. See
`work/handheld/qa-guided-platforms/todano-negative/` and
`work/handheld/qa-ground-stable-triage/level-12-final-falls-deck.tsv`.

Timed, camera-relative sticks varied enough to miss the first Oozla
lily on repeated runs. Guided route steps now aim using the current
camera direction and record an arrival on supported terrain. They let
the scripted double jump finish its input sequence before judging a
landing, since the tilting bridge can momentarily lose foot contact
during takeoff. The bridge controller uses each platform's recorded
takeoff and landing positions. See
`work/handheld/qa-swamp-route/route-east-findings.txt`.

The first guided `oozla-swamp` case followed the scientist's rescue with a
continuous guided run through the first floating bridge, the eastern
bridge chain and north shelf, and the lily pads. It lands on checkpoint
259's respawn lily, activates the checkpoint on the next jump, and
reaches the flower bank. All 51 guided steps and 10 case assertions
passed on v1.01 and v2.00 with both clocks, with zero recoveries in all
four runs. The separate Dynamo case starts at the same respawn lily and
continues through the flower encounter and pickup. See
`work/handheld/qa-guided-platforms/official-oozla-v200-exact/` and
`work/handheld/qa-guided-platforms/oozla-rescue-to-checkpoint.png`.

The guided build passed all 27 v2.00 entry checks and eight route cases.
Tabora also reached active play with its longer opening-scene budget.
See `work/handheld/qa-guided-platforms/full-entries-v200/`,
`work/handheld/qa-guided-platforms/other-branches-v200/` and
`work/handheld/qa-guided-platforms/tabora-v200/`.

The repeat survey completed all 94 checkpoint starts with 622 captures
and zero automated failures. Its one flagged image matches the known
deep-water swimming frame. The Endako, Tabora and Boldan scene-limited
starts and Grelbin checkpoint 104 still provided partial route coverage.
See `work/handheld/qa-guided-platforms/full-checkpoints-v200/`.

The ARM image in `work/handheld/qa-arm-guided/` passed the pinned MuOS
ABI checks and Cortex-A53 loader tests. Its service waits for reachable,
idle MuOS and then runs all 35 entry and route cases before surveying
unvisited checkpoint areas. No device case had started at the last
check. See `work/handheld/qa-handheld-guided-queue.log`.

## Lift and gadget progression

- The Maktar west dock lift stayed at its upper berth when the ordinary
  entry replay reached the lower dock. Its original update dispatch calls
  the same lift behavior used on Endako. Restoring that dispatch passed all
  16 grounded steps on both disc revisions and clocks. The old build
  reached 14 steps and stopped at the lift base. See
  `work/handheld/qa-maktar-route/lift-focused-*`.
- The Endako roof replay activates checkpoint 222, earns the Swingshot
  from the scene, attaches to the anchor, and lands on the far roof.
  The underlying replay reached all of these events on both disc versions
  with both clocks. See `work/handheld/qa-ground-stable-triage/`.
- Joba's first arena reward set the Gravity Boots inventory byte, while a
  duplicate movement flag stayed false and overwrote the byte on save.
  Movement now reads the inventory byte and loading can restore the prize
  from the recorded first win. The recorded save regression exercised both
  extracted templates. Boldan's focused replay crosses the rotating walkway with
  the boots equipped. A paired run without them falls off.
  See `work/handheld/qa-ground-stable-triage/`.

The extended `oozla-swamp` replay goes from the scientist's rescue to
the Dynamo pickup without resetting Ratchet at a checkpoint. It fires
from the flower bank, crosses both raised platforms, clears enemies on
the facility bank, and activates checkpoint 258 before earning item 36.
The v1.01 and v2.00 exact and elapsed logs each match all 19 ordered
milestones and reach all 70 route steps with zero recoveries. See
`work/handheld/qa-continuous-routes/oozla-complete-*/`.
An enemy could block the first takeoff on a repeat run. The revised route
fires on the approach and passes the full replay on v1.01 with elapsed
timing and v2.00 with exact timing. See
`work/handheld/qa-continuous-routes/oozla-first-bank-*/`.

All 27 v2.00 entries passed the 4,200-tick rerun with 784 frames. See
`work/handheld/qa-continuous-routes/entry-early-v200/` and
`work/handheld/qa-continuous-routes/entry-late-v200/`.

## Arena terrain and magnetic camera

- A matched first-wave Maktar capture reproduced the arena holes only
  with the baked occlusion mask. Projecting the authored triangle meshes
  and cell 1661's mask reproduced the holes independently of the renderer.
  The arena chunk now lets the regular frustum and LOD tests select terrain.
  The resort retains its mapped occlusion after both entry and exit, and
  ties and mobys keep using the mask. See
  `work/handheld/qa-maktar-route/arena-occlusion-candidate-comparison.png`.
- Maktar and Joba now select their arena wave tables using the detected
  disc revision. The disc-backed test checks every challenge's wave count
  and both first-wave descriptors. In the Maktar replay, both discs
  released the first gladiators onto the floor after the welcome scene.
  The previous v1.01 build entered the combat state without spawning them.
  See `work/handheld/qa-maktar-route/arena-wave-revision-fixed-*/`.
  The Joba replay enters from the arena desk and observes the first
  fighter on the arena floor.
  See `work/handheld/qa-continuous-routes/joba-official-v101/`.
- After the Boldan walkway rotated, the old camera sat 4.69 world units
  behind its surface in a stable pose. The corrected camera sat 2.00 units
  on Ratchet's side at the same point. Ordinary and sphere-gravity traces
  were identical in the paired controls. See
  `work/handheld/qa-ground-stable-triage/magnetic-camera.md`.

The Museum's noncollidable weapon exhibit blocked the ordinary follow
camera at a reproducible idle pose. A camera-only query now uses the
exhibit's authored triangles. The corrected replay passes the camera
distance assertion on both discs. The old v2.00 build fails it at the
same position. The perpendicular view remains a matching control. See
`work/handheld/qa-continuous-routes/museum-*/`.

Joba's first-wave replay originally flagged two fully covered frames.
The capture now records the authored fade and wipe separately from the
gameplay mode. The replay passes with both frames retained in the evidence
and zero image flags. See `work/handheld/qa-continuous-routes/joba-fade-v101/`.

The Aranos prison director can switch to Clank across a wall just after
the follow camera resets at Ratchet's spawn. The follow camera now checks
the new body against the old eye when a body switch and teleport happen
together. The replay deliberately falls into lava, then checks the first
playable Clank view within eight ticks of recovery. The corrected eye is
3.33 units away at the first recovered view. The old eye is 7.21 units
away through the wall at the equivalent point. See
`work/handheld/qa-continuous-routes/aranos-*/`.

The v1.01 arena prompt, round counter, challenge name, and checkpoint
banner resolve their shared code-selected text IDs through the disc
revision. Authored IDs still use raw lookup. Earlier tests exercised the
overlapping Heli-Pack and vendor message IDs on both disc revisions.
See `work/handheld/qa-maktar-route/arena-text-candidate-*/` and
`work/handheld/qa-maktar-route/checkpoint-banner-fixed-*/`.

## Notak water-grid timing

The v1.01 Notak entry timed out on the desktop hardware and software
renderers. Samples of the main thread repeatedly landed in the water
grid's mask-clearing loop. The old group address read unrelated overlay
bytes as a patch count. The loader now selects each of the five
liquid-grid tables by disc revision and bounds each update to the
decoded records. Disc-backed tests check records, counts, masks and
surface height at all five sites. The corrected Notak entry passes the
600-tick replay on both revisions with exact and elapsed timing. See
`work/handheld/qa-continuous-routes/notak-water-fixed-*/`.

## Latest sweep and handheld queue

Local entry checks covered all 27 level slots on both NTSC-U revisions.
The v1.01 Notak rerun passed the full 4,200-tick entry after the fix. All
five liquid-grid levels passed that budget on both revisions. The 16
targeted v2.00 replays passed and captured 578 images with zero image
flags. The Aranos prison replay includes one planned recovery. See the
`entry-*`, `notak-v101-full`, `water-sites-*` and `final-branches-*`
reports under `work/handheld/qa-continuous-routes/`.

The ARM image from `f7fb0f45` passed the pinned MuOS ABI and Cortex-A53
loader checks. The running MuOS watcher has the 43 entry and route cases
queued at 640×480, followed by the unvisited checkpoint sweep. It starts
when the enrolled handheld is reachable and idle. No native case had
started at promotion. See `work/handheld/qa-arm-water-grid/`,
`work/handheld/qa-device-water-grid/suite.json` and
`work/handheld/qa-handheld-water-grid-queue.log`.

## Route extensions and shared fixes

- The opening Aranos replay starts with the authored scene, climbs the
  first ladder, and reaches the second checkpoint via both lifts. On the old
  build the collision remained usable while the ladder vanished. A dormant
  prop batch retains its index selection after the mesh handle is suspended.
  Visibility now follows that selection directly, allowing every returning
  prop batch to wake. The report requires three separate illuminated rungs
  in two approach views. The old build fails that assertion, and the
  corrected build passes it with both batching and dormancy enabled.
- Endako's pull entered the hooked state while the target actor remained
  unmarked and its bridge stayed closed. The shared Swingshot transition
  now sets the target's hook bit. Both discs replay the two anchors, bridge
  crossing and transporter arrival. The same fix topples the Snivelak post
  and preserves the opening sequence of Joba's drawbridge.
- The Oozla swamp replay continues beyond Dynamo acquisition to the first
  lift and onto the upper floor. A separate replay starts at the pickup
  approach, collects the Dynamo through its scene, and tests each lift and
  conveyor transfer to the far facility floor.
- A guided pad step can continue through an Electrolyzer board. The Endako
  board replay solves the nine authored paths and verifies the return to
  normal controls. It starts with the Electrolyzer available, modeling the
  item earned at Maktar's arena.
- Barlow's bike now observes the repaired console's hook bit. The shared
  mount and exit use their authored terrain chunks and reset the camera and
  movement history at the warp. The bike excludes Ratchet's own collision
  while he rides. Both Barlow and Joba now drive through the first straight
  without immediately crashing into the rider.
- Tabora's authored arrival replay uses the carried Heli-Pack and Lancer
  and crosses the canyon as far as the upper platforms. The local
  frame-exact continuation on both discs completes all 50 steps through
  the OmniWrench 10000 scene and resumes movement without recoveries.
  Elapsed-clock probes found timing-sensitive jumps past the upper walkway.
  Evidence lives under `work/handheld/qa-tabora-route/`.

The paired opening and route evidence is under
`work/handheld/qa-aranos-progression/`. The Endako and Oozla route probes are
under `work/handheld/qa-endako-objective/` and `work/handheld/qa-oozla-next/`.
The hoverbike controls are under `work/handheld/qa-barlow-route/`.

Both revisions passed the 27-entry rerun at 640×480 after the shared
prop visibility change, with 718 captures and no blank-frame or missing
texture flags. The first native MuOS pass has started on the v2.00 disc.
It verifies the staged ARM image identity and saves a receipt for each
case and its return to the menu.

The 27 native level entries passed with 1,210 captures and 27 clean
returns to MuOS. The image report flagged two Museum views and a Smolg
view. The Smolg shot shows Ratchet falling below the platforms. Its
archived camera frustum contains zero terrain triangles, while the
neighboring platform and recovery views contain thousands.

Both Museum views reproduce on both discs with the camera behind the
weapon exhibit. The camera's aim point is within the exhibit's bounding
box in these poses. The bounds test now accepts those overlapping
segments, so the exhibit's rendered triangles determine camera clearance.
The corrected views show the hall, and the earlier outside-exhibit and
Boldan magnetic camera controls still pass. See
`work/handheld/qa-museum-followup/` and `work/handheld/qa-smolg-fall/`.

## Native capture transfer and Dynamo replay

The long Oozla route produced 180 frames and a 9.2 MB gameplay log. Its
earliest assertions use the first gameplay ticks, while the PortMaster
benchmark normally prints the last 2 MiB. The private QA launcher now
collects the full log. Compressed archives carry the logs and captures.
The optional MTP transfer uses the USB cable for those archives and the
ARM image, with SSH still controlling the MuOS handoff. The checked image
is mounted in RAM for each test session.

The full swamp-to-lift route completed all 78 steps on MuOS. The shorter
Dynamo replay touched both flower platforms and the facility bank, then
its timed input steered toward the swamp before activating the checkpoint.
It now reuses the grounded portion of the longer route from the checkpoint
lily through the pickup. Both disc revisions passed the updated assertions
with the frame-exact and elapsed clocks. The native rerun earned the Dynamo
and returned to MuOS with 86 frames. See
`work/handheld/qa-device-museum-fix-routes/` and
`work/handheld/qa-oozla-next/shared-route-*/`.

All 23 directed replays on the Museum-fix image passed after that rerun.
They produced 1,210 frames and 23 verified returns to MuOS. All three Museum
camera cases passed on the Mali GLES renderer. The normal, fixed 640×480
ARM engine update from the same source passed the pinned MuOS ABI audit and
Cortex-A53 loader checks in `work/handheld/arm-museum-release/`. The updater's
dry run against the installed port selected the executable as the sole change.

The native checkpoint sweep on the same image completed all 92 selected
starts across 19 levels, with 614 captures and 92 verified returns to
MuOS. It resumed from saved cases after the SSH connection dropped at
Tabora. The one image flag was Notak checkpoint 317 at tick 516. The
trace records underwater swimming, and the frame shows Ratchet and his
bubbles below the surface.

Five checkpoint surveys recorded limited movement. Authored scenes used
most of the Endako 215, Tabora 156 and Boldan 321 budgets. Clank recovered
from the lava twice at Aranos 198, and the Grelbin 104 controller reached
the same metal divider as the local case. The longer scene and authored
route checks are recorded above. The native pass has 143 verified cases
and 3,038 captures across the entry, scripted and checkpoint reports.
See `work/handheld/qa-device-museum-fix-checkpoints/summary.json` for the
checkpoint cases and `work/handheld/qa-device-museum-fix-routes/summary.json`
for the scripted replays.

## Progression audit

The original sweep measured level loads, movement, checkpoint coverage and a
short list of supplied milestones. A test could finish at the top of the
Maktar west lift without boarding the taxi. The east route through the
InspectorBot's second door had no controller replay. The native QA receipt
identified the staged executable. The last installed executable receipt
belonged to an older revision without the west lift controller.

Use original walkthroughs to plan the journey from the ship to each objective,
and use the disc mission table to keep an independent list of objectives the
journey still needs to reach. The Maktar walkthrough describes two different
trips from the ship. The west route continues across
the lift and taxi toward the arena. The east route leads through the security
doors toward the Jamming Array. Each step in either route uses ordinary
movement, controller interactions, or a wait for observed gameplay state.
Validate an interaction at the destination it makes usable. Save images from
both sides of the interaction so a working collision route can also be checked
for missing geometry. [Maktar walkthrough](https://lisashea.com/gaming/w/rc2/rc2walk_4.html)

A continuous journey starts from Aranos with the original equipment, accepts
scenes and menus, and retains earned items and story flags between levels.
The runner can also test individual legs at their original level entry. This
uses disposable carried equipment where the story calls for it. Pair new gate
conditions with the older build to verify that the same replay exposes a
regression. When a route stops, record the first unmet gate and compare its
input, location, actor state and images with the reference before classifying
it as a game bug.

The campaign report reads the mission table for the loaded disc revision. It
records completions observed during play and identifies unfinished rows and
rows awaiting a usable completion condition. It labels objectives reached after
a live correction in the same run, even if Ratchet goes on to finish the
mission. A sequence of passing entry,
checkpoint and isolated route cases leaves campaign coverage open. The audit
passes when one uninterrupted journey from Aranos witnesses all catalogue
objectives. See the [running recipe](../../.agents/skills/rerac2-level-exploration/references/running.md#campaign-journey)
for commands and the route grammar.

The v1.01 and v2.00 local Maktar replays passed the same 640×480 route checks.
The west route ran all 25 steps and reached the far taxi dock. The east route
ran all 53 steps, including the two security pads, both upper doors, and the
walk from the ladder through the upper doorway. There were no recoveries.
The Maktar east case supplies the Tractor Beam normally brought from Oozla.

The control uses the same controller and restores the older lift and
slingshot behavior. It timed out at the lift's upper landing with Ratchet
still on the lower dock and at the upper security door with the bot still in
midair. The reports record the first failing gates and their images. The
v2.00 results are under `work/handheld/qa-maktar-progression-dec09/` in
`control-v200/` and `maktar-verified-v200/`. The v1.01 run is in
`commit-v101/`.

The clean Aranos opening journey passes 32 controller steps and records the
Protopet encounter as a completed objective. The campaign audit still reports
67 observable objectives unreached and seven rows awaiting a completion
witness. The isolated Aranos-to-Oozla replay confirms normal level travel
from the exit approach. See `aranos-opening-v200/` and
`cross-section-current-v200/` in the same evidence directory.

The production candidate in `arm-update/` passes the pinned MuOS ABI and
Cortex-A53 loader checks. Against the last recorded installed candidate's
manifest, only the executable needs replacement.

A follow-up QA build reused the same mounted Cargo target directory as the
historical control. The actor trace showed that it had linked the control's
gameplay crate. Rebuild the swapped gameplay crate before taking another
result, or use separate target directories for the candidate and control.

The broader regression sample covers the Aranos-to-Oozla transition, the
Dynamo pickup, the Endako Electrolyzer board, the Barlow hoverbike start
and the Tabora canyon. The first Tabora run reached the last climb as its
test budget expired. The repeat with time for the opening scenes reached
the upper platform. Both attempts retain their evidence in
`cross-section-current-v200/` and `tabora-canyon-budget-v200/`.

The updated east route waits for the moving bot to enter Tractor Beam
range and approaches the first pressure pad in a straight line. It passed
all 56 steps with the frame-exact clock on v1.01 and v2.00. The elapsed
clock passed the west crossing. In the latest east elapsed pilot,
a group of enemies surrounded Ratchet before the first security
door. The captured frame identifies where the route needs an explicit
combat sequence. See `east-aligned-exact-v200/`, `east-aligned-exact-v101/`,
`maktar-elapsed-v200/`, and `east-aligned-elapsed-v200/`.

## Barlow's Bomb Glove and return to Maktar

`barlow-native-tribesmen` verified the bridge, the Gadgetron cutscene and
the return of control. Its last gate preceded the shop transaction.
`barlow-thermanator-purchase` exercised the engineer's story reward and
`barlow-factory-through-feltzin` exercised an onward flight. The Maktar
entry and Wupash cases covered direct loading and the first arrival. The
recorded cases did not buy the Bomb Glove, test its use, or return from Barlow
to Maktar with audio enabled.

On the v2.00 reference, the Gadgetron transaction granted item 12 and
debited 1,000 bolts. The engine then rejected item `0x0c` because it had no
hand row. Reselecting the glove after drawing the wrench exposed a second
equip error. Selection compared against the remembered weapon even while
the wrench was in hand.

The handheld incident log recorded level 4 leaving for level 2 and Maktar's
world finishing preparation. Weston cleanup hid the engine's exit status.
The desktop baseline completed the trip with memory available. Capping the
heap at 780 MiB during the local destination load reproduced an abort in
`MusicTrack::from_vag` while the loader held the full 42 MiB Maktar audio
archive beside the parsed tracks and the outgoing level. The per-stream
reader loaded all 235 streams and reached gameplay in the same constrained
replay. The retained handheld log has no kernel or allocator exit reason.

The focused cases use a disposable Barlow start and the authored vendor and
ship controls. Run them through the [release replay checks](../../.agents/skills/rerac2-level-exploration/references/running.md#coverage-and-focused-replays).
