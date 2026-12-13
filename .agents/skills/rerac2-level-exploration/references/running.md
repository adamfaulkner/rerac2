# Running the ReRAC2 QA sweep

The QA feature adds a controller that probes nearby collision, prefers unvisited
ground, and periodically surveys the surroundings. Ratchet ignores combat
damage. An otherwise fatal fall restores the checkpoint and emits a recovery
event. Ship cases use flight controls. The controller presses Cross when
Ratchet or Clank is hanging from a ledge. An input script can drive authored encounters
directly. Each run uses disposable settings and saves.

## Local pilot

Use the verified NTSC-U v2.00 extraction of the disc used on the RG40XX H
for every QA replay and regression sweep.

Use the dedicated Podman environment from the repository workflow. Build with
`cargo dev-build --features rg40xxh,qa --locked`. Run inside the container:

```sh
LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=2 \
  python3 -B tools/handheld/qa.py local work/qa/local \
    --data work/render-validation/data-v200 --levels 0-26 --branches \
    --frame-exact --offscreen --jobs 3
python3 -B tools/handheld/qa.py report work/qa/local
```

Level-entry cases default to 6,500 game ticks. Scripted replays have their
own budgets based on input and milestone timing. Pass `--ticks` to cap them. Use
`--levels 0-1,5,22,25 --ticks 1280` without `--branches` for a short entry
pilot. The exact-tick survey batches four simulation ticks per rendered
frame. Use `--ticks-per-frame 1` to isolate the timing of a visual finding.
Use `--offscreen` with `--ticks-per-frame 12` for reconnaissance and routes
that pass at that cadence. Keep timing-sensitive routes at the default four
ticks per frame. The Tabora lava jump is sensitive to this change.
The handheld runs on the real game clock. For a milestone sampled from a
rendered view, bound it to the interval after the relevant button press and
before the next action. The Maktar help and overview replay checks both the
visible state and the restored camera within those intervals. The temporal
review allows up to eight ticks between device captures while still requiring
a stationary camera. Local surveys retain the four-tick spacing limit.

For a cadence comparison, keep the build, game data, starting state and
controller samples identical. Use a `pad` step for a short fixed input window
and change `--ticks-per-frame` between runs. Inspect the effective cadence in
each case's environment because some named routes set `RC_DUMP_TICKS`. Trace
the acting mobys with `RC_MOBY_TRACE_EVERY=1` and compare state, position,
health and mission gates at the same simulation ticks. Dobbo's first differing
drone position preceded the first player position difference by hundreds of
ticks. Record how long the fixed input lasted if a guided route takes over.

Use `--offscreen` to give parallel workers private render targets. Their
640×480 captures include the handheld presentation shader. The runner gives
each case its own log and capture directory and records the offscreen mode in
`local-build.json`. Use the isolated Wayland display for regressions that need
a real window. Run wall-clock performance measurements alone. A continuous
journey and a physical handheld play one case at a time.

For faster local route authoring on a host with a supported GPU, pass its
render node to the rootless Podman container, for example
`--device /dev/dri/renderD128`. Run the same offscreen invocation with
`LIBGL_ALWAYS_SOFTWARE` unset and check `AdapterInfo` in each `game.log`.
On the Radeon RX 5700 XT, the three-case comparison produced the same route
telemetry with both adapters. Use the same adapter for paired pixel checks.

## Campaign journey

Base the main path and branches on the original game's objectives and route.
Read the disc's mission catalogue in every run so a missing route, disabled
feature, or undiscovered objective stays visible. On a new level, read an
original walkthrough for the route to each goal. Use the authored geometry and
actor placements to translate the route to controller inputs. Exercise each
branch until the outcome is usable in play. For example, let a lift arrive
and walk off it, or launch the bot, verify the upper doors open, and walk
through them. Keep captures of the approach, interaction, and exit for visual
review.

A journey file in `tools/handheld/qa_routes/` contains semicolon-separated
steps with optional `#` comments. It runs in one process with normal scenes,
travel, checkpoints, and inventory. Start at Aranos for continuous campaign
evidence. An isolated later start may supply the loadout brought to that level.
For a focused rail case, carried item 20 enables the Grind Boots. Require a
grind state beyond the entry before checking the route's reward.
Reuse such a leg in the journey once the preceding leg reaches its entry with
the same loadout. Put `include filename.txt` on its own line to reuse a nearby
route file. The case records the expanded route.

| Step | Behavior |
| --- | --- |
| `walk x y z [hold CIRCLE]`, `jump x y z [radius]`, `face yaw` | Drive the normal stick and buttons. Angles use radians. |
| `walk-surface x y z [hold CIRCLE]` | Walk along a magnetic wall or gravity sphere using the camera and local surface tangent. Reach the destination in three dimensions. `walk-sphere` is an alias. |
| `run-sphere x y z` | Use full stick deflection along the same tangent for bounce-pad run-ups that need the incoming speed. Follow it with a grounded landing witness. |
| `aim LABEL TICKS actor-ahead CLASS PVAR_INDEX RANGE` | Turn toward the specified targetable actor once it comes in range and continue when Ratchet faces it. |
| `jump-surface x y z [RADIUS [high\|single\|long\|glide]]` | Jump along the local gravity tangent and require a supported landing near the destination in three dimensions. `jump-sphere` is an alias. |
| `jump x y z RADIUS high` | Hold Cross longer on takeoff and press it again later for the double jump. |
| `jump x y z RADIUS high hold CIRCLE` | Keep the Tractor Beam held while jumping and settling on the destination. |
| `jump x y z RADIUS single` | Use one Cross press when the first landing needs an immediate follow-up jump. |
| `jump x y z RADIUS long` | Take a running approach and press R1 immediately after Cross to use Clank's equipped pack for a long jump. |
| `jump x y z RADIUS glide` | Hold Cross on the second jump through the landing to glide with Clank's equipped pack. Use this for the final lava gap before Tabora's Glider pickup. |
| `walk x y z vault LOW_CLASSES slalom TALL_CLASS` | Jump over low moving obstacles and steer around tall obstacles with an authored open side. Use hexadecimal class IDs and join multiple low classes with `+`. The slalom is optional. |
| `pad SCRIPT`, `menu SCRIPT` | Run the controller script in play or in a menu respectively. |
| `wait LABEL TICKS playable LEVEL` | Confirm gameplay has started or resumed on that level. |
| `wait LABEL TICKS on-actor CLASS PVAR_INDEX` | Confirm Ratchet is standing on the named moving platform or ferry. Follow it with a dismount or another waypoint that proves the ride carried him. |
| `travel LABEL TICKS playable LEVEL` | Choose an unlocked destination with the galaxy map controls and wait until gameplay begins there. Open the galaxy map first. |
| `engage LABEL TICKS playable LEVEL` | Fly and fight using normal ship controls until gameplay starts at the destination. |
| `race LABEL TICKS actor CLASS PVAR_INDEX STATE` | Drive a mounted hoverbike with normal steering, throttle and boost until the named race state is reached. |
| `fight LABEL TICKS CLASSES item ID` | Approach and attack active enemies with the held weapon or wrench throw until the reward is granted. Join the hexadecimal enemy classes with `+`. |
| `fight-close LABEL TICKS CLASSES item ID` | Close within wrench swing range and tap Square until the reward is granted. Use it when enemies can keep a ranged attack from connecting. |
| `thermanator LABEL TICKS X Y Z frozen CLASS PLACEMENT` | Aim the equipped gadget from the current position and hold Circle when its arc finds the pool. Use `thawed` for the other outcome. The gate waits for the grid to finish changing. |
| `shoot LABEL TICKS HEX_CLASS PVAR_INDEX HEIGHT RANGE WITNESS` | Hold position and use L1, the right stick, and Circle to fire the equipped weapon at the specified actor. Set HEIGHT relative to the actor's origin, and use a positive maximum firing distance. Include a normal `wait` witness such as an actor state or planet unlock. |
| `electrolyze LABEL TICKS actor 0896 PVAR_INDEX 5` | Use normal controller presses to complete an open Electrolyzer board. Check the authored panel's solved state. |
| `hack LABEL TICKS actor 0b29 PVAR_INDEX 8` | Walk onto the Hacker panel and press Triangle before this step. The runner uses the left stick to solve the board. Follow with a check for the linked gate or mission flag. |
| `giant-fight LABEL TICKS CONDITION` | Fight in Damosel orbit with native stick and attack inputs until a witnessed phase or location. |
| `swim LABEL TICKS swim-at X Y Z RADIUS` | Use stick input and the dive or rise button to reach a point while swimming. |
| `swim-exit LABEL TICKS location X Y Z RADIUS` | Steer toward the exit and surface or jump. Require grounded movement at the destination. |
| `grab-ledge LABEL TICKS hanging X Y Z RADIUS` | Aim the jump toward the ledge using the current camera and wait for Ratchet to grab it. |
| `shimmy LABEL TICKS hanging X Y Z RADIUS` | Steer Ratchet along a grabbed ledge without pulling up. |
| `crane LABEL TICKS crane-at PVAR_INDEX X Y RADIUS` | Guide an active Endako crane with its normal camera-relative stick controls and wait for it to settle. Use a pad step to grab or release the load. |
| `turn-crank LABEL TICKS actor 0118 PVAR_INDEX 4` | Turn an engaged Jamming Array crank by walking around it until the crank reaches its finished state. |
| `wait LABEL TICKS location X Y Z RADIUS` | Confirm that the player character is alive and grounded at a destination reached by the interaction. |
| `wait LABEL TICKS rail-at RAIL_INDEX X Y Z RADIUS` | Confirm that Ratchet is grinding on the zero-based gameplay rail at the specified position. Use it before a timed jump or after a rail transfer. |
| `race LABEL TICKS bike-at LAPS X Y Z RADIUS` | Drive to a position during an active race after the specified number of completed laps. Use zero for the opening lap. This works as a `wait` witness after timed controller input. |
| `race-line LABEL TICKS bike-at LAPS X Y Z RADIUS` | Steer directly toward a position on the track with normal throttle and boost. Use it for a lane or pickup away from the course centreline. |
| `wait LABEL TICKS item ID`, `planet ID`, `flag ID`, `scene ID`, or `travel-menu` | Observe the outcome in game state. Integer IDs here are decimal. |
| `wait LABEL TICKS hand ITEM HEX_CLASS` | Require the requested item and its live model in Ratchet's hand during gameplay. |
| `wait LABEL TICKS ammo ITEM COUNT` | Require the expected ammo count after a purchase, shot or level change. |
| `wait LABEL TICKS ammo-at-most ITEM COUNT` | Check that ammo decreased when a continuous or burst weapon can consume several rounds. |
| `wait LABEL TICKS hero-state STATE` | Observe a live hero action by its decimal state ID. |
| `wait LABEL TICKS crystals COUNT` | Observe at least that many unspent crystals in Ratchet's inventory. |
| `wait LABEL TICKS flag-bit INDEX BIT` | Observe one bit of a shared progress byte. Bit numbers run from 0 to 7. |
| `wait LABEL TICKS actor HEX_CLASS PVAR_INDEX STATE` | Observe one authored actor when no mission flag covers the gate. Use the placement's parameter index. |
| `wait LABEL TICKS actors-near COUNT HEX_CLASS RADIUS` | Confirm the given number of live actors are within range of the player. Use it before leaving a bridge that companions still need to cross. |
| `wait LABEL TICKS actor-ahead HEX_CLASS PVAR_INDEX RANGE` | Let a moving target come within reach of the current aim before applying the next input. |
| `wait LABEL TICKS dynamo-lock HEX_CLASS PVAR_INDEX` | Wait for the held Dynamo to lock onto the specified actor before pressing Circle. |
| `wait LABEL TICKS tractor-lock HEX_CLASS PVAR_INDEX` | Verify the Tractor Beam is holding the specified actor after pressing Circle or moving with Circle held. |

When a menu closes, its remaining scripted inputs are discarded. Use a
grounded destination after the close to confirm that field controls returned.
The `endako-vendor-close` case leaves a scheduled input after Triangle and
checks that Ratchet can still walk away from the vendor.

Use the game's expected outcome to select the witness before running the route.
After a long pad sequence, check a durable result. For a placed actor that
disappears when destroyed, state 253 (0xfd) confirms its removal even if the
explosion has already finished. Follow an opened panel with a check for the
platform or door it controls.
At named gates the controller takes a capture, and a timeout records the first
missing outcome with the level, tick, coordinates, and screenshot. If it stops,
replay the smallest preceding section and compare the input and evidence
against a known working build or the original game. This distinguishes a
controller route error from a game regression. Run the complete journey again
after correcting either.

```sh
RERAC2_QA_HANDHELD=1 .devcontainer/with-validation-display.sh \
  python3 -B tools/handheld/qa.py local work/qa/maktar \
    --data work/render-validation/data-v200 --levels 2 --branches \
    --case maktar-west-dock --case maktar-east-security --objectives --frame-exact
python3 -B tools/handheld/qa.py report work/qa/maktar --check
python3 -B tools/handheld/qa.py report work/qa/maktar --objectives --check
```

The first check verifies the two requested routes. The second requires a
completion witness for every playable objective in the same successful
campaign from Aranos. `objective-coverage.json` lists the evidence from
continuous and isolated runs, pending route steps, and unreached
objectives. Yeedil's cut orbital battle remains visible as a catalogue row.
Any other row without a witness still blocks completion. Focused replays
may model an earned loadout or start near an encounter. An objective is
credited when it changes to complete during play. An objective already
complete at boot supplies context only.
The audit credits a passing replay only after its remaining route gates pass.
It still records objectives observed before a later failure so they can guide
the next replay.

Run independent planet cases with `--offscreen --frame-exact --jobs 3`
while the journey runs in its own process. Use a named case for each mission
and keep a continuous route for the travel, inventory and checkpoint handoffs.
Read the mission receipts across completed suites without rebuilding the
contact sheets:

```sh
python3 -B tools/handheld/qa.py objectives work/qa/campaign-audit \
  work/qa/early-missions work/qa/later-missions work/qa/journey
```

Use suites from the same executable or device image and the same extracted
data. Read the visual report for each suite to review its screenshots. Add
`--check` to the audit when the same journey must cover every objective and
every playable location.

Use `aranos-clank-lava-crossing` to verify the prison opening from its
authored entry. The case waits for the low lava cycle, crosses the southern
shelves, and checks that Clank climbs onto safe ground beyond the last jump.
The `aranos-clank-hammer-bot` case continues through the first barrier. It
frees the bot, rides the lift with it, uses the command ring, and checks
that Clank reaches the other side of the cleared doorway.

For a route with normal interplanetary travel, replace the level and case
selection with `--journey path/to/route.txt --ticks BUDGET`. To pilot an
isolated leg, add `--levels LEVEL` and, if needed, `--carried-items IDS`.
Keep a separate run directory for each executable and clock.
Run frame-exact while authoring, then repeat with the elapsed clock. Local
runs record executable and extracted data hashes in `local-build.json`.

For a named checkpoint case, `RC_QA_STARTING_PROGRESS` restores prerequisites
witnessed in earlier gameplay. Use comma-separated entries such as
`mission=3,scene=122,flag=41,planet=9`. Match the new objective, any debit or item grant,
and the return to play through normal input. Use the change in bolts between
progress events for a purchase so pickups along the route do not change the
expected price. The campaign audit counts these cases as focused coverage.

While authoring a long local journey, `--journey-feed DIRECTORY` pauses the
simulation at the end of each fragment. The `route_waiting` event records
the reached step count. Write the whole fragment to a temporary file in the
feed directory, then rename it to `<count>.txt`. Writing directly to the
watched path can briefly expose an empty file, which closes the run. Publish
an empty fragment when you intend to finish. Use a fresh feed directory and
set `--timeout` for the whole authoring session,
including time spent paused for edits. Follow the running `game.log` while
authoring. The report requires the end marker.

Use `--journey-retry` while authoring a route that takes time to replay. If a
step blocks, the game pauses and records `route_retry_waiting` with the step
index and attempt number. Atomically rename a new fragment to
`<index>.retry-<attempt>.txt` to replace the pending route from that index.
The accepted prefix remains in place. Follow the attempt number from the log
and renumber any future fragments after inserting or removing steps. The
report records the live correction as a failure. Assemble the accepted steps
and run them again from the original start to verify the route.
When the parser logs `route_feed_rejected` in retry mode, atomically replace
the same file with the corrected fragment. The simulation stays paused.

At a blocked step, read `pending_route` after the run exits, or match the
`route_blocked` or `route_miss` event to its captured view while the run is
paused. For a moving actor, set `RC_MOBY_TRACE` to its hexadecimal class and
`RC_MOBY_TRACE_EVERY` to the required cadence. Include its placement parameter
index and the state or field that should change. Actor trace ticks reset at
level entry. Match them to the view's `level_tick` before comparing them with
the journey's global `tick`. Use collision from the same terrain section
when figuring out a ledge, bridge, sphere or obstacle crossing.

Choose completion witnesses that capture the player's outcome. A finish
state confirms a race ended. First place or the awarded item confirms a win.
A bridge state confirms activation. Add a grounded location beyond the bridge
to prove the crossing. For an unlock followed by travel, record both the
unlock and when the destination becomes playable.

Use separate build targets for comparisons across source trees. If a
container mounts different checkouts at the same path and reuses its Cargo
target directory, force a rebuild of the crates whose source changed before
freezing an executable. Also record the linked source revision with the
executable hash.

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
controls before a longer sweep. Stage named regression cases on hardware
with `--branches --case NAME`. Keep local exact-clock journey results and
hardware case receipts with their respective build identities.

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

For a vendor weapon, check the debit, ownership and live hand model. Switch
away and reselect it through Quick Select, then require a projectile or other
gameplay effect and the expected ammo change. Carry the purchase through a
normal ship departure and check inventory and movement after landing. Include
both first visits and return flights in the destination matrix. An isolated
return can seed a prior visit with `RC_QA_STARTING_PROGRESS=visited=LEVEL`.

Run `barlow-gadgetron-return` for the combined path and `barlow-maktar-return`
to isolate the flight. Both enable audio. Keep at least one audio-enabled
return flight in the release checks on the installed handheld runtime, with
the reported renderer and a disposable save. Retain peak memory during
destination loading, the raw engine exit, and the launcher cleanup result
alongside the arrival and movement receipts. A flight whose engine exits
before the destination becomes playable fails the check.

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
The Maktar replays ride the dock lift, cross the west ladder, clear the guards
at the wall-jump shaft and enter the first arena wave through the welcome
scene. `jamming-array-full-mission` boards the shuttle from Maktar, operates
all six cranks and destroys all six transponders. It requires the native
mission completion, Barlow unlock, and field movement after the return.
The Joba arena replays earn the Gravity Boots in the first
challenge and observe the launch and magnetic landing in the second. Wait
for the challenge menu to open, then confirm it with a `menu` step. The
`joba-infiltrator` case uses close-range wrench swings on the upper wall,
earns the Infiltrator and returns to field controls outside the arena. The
fight controller aims and moves along the current surface on magnetic walls
and spherical terrain.
The `barlow-hoverbike-race` case collects turbo pickups, verifies first place, and returns to the Desert Rider for the Feltzin unlock. A standings screen also appears after a loss, so use the win flag and the mission completion event to verify the race.
The `barlow-final-hook-thermanator` case starts on the far ferry's bank,
holds the glide through the last Swingshot landing and jumps over the sill
into the frozen room. It verifies the seller scenes, the native objectives,
the 1,000-bolt debit and the item award in one replay.
`barlow-return-pools` continues through the thawed pool and submerged
corridor. Press Circle on the small platform to bring the Thermanator back
after swimming. Require the second pool to freeze, then cross the ice and
reach the upper ledge. `barlow-factory-through-feltzin` continues down the
factory lift, boards the ship, wins the cruiser assault, then opens the
galaxy map from the results screen and lands on Notak. This focused replay
starts with the Feltzin unlock earned in the separate hoverbike race.
The `damosel-freight-through-part` case rides the freight rails from the
entrance, including the upper gaps and the train roof. It jumps from the
helix to the first train, crosses the remaining moving trains and lands on
the reward deck. Require the native Hypnomatic objective and verify the
return teleporter carries Ratchet back to the ship. The pickup checkpoint
case covers collection separately from the rail crossing.

The `snivelak-turret-engagement` case follows the native introduction, uses
both bounce pads to mount a rooftop turret, and turns the turret toward the
hovering mech. Require a spawned missile and a drop in the mech's health after
Ratchet fires at it. The turret aims through the center of its script camera.
The Barlow hoverbike replay solves the repair board, times the launch
boost and steers through both narrow turns on each lap. It checks first
place, the Feltzin unlock and the return to field controls.
`barlow-native-tribesmen` clears the ambush and crosses the bridge to the
Gadgetron cutscene, which completes the mission.
`barlow-machinery-wheel` checks that a turning platform carries Ratchet
across and that he can walk on the upper dock after dismounting. Wait for
the wheel at the boarding and dismount positions before jumping.
`barlow-swingshot-ferry-summon` fires as soon as the Swingshot is equipped
and checks the second ferry’s departure and arrival at the near dock. It
confirms the ferry supports Ratchet during the return ride and verifies his
landing on the far bank. Trace both the Swingshot hand and the hook when
the animation hangs before a target moves.
`barlow-water-tunnel` follows the submerged turns using positions and depths
measured in play. It verifies swimming through the tube, a grounded landing
across the lip, and walking farther onto the dry path.
`barlow-upper-water-tunnel` starts after the following Swingshot crossing,
dives below the second pool, and verifies the dry run-up to the next swing.
`barlow-machinery-swing-transfer` waits for a platform at the boarding dock
with enough time left to jump. Use `wheel-dock` to check the position of a
platform and the remaining stop time, and `on-wheel` to check that one of
the wheel’s platforms supports Ratchet. `barlow-wheel-after-short-stop`
arrives near the end of a stop and waits for the next one. Both cases catch
the Swingshot anchor in midair and check the dry landing and onward walk.
`joba-hoverbike-course` uses separate
divider lines for each lap, takes the lower tunnel and clears the outer mine.
It checks the first-place flag, completed objective and Charge Boots award.
The Endako replay earns the Swingshot in the scene, crosses both anchors,
lowers the rooftop drawbridge, and takes the transporter to the lower city.
The `endako-clank-rescue` case starts on the upper walkway, crosses both
robot bridges, clears the sentries guarding the Micro Bot slot, and completes
the rescue through Ratchet's return to field controls.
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
The `feltzin-cruiser-assault` case selects the first mission from the
authored flight menu and fights through both waves. It requires Notak
to unlock and the game's cruiser assault objective to complete.
`feltzin-through-notak-wharf` also claims the reward, travels from the results
screen to Notak, equips the carried Thermanator through the gadget menu,
and completes the wharf objective.
`damosel-mothership-through-mapper` starts at the transformation pad and
uses local frame-exact mode with four ticks per rendered frame. It verifies
the destroyed core, reacquired ammunition, the game's mothership and moon
objectives, and control after the Mapper award. Timed attack windows in
this route still require the native defeat and return receipts.
The `hrugis-defense-carriers` case plays the native intro, selects the
first flight mission, and destroys the carriers. It requires Joba to unlock
and the game's disposal facility defense objective to complete. When a ship
fight stalls, compare the capital ships' health at pvar `0x400` and verify the
objective and destination unlock after the final kill.
The `gorn-capital-ship-assault` case requires the pilot to remain active
past the former reset, defeat the fleet, and unlock Snivelak through the
authored objective. Give it a 30-minute wall-clock timeout on the handheld.
Tabora starts at the authored arrival with the carried Heli-Pack and Lancer.
The replay crosses the canyon to the upper platforms. Its longer budget
includes the opening scenes. The local frame-exact comparison through the
wrench award is recorded in `work/handheld/qa-tabora-route/`.
The `tabora-crystal-trade-bridge` case starts below the surface lift with
carried weapons. It collects ten crystals, returns across the western
bridge, pays the Mystic, and requires the authored objective and return
to field controls after the repair scene.
The `dobbo-repair-generator` case clears the gunship before launching,
flies through both tunnel turns, and lands at the generator. It solves the
Electrolyzer panel and requires the authored repair objective to complete.
Use the default four ticks per rendered frame for this flight replay.
The `dobbo-pause-swingshot` case opens the pause screen with Start, equips the
Swingshot from Gadgets, and returns to field controls. Use a `pad` step to open
the pause screen and a `menu` step for the controls inside it.
A `menu` step whose screen never opens reports `menu-did-not-open` after
1,800 simulation ticks. A live route can then retry that step. The capture
at the blocked step shows the mode and view left by the opening input.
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
