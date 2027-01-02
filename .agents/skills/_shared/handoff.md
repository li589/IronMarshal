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

## Active checkpoint (2027-01-02, AI 2.x stage 14)

- Branch `feature/ai2x-ops` based on `origin/main` `5be0191316`; feature commit
  (enemy-scan type metadata cache + stage 14 docs) followed by this checkpoint
  commit; fast-forwarded into `main` and pushed to `origin/main`. Worktree
  `D:/temp_desktop/Proj/IronMarshal-ai2x-ops` and branch removed after push.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `world_model/intel.rs`: `SCAN_PROPS` 6 -> 5 (drop per-object `Category`;
    keep `Type`, `HealthPercent`, `Owner`, `Cell`, `Layer`); add 128-slot
    open-addressed `SCAN_TYPE_KEY/CAT/COST/WEIGHT` statics keyed by type ref
    ID. First sight of a type reads `Category` and combat `Cost` through
    `TypeRef(unit_type)` and computes `building_weight`; later scans hit the
    cache. Cache-full falls back to direct reads without inserting.
    `reset_scan_type_cache()` clears keys.
  - `runtime/init.rs`: calls `reset_scan_type_cache()` at scenario start.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage
    14 mechanism, matrix, ablations, deployment hashes and next-step notes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `b5ca2e5bfeb3e825328e80d9f300120f61a68a01857e6b9cc99a17bd7926d8ed`
    (80,032 bytes).
  - Final standard matrix logs `target/ai2x-lab/stage14_final/` (11 matches +
    flat120, retail `WESTWOOD/RA2YR`), compared with stage 13
    `stage13_final`: all match ticks, winners, per-seat buildings/units/spent,
    `bot_audit` all zero, `domains=0xf`, `domains_seen=0xf`,
    `ironmarshal_sim=0000000000000000` are identical; all `stopped=no`;
    flat120 `final_hash=d1d94e344859438c`, sim=0.
  - Ops peaks (stage 13 -> stage 14): death1 365,849 unchanged (now global
    max, 34,151 under 400k target); powdrkeg 412,477 -> **347,590**;
    roulette 372,494 -> **324,496**; death7 335,111 -> **287,829**; sov
    218,445, amz1 216,319, amz7 226,820, amz13 241,191, cut65 237,611, all
    202,260, yuri 274,576 unchanged.
  - Ablations: candidate cap 160->128 (`ops_cand1`) cut powdrkeg to 375,667
    but flipped Roulette WIN 51,428 -> DRAW 60,000; rejected. Wrong cache
    (`ops_cand2`: reading Category through `Techno(raw)` and dropping Layer)
    diverged sov 38,046 / powdrkeg 37,543 / roulette DRAW; rejected. Correct
    cache (`ops_cand3` / final with `TypeRef` Category/Cost + per-object Layer
    + full-table fallback) matched every outcome cell.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `b5ca2e5bfeb3e825328e80d9f300120f61a68a01857e6b9cc99a17bd7926d8ed`
    (80,032 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to
    sha256 `233edfb61eb36abda22b8ad10621bafb0cf5e1247b84bebfc63bfad763c11f0f`
    (3,607,615 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 13 bot Wasm `3719cc11…` and old replay `6ce1c990…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_3719cc11.wasm`,
    `replay_all_brutal_v5_stage13.vrep`).
- Saved WIP (not merged): branch `feature/ai2x-base` commit `0bf8dca441`
  (worktree removed, branch kept) has base-expansion diagnostics and root-cause
  fixes: `owned_on_map` OnMap filter (factory-held MCV at 0,0 no longer treated
  as on-map), active war-factory exit watcher (sells covering building / scatters
  units when `Factory_Vehicle_Ready` persists >=600f), expansion escort scatter
  before deploy, strict arrival d2<=4, wait while MCV is inside war-factory
  footprint before issuing Move, placement corridor penalty around RA2 exit
  cell (factory Location +5,+1). Enabling `ECO_EXPANSION_ON=true` with Soviet
  depot early regressed matrix (sov WIN->DRAW 40k, roulette WIN->DRAW 60k,
  death1 4/4->2/4) so expansion remains disabled; next step is safe gating
  (late-game/rich/ore-depleted) + deployment success/benefit validation.
- Residuals / next:
  - Ops target met (max 365,849 < 400,000; powdrkeg 347,590, roulette 324,496,
    death7 287,829). Death1 peak unchanged; optional future work.
  - Remaining feedback: base relocation/siting/multi-base (see WIP branch),
    bridge destroy/repair (legacy `bridge_doctrine` not wired), navy/UFO/unit
    tactics and tactical test tooling, pathfinding flicker; map profile,
    estimator/trigger cooldown, offline tuning.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage14_final/`,
    `stage13_final/`, `ops_cand1_iter/`, `ops_cand2_iter/`, `ops_cand3_iter/`,
    `ops_cand3_full/`, `ops_diag_iter/`, `stage14_cand*`, `stage14_diag*`,
    `stage14_final.wasm`, `legacy/`, `bin/`, scripts, `target/playtest/`,
    `target/brutal-lab/`, `target/scale/`.
