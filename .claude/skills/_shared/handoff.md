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

- Completed: `D:/temp_desktop/Proj/IronMarshal-ai2x`, branch `feature/ai-2x-eco`
  (from `origin/main` `4ea0b6232e`), merged to `main` and pushed; worktree and
  branch removed. Engine still `3400e9e562` (untouched).
- Scope (human-like opening and economy management):
  - `economy/production.rs`: `KD_ECO_HARV_PER_REF=4` hard harvester cap per
    standing refinery (`refs*4` when refs>0, else 3; `kd_ref_count()` excludes
    a temporary resell refinery); `KD_ECO_RESELL_ON=true` build-sell fallback
    (building queue idle >=240f, money >=2000, refs at target, harvesters
    below the war-factory target -> `place_ex(REFINERY, yard, true)` beside the
    yard, sell once the free harvester spawns; log lines "resell refinery
    queued/sold"); `kd_yuri_mines()` counts YAREFN + SMIN + pending. Default-off
    ablation flags: `KD_OPEN_BAR_FIRST=false`, `KD_SCOUT_DOGS=0`
    (`KD_DOG_FROM=0`, `KD_DOG_UNTIL=6000`, single designated
    `KD_SCOUT_DOG_HANDLE`), ore-field refinery cap `KD_ECO_REF_CAP_ON=false`
    (25 cells/ref, radius 28, max 5), `KD_ECO_YURI_CAP=false`.
  - `economy/legacy.rs`: `place_ex(building, yard, resell)` returns the placed
    cell; resell refineries ring the yard instead of anchoring to ore.
  - `operations/expedition.rs` + `runtime/mod.rs`: scout dog production/move
    gated to Soviet (or `KD_SCOUT_ALL`), one designated scout dog walks public
    waypoints, extra garrison dogs stay home; `runtime/doctrine_state.rs` new
    KD_ECO_*/KD_RESELL_*/KD_SCOUT_DOG_HANDLE statics.
- Validation (Wasm `6455e44d788b8509c37ed53fc258476267a5ee7b4b67f9cc1230d82ab21b2290`,
  46,169 bytes, logs `target/ai2x-lab/r6`): identical to fourth stage on all 11
  cells: sov WIN 27233, all DRAW 40000, yuri DRAW 40000, amz1 WIN 32325,
  amz7 WIN 21348, amz13 WIN 25028, cut65 WIN 28289, death1 WIN 59288
  (4/4 vs 0/4), death7 DRAW 60000 (2/4 vs 4/4), powdrkeg DRAW 60000
  (1/4 vs 4/4), roulette WIN 58985 (4/4 vs 0/4); all stopped=no, audit=0,
  domains=0xf, ops max 357374 < 400000, resell=0; flat120 no-bot
  ironmarshal_sim=0, final_hash=d1d94e344859438c. Policy unit tests 3/3.
- Deployed: `target/playtest/Bots/IronMarshal.wasm` = 6455e44d (backup
  IronMarshal.wasm.bak-42d65aee).
- Residuals: human-like opening (barracks first), one early scout dog,
  ore-field refinery cap and Yuri mine cap are implemented but default off:
  every tested combination regressed at least one standard cell (PowDrKeg
  DRAW -> LOSS or Death1 WIN -> DRAW; details and ablation tags in
  docs/ironmarshal/AI-2.0-VALIDATION.md fifth stage). The `rW`/`rX`/`rAQ`
  combo improves 1v1 sov/amz1/cut65 and Death7 4/4 vs 1/4 but loses PowDrKeg
  34159. `r6` behavior matches the fourth-stage wasm on the full matrix.
- Next: if the owner accepts the PowDrKeg regression for faster 1v1 and stronger
  Death7, flip `KD_OPEN_BAR_FIRST` / `KD_SCOUT_DOGS=1` / `KD_ECO_REF_CAP_ON` and
  re-validate; other candidate ideas: superweapon build/fire, static AA defense,
  harvester idle recovery with a refinery-dock exclusion.
