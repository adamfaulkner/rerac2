---
name: rerac2-level-exploration
description: Play through ReRAC2 levels with the immortal QA controller, find progression or movement failures, and reproduce them with captured evidence. Use for autonomous gameplay QA, including RG40XX H sweeps and poorly located player reports.
---

Use the QA build and runners in [Running the sweep](references/running.md). Start the survey from authored level entries. Explore through the game's controller input, and record where the run reaches, what it interacts with, and where progress stops. See the [QA plan and baseline](../../../docs/plan/immortal-qa.md) for route coverage and known reproductions.

- Run each level entry and the available branch cases. Begin with short cases to verify loading, controls, capture, and telemetry. Increase the budget for actual exploration.
- Read each case's events. Use visited three-dimensional cells and checkpoint, variant, and mission changes to measure progress. An entry event alone confirms only loading. Identify the last reached checkpoint and the uncovered portion of each route.
- For progression QA, use the [campaign journey](references/running.md#campaign-journey) recipe. Drive one fresh campaign from Aranos with earned inventory and normal travel. Require the native outcome of each mission and cross beyond each gate. Use the authored objective audit to track every mission and playable location.
- Author long routes with a live feed. Use the failing step, capture, actor trace and nearby collision to develop a focused branch. Treat objectives reached after live corrections as exploration evidence. Run the corrected sequence again from its start without corrections before accepting it. Keep focused passes as regression cases and link them into the continuous journey as preceding legs become playable.
- For mandatory movement mechanics, replay the same approach with neutral and opposing raw stick inputs applied after the mechanic starts. Measure the resulting movement during the action, then verify a safe landing and continued progress in a separate route. Live route corrections and precisely aligned takeoffs can cross a gap even when airborne steering is broken.
- Exercise the buttons on level-specific help panels and views. Capture their opening and closing, confirm help stays dismissed, and continue playing after closing a view.
- When a gadget puzzle fails after equipping the gadget, trace the actual hand class and the target’s state before adjusting the route. For a lift or a new walkable surface, check where Ratchet is grounded after the actor changes state.
- Release the controls before a scripted body change. Witness the triggering actor and then check the location where control returns. On Yeedil, the final Receiver Bot switch raises the Swingshot targets and returns control to Ratchet before the bot’s timer expires.
- Use `RC_QA_STARTING_BOLTS` in a scoped vendor replay when the route needs a purchase balance. Drive the seller interaction through normal controller input and verify the debit and authored reward. The campaign audit treats these runs as focused coverage.
- In Snivelak, use the `turret` route step to aim the mounted gun and fire through normal controller input. Check that the mech loses health, changes phase, and destroys the turret before continuing to another rooftop. Require Angela’s rescue outcome for mission completion.
- For elevated enemies, use `shoot` from a safe firing position with a loaded weapon, then verify the authored defeat and the transition that follows. The Endako and Siberius gunship cases use the Heavy Lancer and first-person controls.
- Use the [visual triage skill](../rerac2-visual-triage/SKILL.md) to inspect the route's appearance and classify candidate findings.
- Complete the local campaign pass before testing on the RG40XX H. On the handheld, check that MuOS has the screen, then use the staged QA image and wait for the handoff receipt. A staged run verifies the recorded image hash. For a shipped-build regression, identify the installed executable as well. A busy or unreachable device leaves the pending cases ready to resume. Use the device's own extracted data and temporary test state.

Report what the run actually reached and provide a short replay for each confirmed failure. If a route needs authored inputs, describe the next obstacle by its location and required action.
