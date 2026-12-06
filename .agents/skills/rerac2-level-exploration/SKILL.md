---
name: rerac2-level-exploration
description: Play through ReRAC2 levels with the immortal QA controller, find progression or movement failures, and reproduce them with captured evidence. Use for autonomous gameplay QA, including RG40XX H sweeps and poorly located player reports.
---

Use the QA build and runners in [Running the sweep](references/running.md). Start the survey from authored level entries. Explore through the game's controller input, and record where the run reaches, what it interacts with, and where progress stops. See the [QA plan and baseline](../../../docs/plan/immortal-qa.md) for route coverage and known reproductions.

- Run each level entry and the available branch cases. Begin with short cases to verify loading, controls, capture, and telemetry. Increase the budget for actual exploration.
- Read each case's events. Use visited three-dimensional cells and checkpoint, variant, and mission changes to measure progress. An entry event alone confirms only loading. Identify the last reached checkpoint and the uncovered portion of each route.
- Investigate stops with the preceding and following views. Try a short pad sequence for the obstacle, including the appropriate gadget or interaction where the route calls for it. Add the sequence or a reachable waypoint as a branch case. Preserve the original run and any resulting failure.
- Use the [visual triage skill](../rerac2-visual-triage/SKILL.md) to inspect the route's appearance and classify candidate findings.
- On the RG40XX H, check that MuOS has the screen, then use the staged QA image and wait for the handoff receipt. A busy or unreachable device leaves the pending cases ready to resume. Use the device's own extracted data and temporary test state.

Report what the run actually reached and provide a short replay for each confirmed failure. If a route needs authored inputs, describe the next obstacle by its location and required action.
