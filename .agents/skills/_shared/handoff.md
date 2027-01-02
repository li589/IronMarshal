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

## Active checkpoint (2027-01-02, AI 2.x stage 11)

- Branch `feature/ai2x-econ` based on `origin/main` `f30be0cefb`; feature
  commit `858362901b` (idle harvester/SMIN recovery, Yuri mine accounting,
  stage 11 docs), followed by this checkpoint commit; fast-forwarded into
  `main` and pushed to `origin/main`. Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x-econ`
  and branch are removed after push; its build cache is cleaned.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - New `bots/ironmarshal-bot/src/economy/harvest.rs`: standard harvesters
    idle empty, Guard/AreaGuard/Stop/Sleep (or non-harvest mission), Moving==0,
    same cell >=900 frames, >6 cells from dock, retry cooldown 300 frames ->
    `Order::harvest` to cached ore cell from opening survey `ORE_CELL_CACHE`
    (max 16, no full-map scan), else move to nearest dock/yard (>8 cells).
    Yuri handles mobile SMIN only (deployed YAREFN excluded), same idle rule
    -> `Order::harvest` to cached ore cell. Separate `HARV_IDLE_*` state arrays;
    legacy `kd_harvester_bridge` still runs at its 150-frame phase with
    `HARV_HANDLE/CELL/SINCE` and was not perturbed.
  - `economy/production.rs`: Yuri `kd_yuri_mines(house) < yuri_mine_target`
    (20 total deployed YAREFN + mobile SMIN + pending) and mobile SMIN < 3;
    opening ore survey fills `ORE_CELL_CACHE` (16 cells); default-off expansion
    MCV/depot insurance and ore-aware caps kept behind `ECO_*` flags.
  - `runtime/state.rs` / `runtime/mod.rs` / `economy/legacy.rs` / `strategic/plan.rs`:
    `ECO_LOGISTICS_ON=true`, `ECO_ORE_GATE_ON=false`, `ECO_YURI_MINES_ON=true`,
    `ECO_EXPANSION_ON=false`, `ECO_ORE_SCAN_FRAMES=6000`; `YURI_MINE_TARGET=20`,
    `YURI_MOBILE_SMIN_TARGET=3`, `ECO_ORE_CELLS_PER_HARVESTER=2`,
    `EXPAND_MIN_REFINERIES=2`; expansion helper code retained behind flag
    (MCV out-of-factory check, placeable YARD selection, 1800-frame stuck
    retarget, success cleanup). Runtime keeps legacy bridge call at 150-frame
    phase and runs `kd_harvester_logistics` at tick end every 600 frames when
    `budget_left() > 250_000`.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 11
    mechanism, matrix, ablations, residuals and deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `c85515f90219fea8ffe4478f198b3c605a20df87cbccd4f7b347ed9e31f886f3`
    (75,326 bytes).
  - `rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs`
    10 passed; `policy.rs` 3 passed.
  - Final standard matrix logs `target/ai2x-lab/stage11_final5/` (11 matches
    + flat120, retail data `WESTWOOD/RA2YR`); every result/winner/frame/
    building/unit/credit line and module log matches stage 10 baseline
    `ai2x_offense_y1`: sov-brutal WIN 36533 (restored bridge log at 23476),
    all-brutal DRAW 40000, yuri-brutal DRAW 40000, amz1 26675, amz7 31733,
    amz13 33836, cut65 32069, death1 DRAW 60000 4/4 vs 4/4, death7 DRAW 60000
    3/4 vs 4/4, powdrkeg LOSS 41495, roulette DRAW 60000 4/4 vs 1/4.
    All `stopped=no`, `bot_audit=0`, `domains=0xf`, `domains_seen=0xf`,
    `ironmarshal_sim=0000000000000000`; ops peak 413649 (powdrkeg, +1116 over
    baseline 412533, 13649 over 400k target; roulette 390544, death1 365849,
    death7 335165, yuri-brutal 283217 (+8584)); flat120
    `final_hash=d1d94e344859438c`, `sim=0`.
  - Ablations: `yuri20mc` identical baseline on death1/death7/roulette; total
    16 cap constrained Yuri in roulette (AI 4/4 survives, ops 407k+); no mobile
    SMIN cap at targets 8/10/12/16 caused endless SMIN (death1/death7 0/4);
    `ECO_ORE_GATE_ON` (gate2/gate4) death1 2/4, death7 0/4; harvester before
    army (eco_v5/v6) death1 0/4; `ECO_EXPANSION_ON` 20k/3000/16 death1 2/4,
    death7 3/4, powdrkeg 4/4, roulette 4/4, tightened 30k/4000/20 never
    triggered; land Moving==1 recovery removed (all-brutal 32k loss, roulette
    drift); `Find::cells` recovery scan ops 472k+; shared HARV_SINCE lost
    sov-brutal bridge log and 36533 frame match.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `c85515f90219fea8ffe4478f198b3c605a20df87cbccd4f7b347ed9e31f886f3`
    (75,326 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to sha256
    `e346b97e889306349ec105fbad7f441d5f5d486f7d0d688052fab9aa1b63cd11`
    (3,607,597 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 10 bot Wasm `6ae760a1…` and old replay `a51bb529…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_6ae760a1.wasm`,
    `replay_all_brutal_v5_stage10.vrep`), alongside earlier archives.
- Residuals / next:
  - Standard matrix triggered zero new idle-recovery logs; playtest must
    confirm the user's harvester strike/congestion scenario hits the 900-frame
    idle condition. Land moving congestion recovery removed; ore depletion
    still unresolved (ore gate and expansion remain default-off; MCV stuck at
    factory 0,0/undeployed under expansion).
  - User feedback not yet implemented: Kirov 2D formation and bombing along
    path, attack retarget/continuous attack, base relocation/siting/multi-base,
    bridge destroy/repair (legacy `bridge_doctrine` not wired), navy/UFO/unit
    tactics and tactical test tooling, pathfinding flicker.
  - Ops peak 413649 (powdrkeg) still 13649 over 400k target (under 500k hard
    cap); yuri-brutal ops rose 8584 due to Yuri logistics scan; next merge
    duplicate scans to return under 400k.
  - 1v1 and 4v4 outcomes identical to stage 10 (no regressions).
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage11_final5/`,
    `ai2x_offense_y1/`, `ai2x_offense_final/`, `ai2x_v5/`, `final4/`, `legacy/`,
    `bin/`, scripts, `target/playtest/`, `target/brutal-lab/`, `target/scale/`.
