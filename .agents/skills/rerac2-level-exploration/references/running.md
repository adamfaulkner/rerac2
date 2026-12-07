# Running the ReRAC2 QA sweep

The QA feature adds a controller that probes nearby collision, prefers unvisited
ground, and periodically surveys the surroundings. Ratchet ignores combat
damage. An otherwise fatal fall restores the checkpoint and emits a recovery
event. Ship cases use flight controls. The controller presses Cross when
Ratchet is hanging from a ledge. An input script can drive authored encounters
directly. Each run uses disposable settings and saves.

## Local pilot

Use the dedicated Podman environment from the repository workflow. Build with
`cargo dev-build --features rg40xxh,qa --locked`. Run inside the container:

```sh
RERAC2_QA_HANDHELD=1 .devcontainer/with-validation-display.sh \
  python3 -B tools/handheld/qa.py local work/qa/local \
    --data work/render-validation/data-v200 --levels 0-26 --branches --frame-exact
python3 -B tools/handheld/qa.py report work/qa/local
```

Level-entry cases default to 6,500 game ticks. Scripted replays have their
own budgets based on input and milestone timing. Pass `--ticks` to cap them. Use
`--levels 0-1,5,22,25 --ticks 1280` without `--branches` for a short entry pilot. Run disc revisions
into different output directories. The exact-tick survey batches four simulation ticks per
rendered frame. Use `--ticks-per-frame 1` to isolate the timing of a visual
finding. The handheld runs on the real game clock.

## Handheld

Build the engine with the existing pinned ARM container and
`RERAC2_ARM_QA=1 tools/handheld/build-arm.sh --engine-only <candidate>`. Make the
standalone image with
`tools/handheld/pack-engine-cache.py --squashfs-only <candidate> <image.squashfs>`.
Use the enrolled SSH command from the
handheld workflow and the original ReRAC checkout's shared
`tools/handheld/src/muos_app_run.py`.

```sh
python3 -B tools/handheld/qa.py handheld work/qa/device \
  --image "$qa_image" --ssh-command "$device_ssh" \
  --handoff-source "$rerac/tools/handheld/src/muos_app_run.py" --branches --wait-for-device 300
python3 -B tools/handheld/qa.py report work/qa/device
```

The runner reuses the installed PortMaster runtime and stages a separate QA
engine in RAM. Device receipts record the executable identity and whether
control returned to MuOS. Resume in the same directory to reuse completed
cases. A short initial run on levels 0, 1 and 25 exercises ground and ship
controls before a longer sweep.

When the handheld is already connected through KDE's USB MTP support, use
`kioclient ls mtp:/` to identify it and pass `--mtp-root mtp:/RG40XX-H/SD2`.
The runner keeps SSH for MuOS control. It uses temporary SD2 space to transfer
the image and capture archives over USB, and mounts the verified image in RAM.
Keep the complete game log with the captures so ordered assertions can see
events from the beginning of long routes.

## Coverage and focused replays

The suite surveys all 27 WAD entries and exercises authored route sections.
After an entry survey, run a fresh `local` or `handheld` pass
with `--checkpoints-from <entry-run>`. This uses the same game data and starts
short exploratory cases at unvisited authored checkpoint locations. The QA
engine loads the checkpoint's authored terrain section before gameplay. These
cases cover the area around each checkpoint. The entry survey and authored routes
provide evidence of which checkpoints Ratchet reached through his controls.
For a focused replay, pass `--case <name>` from the report in a fresh directory,
using the same `--checkpoints-from` input if the case starts at a checkpoint.
Repeat the flag to replay several named cases. Include `--branches` for an
authored route case.

For gates, races, puzzles and bosses, add a branch in `tools/handheld/qa.py`
with a starting position, pad script or waypoints, expected level entries and
ordered milestones. Use actual play events for the milestones. The Oozla
ambush case checks two different visible struggle poses, then the scientist's
reaction and dive. The swamp rescue checks treading water, the approach and
the dive, crosses the floating platforms and north shelf, and reaches the
flower bank through checkpoint 259. It defeats the flower, crosses the
platforms, activates checkpoint 258, earns the Dynamo, and rides the first
lift. The shorter Dynamo replay isolates the encounter from the checkpoint's
respawn lily. The Dynamo gates replay starts at the pickup and uses the earned
gadget to ride the lifts and cross all three conveyors.
The wrench replay holds R1
throughout three presses of Square and checks every launch, return and catch.
The Maktar replays ride the dock lift and enter the first arena wave through
the welcome scene. The Joba replay observes the first active fighter.
The Barlow hoverbike replay solves the repair board, then Barlow and Joba
both check track loading, the countdown and motion down the first straight.
The Endako replay earns the Swingshot in the scene, crosses both anchors,
lowers the rooftop drawbridge, and takes the transporter to the lower city.
The Electrolyzer replay starts with the gadget earned on Maktar and checks
all nine paths and the return to field controls. The Boldan replays traverse the
magnetic walkway and check the camera from a steady pose after its rotation.
The Aranos prison replay deliberately falls into lava and checks Clank's
camera immediately after recovery.
The Grelbin replays verify
grounding and double-jumps after the south teleporter and on the cave stairs.
The Aranos opening replay uses the authored start and scene, rides the
first lift, climbs the ladder, fights across the bridge and rides the
second lift to the Protopet room checkpoint. Its report
requires the illuminated rungs in two independent approach captures.
The Aranos travel replay requires active gameplay after the arrival on Oozla.
Tabora starts at the authored arrival with the carried Heli-Pack and Lancer.
The replay crosses the canyon to the upper platforms. Its longer budget
includes the opening scenes. The local frame-exact comparison through the
wrench award is recorded in `work/handheld/qa-tabora-route/`.
Positions are game-space coordinates. Use
`RC_QA_CAPTURE_EVERY` for short dense capture intervals around a symptom.
Set `RC_QA_CAPTURE_FROM` to start periodic captures at the relevant game
tick. Event-triggered captures still occur before that point.

Use `RC_QA_ROUTE` for narrow platforms or takeoffs sensitive to camera
direction. Separate `walk x y z`, `jump x y z [radius]` and `pad SCRIPT` steps with
semicolons. Write the takeoff as a walk step immediately before its jump.
The coordinates describe Ratchet's feet at each foothold. A jump issues
two Cross presses, steers using Ratchet's live position and camera direction,
and records a step only on supported ground at the destination. Use the
optional landing radius for the actual platform width. When a case includes
`RC_PLAY_SCRIPT`, the guided route takes over after the final scripted tick.
Use `pad SCRIPT` for aiming, weapon fire, and interactions between grounded
steps. It uses the same syntax as `RC_PLAY_SCRIPT` and starts at tick zero
when the route reaches that step. Its clock advances during gameplay and
on Electrolyzer boards. Walking and jumping wait for field controls.
Use a final neutral tick to wait for the interaction
before continuing. Verify the result with a game event or a grounded arrival.
Assert checkpoint activation separately when its trigger sits away from
the respawn position.

For any level where the opening scenes consume the budget, keep the scene
captures and run that level again with `--gameplay-only` in a fresh directory.

Collect a gameplay frame on each side of a suspected freeze or disappearance,
and keep the case, game log, result, and device receipt together. The case budget
ends the exploration even if an interaction needs more inputs. Report the
unreached route or objective so the next run can start there.
Gameplay views record Ratchet's local up, the camera height and distance, and
whether a fade or wipe covers the screen. Use `minimum` and `maximum` to
bound values on a matching milestone. The Boldan replay checks positive
height above the rotating wall. The Museum replay checks that the camera
pulls in when it would otherwise sit behind the exhibit. Its near and side
poses check triangle clearance with Ratchet already inside the model's bounds.
Use `report --check` for automated runs. A failed assertion or a case from
the recorded plan without a result makes the command fail. The report keeps
visual leads and incomplete exploratory routes available for review.
