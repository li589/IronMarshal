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

- Playtest fixes complete on `main` `b349367c4c` (pushed to `origin/main`):
  - `0148282ad5` engine + bot fixes: `track_fresh` code2 re-path stabilization,
    pathfinding convoy/interface exemptions for active human/non-passive houses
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
- Validation:
  - `python -m tools.cargo_run -- test -p vera20k-sim-pathfinding --lib core_tests`
    25 passed; `python -m tools.cargo_run -- check -p vera20k-sim` OK.
  - Final bot Wasm `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`
    (69,656 bytes), built from `b349367c4c`.
  - Matrix `target/ai2x-lab/final4`: sov-brutal WIN 31011; all-brutal DRAW 40000;
    yuri-brutal DRAW 40000; death1 LOSS 54347 (baseline on new engine LOSS 54055,
    old engine DRAW 60000); flat120 hash `69734d59426843eb`. All stopped_ok=yes,
    audit=0, sim=0, ops max 352252.
- Deployed playtest build:
  - `target/playtest/vera20k.exe` sha256
    `f8740af949a4292edf8dca0a2a0b504bd83739a5580de156bc0faa4220bb08c3`
    (166,830,080 bytes).
  - `target/playtest/Bots/IronMarshal.wasm` sha256
    `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`
    (69,656 bytes).
  - Game must be restarted to load the new exe/Wasm.
- Cleanup done: removed `D:/temp_desktop/Proj/IronMarshal-playtest-fixes` and
  `IronMarshal-bisect` worktrees, merged `feature/playtest-fixes`, deleted
  `target/owned-worktrees` (~154 GB), `bots/ironmarshal-bot/target`, old
  variant wasm/logs and old playtest backups. Kept latest bench tools in
  `target/ai2x-lab/bin/` (`sim-bench.exe`, `movement-trace.exe`), final4 logs,
  `target/brutal-lab`, and `target/playtest`; `target` is now ~470 MB.
- Residuals: death1 is still LOSS 54347 (matches new-engine baseline 54055, not
  old-engine DRAW 60000); `flat120` old v3 replay cannot be loaded by canonical
  v4 (`mechanism identity/header disagree`); remaining matrix cells
  (amz1/amz7/amz13/cut65/death7/powdrkeg/roulette) were not rerun with the final
  Wasm; `.workbuddy/` left untouched.
- Next safe action: optionally rerun remaining matrix cells with
  `target/ai2x-lab/bin/sim-bench.exe` and investigate Death1 late-game survival /
  PowDrKeg; keep AA/GGI economy balanced.
