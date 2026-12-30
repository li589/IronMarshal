# Checkpoints

For sustained work, replace one concise current checkpoint; do not append a diary.
Record worktree/branch/HEAD, unmerged or dirty work, literal validation and coverage,
review/PR state, blockers/residuals, scope/authority amendments and next safe action.
Reconcile actual Git/process state on resumption.

At planned pauses finish operations and leave no merge or owned Cargo pending.
On an immediate stop, start no tests, investigation or cleanup; preserve work, stop
assigning workers and report ongoing operations. Never kill a compile or another
task's process. Describe incomplete work honestly; do not rerun checks to beautify
the handoff. Small completed tasks need only their final result.

## Active checkpoint (2026-12-31)

- Active: `D:/temp_desktop/Proj/IronMarshal-m2-diag`, local
  `feature/m2-diagnostic-overlay`, branched from `origin/main` `664b956350`.
  M2 diagnostic overlay work; uncommitted until the fast build check.
  Do not alter or push `main`; publishing requires user authority.
- Scope (ROADMAP M2): cheat panel Diagnostics tab (6th tab) toggles all
  seven read-only dev overlays and cycles the bot seat; new congestion
  heat (Ctrl+Shift+G) and bridge direction-lock status (D) overlays;
  per-unit route display is the existing O foot-path overlay, surfaced
  on the tab with a hint. Sim side adds only read-only accessors:
  `CongestionField::{width,height,density_at,contact_at,alpha_quarters,
  unit_count}`, `BridgeLockState::segment_views -> BridgeSegmentView`,
  `Simulation::congestion_state` (now pub). No sim/save/hash change;
  overlays default off.
- Validation: `vera20k-sim-pathfinding` 2 new tests pass; presentation
  `debug_overlays` 9 pass; leaf `cheat_panel` 19 pass; input
  `cheat_panel_runtime` 11 pass; `cargo check` root passes; clippy on
  touched crates clean; arch-guards only the 2 pre-existing main failures
  (`mutable_handouts...`, `object_pass_functions...`); KEPT_STATICS pin
  for debug_overlays bumped 1 -> 3. 14 language ini files updated.
- Pending: `fast` build of vera20k binary; in-game visual check;
  commit on the feature branch (PR needs authority).
- Next: verify the Diagnostics tab cards and G/D/I/U/O overlays in a
  skirmish, then open a PR against main.