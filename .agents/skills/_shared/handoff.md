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

## Active checkpoint (2027-01-01)

- Playtest fixes complete on `main` `83d9a70e67` (pushed to `origin/main`):
  - `0148282ad5` engine + bot fixes: `track_fresh` code2 re-path stabilization,
    pathfinding convoy/interface exemptions for active non-passive houses
    (canonical v4), shared ground wave, Soviet ground wave without aircraft,
    stuck/ready strike filters, AA scaling/static AA/GGI deploy prep, all-side
    opening scout with Yuri Brute, scout/squad/defense lease fixes.
  - `27546420f6` / `9ce1911e5f` air-crisis relocation restricted to real large
    air groups (4+ aircraft / 80+ power), ground/damage relocation disabled.
  - `b349367c4c` final tuning: AA production prioritizes vehicles only when air
    is near/approaching, GGI capped at 4 and deployed near yard under air attack,
    static AA cancels non-AA defense work under imminent air, old-base buildings
    stay standing as decoy during relocation, opening scout route capped at
    40 cells to avoid luring Kirovs before AA stands, duplicate take-infantry
    removed (`refused cmd 27`).
  - `feature/playtest-residuals` fixes the stale `sync_sim_and_drain` test calls
    in `src/app/cheat_panel_runtime.rs` (`&mut DebugOverlays::default()`), with no
    engine or bot behavior change.
- Validation:
  - `python -m tools.cargo_run -- check -p vera20k --lib --tests` OK (exit 0).
  - `python -m tools.cargo_run -- test -p vera20k-app-input --lib
    app::cheat_panel_runtime::tests` 16 passed.
  - `python -m tools.cargo_run -- test -p vera20k-sim-pathfinding --lib core_tests`
    25 passed; `python -m tools.cargo_run -- check -p vera20k-sim` OK.
  - Final bot Wasm `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`
    (69,656 bytes), built from `b349367c4c`; unchanged by residuals.
  - Full matrix `target/ai2x-lab/final4`: sov-brutal WIN 31011; all-brutal DRAW
    40000; yuri-brutal DRAW 40000; amz1 WIN 24654; amz7 WIN 30102; amz13 WIN
    35083; cut65 WIN 30949; death1 LOSS 54347; death7 LOSS 47754; powdrkeg LOSS
    44846; roulette DRAW 60000; flat120 hash `69734d59426843eb`. All audit=0,
    sim=0000000000000000, stopped_ok normal.
  - Fresh v4 replay verified: `target/ai2x-lab/v4_all_brutal.vrep` (40,000 ticks,
    40,000 checked hashes, final_state_hash 16963483749810697938); old v3 replay
    moved to `target/ai2x-lab/legacy/` (cannot load under canonical v4).
- Residual experiments rejected and reverted (no code kept):
  - Human-only interface-hold exemption variant: death1 LOSS 47948 (hash
    `0eb064b45076b0df`), no improvement over v4.
  - Removing the no-yard DEPOT queue / requiring a depot before MCV: death1
    LOSS 47948, worse than final4; reverted.
- Deployed playtest build:
  - `target/playtest/vera20k.exe` sha256
    `f8740af949a4292edf8dca0a2a0b504bd83739a5580de156bc0faa4220bb08c3`
    (166,830,080 bytes).
  - `target/playtest/Bots/IronMarshal.wasm` sha256
    `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`
    (69,656 bytes).
  - Game must be restarted to load the new exe/Wasm.
- Residual risks: death1/death7/powdrkeg are LOSS on 4v4 brutal maps (death1
  matches the new-engine baseline LOSS 54055, not old-engine DRAW 60000);
  old v3 replays cannot be loaded by canonical v4; `.workbuddy/` left untouched.
- Next safe action: after merging `feature/playtest-residuals`, remove the
  residuals worktree/branch and rebuild cache; no pending validation or process.
