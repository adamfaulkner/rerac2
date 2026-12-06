# Running the ReRAC2 QA sweep

The QA feature adds a controller that probes nearby collision, prefers unvisited
ground, and periodically surveys the surroundings. Ratchet ignores combat
damage. An otherwise fatal fall restores the checkpoint and emits a recovery
event. Ship cases use flight controls. An input script overrides the controller
for authored encounters. Each run uses disposable settings and saves.

## Local pilot

Use the dedicated Podman environment from the repository workflow. Build with
`cargo dev-build --features rg40xxh,qa --locked`. Run inside the container:

```sh
RERAC2_QA_HANDHELD=1 .devcontainer/with-validation-display.sh \
  python3 -B tools/handheld/qa.py local work/qa/local \
    --data work/render-validation/data-v200 --levels 0-26 --branches --frame-exact
python3 -B tools/handheld/qa.py report work/qa/local
```

The default budget is 5,400 game ticks for each case. Use `--levels 0-1,5,22,25`
and `--ticks 1280` for a short pilot. Run the two disc revisions into different
output directories. The exact-tick survey batches four simulation ticks per
rendered frame. Use `--ticks-per-frame 1` to isolate the timing of a visual
finding. The handheld runs on the real game clock.

## Handheld

Build the engine with the existing pinned ARM container and
`RERAC2_ARM_QA=1 tools/handheld/build-arm.sh --engine-only <candidate>`. Make the
engine cache with `tools/handheld/pack-engine-cache.py` and extract its
`engine.squashfs` entry for the runner. Use the enrolled SSH command from the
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

## Coverage and focused replays

The initial suite surveys all 27 WAD entries, the Aranos-to-Oozla trip, and two
Oozla branches. Use a level's checkpoints as branch starts where gates, races,
puzzles, or bosses block discovery. Add a branch in
`tools/handheld/qa.py` with a starting position, optional controller script or
waypoints, and expected level entries. Positions are game-space coordinates.
Use `RC_QA_CAPTURE_EVERY` for short dense capture intervals around a symptom.

For any level where the opening scenes consume the budget, keep the scene
captures and run that level again with `--gameplay-only` in a fresh directory.

Collect a gameplay frame on each side of a suspected freeze or disappearance,
and keep the case, game log, result, and device receipt together. The case budget
ends the exploration even if an interaction needs more inputs. Report the
unreached route or objective so the next run can start there.
