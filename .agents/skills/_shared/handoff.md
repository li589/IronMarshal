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

## Active checkpoint (2027-01-01, AI 2.x stage 8)

- Branch `feature/ai-2x-battlefield` based on `origin/main` `1793b60784`;
  feature commit `7493e3a378` (v5 engine fix + stage 8 docs), followed by this
  checkpoint commit; fast-forwarded into `main` and pushed to `origin/main`.
  Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x` and branch are removed after
  push; `target/owned-worktrees` and scratch experiment artifacts are cleaned.
- Change (no bot source change):
  - `src/sim/movement/track_fresh.rs`: code-2 re-path queue stabilization now
    applies only to active non-passive human houses; computer/AI columns keep
    native re-planning. Keeps the playtest human vehicle jitter fix.
  - `src/sim/pathfinding/core.rs` / `core_tests.rs`: canonical prefix
    `ironmarshal-sim-v5`; tests assert v5.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 8
    matrix, ablations, replay compatibility, residuals and status.
- Validation (literal):
  - `python -m tools.cargo_run -- test -p vera20k-sim-pathfinding --lib core_tests`
    25 passed; `python -m tools.cargo_run -- check -p vera20k-sim` exit 0.
  - `python -m tools.cargo_run -- build --profile fast --bin vera20k` exit 0.
  - v5 matrix logs `target/ai2x-lab/ai2x_v5/` (guarded engine, current deployed
    bot wasm `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`):
    sov-brutal WIN 34062; all-brutal DRAW 40000; yuri-brutal DRAW 40000; amz1
    WIN 24654; amz7 WIN 30102; amz13 WIN 34895; cut65 WIN 30952; death1 DRAW
    60000 (1/4 bot vs 4/4 AI, recovered from final4 LOSS 54347 0/4); death7 LOSS
    45848 (0/4); powdrkeg LOSS 45182 (0/4); roulette DRAW 60000 (4/4 vs 4/4);
    flat120 hash `d1d94e344859438c` (back to merged-engine baseline). All
    `stopped=no`, `bot_audit=0`, `domains=0xf`, `ironmarshal_sim=0000000000000000`;
    ops peak 462,939 (roulette seat, exceeds 400k target, below 500k hard cap),
    death7 405,351, powdrkeg 366,512, death1 319,743.
  - Ablations on death1: no stabilization at all = DRAW 60000 1/4 same hash
    `64b673f08c396369` as v5; human-only interface hold still LOSS 54347 (hash
    `ead08d884737489e`), so hold exemption is not the culprit; stage 7 bot on v5
    = DRAW 60000 4/4 vs AI with Computer5 defeated 56678 and remaining AI at
    4-19 buildings; every single-point current-bot ablation worsened death1
    (crisis 46407, Soviet wave 52934, sov scout 59841, static AA 43925, old AA
    41383, urgent-only AA 43218, stuck/ready 44664, stage7 AA 47556).
  - Fresh v5 replay `target/playtest/replays/replay_all_brutal_v5.vrep` (sha256
    `d4eda4ef7505d786a02dc0f5d76dca1f44b68f5ee089bb0c729404a18b477e2f`, 40,000
    ticks, 40,000 hashes checked, final_state_hash 4577246768278373264 /
    `3f85a5af38898390`); `target/playtest/vera20k.exe --replay-verify` on the
    deployed binary passed with the same result.
- Deployed playtest build:
  - `target/playtest/vera20k.exe` sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes); `target/playtest/Bots/IronMarshal.wasm` unchanged
    `865025f9de24455caf1d84ba4038f7c23b2bfcd99dc9ca3d39edee0b09dedee3`
    (69,656 bytes). Game must be restarted to load the v5 exe.
  - v4-era replays archived to `target/ai2x-lab/legacy/`:
    `replay_all_brutal_v4.vrep`, `replay_tick74263_1798792207.v4.vrep`, plus old
    v3 `replay_tick93790_1798733809.v3.vrep`; v5 cannot load v4 replays.
  - `target/ai2x-lab/bin/sim-bench.exe` updated to v5 sha
    `33bdbced310bd75daadb05b1e4cb9697cae2b2b347fec7e5524d9b920af234ec`.
- Residuals / next:
  - 4v4 death7 and powdrkeg still LOSS (0/4), roulette still DRAW; stage 7 bot
    achieved better 4v4 survival but lacks playtest AA/scout fixes. Next round:
    offense/wave commitment and AA-vs-offense production balance without
    dropping playtest AA/scout/static AA fixes.
  - ops peak 462,939 > 400,000 target; compress defensive visibility scans and
    merge placement/mineral `Find::cells` queries (architecture next item 5).
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/final4/`,
    `ai2x_v5/`, `legacy/`, `bin/`, `target/playtest/`, `target/brutal-lab/`,
    `target/scale/`.
