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

- Completed: `D:/temp_desktop/Proj/IronMarshal-ai2x`, branch `feature/ai-2x-plan`
  (from `origin/main` `d43939a4be`), merged to `main` and pushed; worktree and
  branch removed. Engine still `3400e9e562` (untouched).
- Scope (Plan/Trigger architecture + human-like opening defaults):
  - `strategic/plan.rs` (new, pure/SDK-free, unit tested): `Doctrine`/`DOCTRINE`
    (defaults: open_bar_first=true Soviet, scout_dogs=1, dog_from=0,
    dog_until=6000, eco_ref_cap_on=true 25 cells/ref radius 28 max 5,
    harv_per_ref=4, resell_on=true, yuri_cap=false, take_sov_inf/yuri_harv/
    sov_train_order=true), `build_order` tables, `Trigger`/`PlanStep`/
    `PlanState`/`OPENING_PLAN`/`opening_dog_step`/`opening_phase`, rules
    (`harv_cap`, `train_harvester_target`, `resell_harvester_target`,
    `resell_max_harvesters`, `ref_cap_for_cells`, `ore_cells_for_max_cap`,
    `ore_scan_due`, `resell_eligible`), build arbiter `BuildIntent`/
    `choose_build`.
  - `economy/production.rs`: `kd_build` uses `plan::build_order` +
    `choose_build` (power > plan step > resell), resell via `resell_eligible`,
    ore survey paginated one page per visit (`kd_ore_survey_page` /
    `kd_ore_survey_step`, stops at 101 cells), opening phase sampling.
  - `operations/expedition.rs`: scout dog production via
    `opening_dog_step`; one designated dog walks public waypoints.
  - `runtime/mod.rs` calls `kd_ore_survey_step`; `runtime/state.rs` asserts
    plan slot constants; `runtime/doctrine_state.rs` new `KD_PLAN_PHASE`,
    `KD_ECO_SCAN_*`; `strategic/mod.rs` + `lib.rs` export `plan`.
  - Docs: `docs/ironmarshal/AI-2.0-ARCHITECTURE.md` rewritten to the layered
    design (WorldView/Trigger/Plan/Rule/Arbiter, next-round table);
    `AI-2.0-VALIDATION.md` sixth stage; `Achieve/BENCH.md` sixth round.
- Validation (Wasm `f332f5530c0b8178162ee0139708adbdc2453c8d8dd9e5e628620b7955251ccc`,
  49,216 bytes, logs `target/ai2x-lab/plan5` plus same-hash `plan4` for
  sov/amz13/roulette/death1): sov WIN 23395, all DRAW 40000, yuri DRAW 40000,
  amz1 WIN 27668, amz7 WIN 23438, amz13 WIN 25669, cut65 WIN 27032, death1
  DRAW 60000 (4/4 vs 3/4), death7 LOSS 55336, powdrkeg LOSS 32910, roulette
  WIN 43335 (4/4 vs 0/4); all stopped=no, audit=0, domains=0xf; ops max 415781
  (roulette seat, above 400k target but below 500k hard cap); resell=0 in all
  11 cells; flat120 no-bot ironmarshal_sim=0, final_hash=d1d94e344859438c.
  Unit tests: plan.rs 6/6, policy.rs 3/3; `cargo build --locked --release` ok.
- Deployed: `target/playtest/Bots/IronMarshal.wasm` = f332f553 (backup
  IronMarshal.wasm.bak-6455e44d).
- Residuals: death7/powdrkeg regressions accepted per user direction and are
  the next battlefield-decision targets; roulette ops peak 415781; unit-order
  channel owner+lease, Once/While/Edge trigger semantics and map-profile
  openings not yet implemented.
- Next: unit command channel leases (defense/strike/squad/expedition) then
  battlefield decisions (wave commitment/reserve, defend-vs-attack tradeoff,
  target selection, composition response, stuck release/micro) to fix Death7
  and PowDrKeg; keep matrix no worse than this baseline per cell.
