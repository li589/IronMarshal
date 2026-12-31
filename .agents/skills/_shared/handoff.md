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

- Active: `D:/temp_desktop/Proj/IronMarshal-ai2y`, branch `feature/ai-2x-decisions`
  (from `origin/main` `2a20144e3c`), engine still `3400e9e562` (untouched).
- Scope (decision fixes on the active Kirov-doctrine path):
  - `runtime/mod.rs` + `economy/production.rs`: Soviet `kd_take_infantry()`
    (barracks used to wedge on the first ready dog -> 0 engineers/dogs, no oil
    capture); `KD_SCOUT_DOGS=0` (scout dogs flipped Death1 DRAW -> LOSS),
    `KD_OIL_ENGINEERS=3`; Yuri SMIN total 3 (`KD_YURI_HARV`); Soviet war
    factory order tank core 8 -> AA 2 -> Kirovs (cap 24) -> tanks
    (`KD_SOV_TRAIN_ORDER`); Yuri tank target 5 -> 8.
  - `tactical/strike.rs`: `KD_WAVE_MIN_ON` (Soviet/Yuri ground wave `tn >= 8`,
    Allied keeps `v2_n >= 6 || tn >= 14`); `KD_PUSH_EXPLORE_ON=true` with
    persistent `scout_target` waypoint probe and `KD_ENEMY_MEMORY_FRAMES=9000`;
    in-flight AttackMove/Move units skipped on pushes; `KD_AIR_HOME_GUARD=0`.
  - `world_model/intel.rs`: near-yard visible-enemy pass first (45 cells),
    hash-set dedup, house pages fill the rest of the 160 candidates.
- Validation (Wasm `42d65aee51c1c0d966b3329b794bb4c334646d15b22d18853bd12d8d97cfb1d0`,
  45,029 bytes, logs `target/ai2x-lab/k2`): sov WIN 27233, all DRAW 40000,
  yuri DRAW 40000, amz1 WIN 32325, amz7 WIN 21348, amz13 WIN 25028, cut65 WIN
  28289, death1 WIN 59288 (4/4 vs 0/4), death7 DRAW 60000 (2/4 vs 4/4),
  powdrkeg DRAW 60000 (1/4 vs 4/4), roulette WIN 58985 (4/4 vs 0/4); all
  stopped=no, audit=0, domains=0xf, ops max 357372 < 400000; flat120 no-bot
  ironmarshal_sim=0, final_hash=d1d94e344859438c. Policy unit tests 3/3.
- Deployed: `target/playtest/Bots/IronMarshal.wasm` = 42d65aee (backup
  IronMarshal.wasm.bak = 14b0e93b).
- Residuals: death7 2/4 alive vs 3/4 in third stage; scout dogs and all-side
  dog scouting hurt every tested cell (off); opening, crisis relocation, idle
  regroup, harvester_care remain off from third stage.
- Next: if more playtest feedback arrives, tune from this baseline; candidate
  ideas: superweapon build/fire in the active doctrine, static AA defense in
  the build order, harvester idle recovery with a refinery-dock exclusion.
