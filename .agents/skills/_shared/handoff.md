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

- Active: `D:/temp_desktop/Proj/IronMarshal-ai2x`, branch `feature/ai-2x-playtest`
  (from `origin/main` `272992e86a`), worktree clean after the commit; engine
  still `3400e9e562` (untouched).
- Scope (playtest-feedback fixes, active Kirov-doctrine path):
  - `operations/squad.rs`: guard point 2-6 cells from the ore site toward the
    visible enemy (4 toward yard without one), never the site cell; release
    sends survivors attack-move home; home sites (<=15 cells) prefer AA units;
    dispatch cooldown 150.
  - `tactical/defense.rs`: `KD_DEF_PROMPT=true` - threat 2, recall 360, rally
    at the enemy peak when <=14 cells else yard, skip Mission::Attack units.
  - `operations/deploy.rs` + `recovery.rs`: wait for Moving=0 (300-frame stuck
    fallback), 12 refused deploys walk back to PREV_YARD_CELL, MCV ring guard,
    Recover branch drives relocate_move first; `crisis(.., proactive)` split and
    `relocation_step` shared with legacy.
  - `economy/legacy.rs`: `kd_harvester_bridge` (bridge-stuck harvester drives
    home); harvester_care threat-guard branch removed.
  - `world_model/intel.rs`: MAX_CANDIDATES 256 -> 160 (scan ops ~200k).
  - Default-off switches (evidence in AI-2.0-VALIDATION.md third stage):
    KD_CRISIS_ON, KD_OPENING_ON, KD_HARVEST_ON, KD_IDLE_ON, KD_SCOUT_ALL,
    KD_PUSH_EXPLORE_ON, KD_STUCK_RELEASE_ON, KD_READY_FILTER_ON.
- Validation (Wasm `14b0e93bc5842b93255ed6e6112e6572c21b8e20c28843cdc049f4827f50399c`,
  logs `target/ai2x-lab/p15`, `p16`, `p16b`): sov WIN 32558, all DRAW 40000,
  yuri DRAW 40000, amz1 WIN 35919, amz7 WIN 33202, amz13 WIN 35481, cut65 WIN
  39629, death1 DRAW 60000 (4/4 vs 4/4), death7 DRAW 60000 (3/4 vs 4/4),
  powdrkeg LOSS 37148 (regression), roulette LOSS 44592 (regression); all
  stopped=no, audit=0, domains=0xf, ops max 344283 < 400000; flat120 no-bot
  ironmarshal_sim=0, final_hash=d1d94e344859438c.
- Deployed: `target/playtest/Bots/IronMarshal.wasm` = 14b0e93b (backup
  IronMarshal.wasm.main-53490d01.bak, IronMarshal.wasm.bak = 150649cd).
- Residuals: roulette/powdrkeg 4v4 regressions (defense prompt or scan cap
  interaction; bisect logs p14-p19); tank jitter not reproduced; opening,
  crisis relocation, idle regroup, explore push, harvester_care and all-side
  scouts are implemented behind flags but off pending 4v4-safe tuning.
- Next: if 4v4 regressions matter, bisect roulette/powdrkeg with KD_DEF_PROMPT
  off + MAX_CANDIDATES 256 (baseline scan guard) to isolate; otherwise tune the
  default-off playtest extensions one at a time against death1/roulette.
