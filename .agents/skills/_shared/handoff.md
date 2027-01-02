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

## Active checkpoint (2027-01-02, AI 2.x stage 12)

- Branch `feature/ai2x-kirov` based on `origin/main` `cd8053cd91`; feature
  commit `1491a2d6de` (Kirov 2D formation, path bombing, arrival retargeting,
  stage 12 docs), followed by this checkpoint commit; fast-forwarded into
  `main` and pushed to `origin/main`. Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x-kirov`
  and branch are removed after push; its build cache is cleaned.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `strategic/plan.rs`: `KIROV_FORMATION_MAX=64` and pure
    `kirov_formation_offsets(n, spacing, dx, dy)` (cols x rows 2D grid,
    fixed-point orientation, deterministic), with unit test (plan.rs now 11).
  - `runtime/doctrine_state.rs`: `KD_KIROV_FORMATIONS`, `KD_KIROV_ORDERS`,
    `KD_KIROV_SENT_N`, and 64-slot `KD_KIROV_ASSIGN_HANDLE/DEST/AT`.
  - `tactical/strike.rs::kd_soviet_air`: when Kirov wing >=4
    (`KD_KIROV_FORMATION_MIN=4`), collect alive visible enemy buildings from
    `ENEMY_BLD_SLOTS`, distribute wing round-robin (`i % bld_n`) across them,
    and give each Kirov a 2D 1-cell offset grid slot around its building
    (max 4 per 2x2 building group, all within Kirov Range=1.5 from own cell);
    send one `Order::attack_move` per Kirov for path bombing and arrival
    bombing. No visible building -> 2D probe grid around `push_cell` with
    spacing 3/2/1 by visible building count. First formation launch forces
    the whole wing (pulls earlier 1-3 direct attackers into slots); later
    loops only command available Kirovs: not `Mission::Attack`, and for
    `Mission::Move/AttackMove` only if unassigned, within 2 cells of assigned
    destination, or 9000-frame timeout. Arrived Kirovs reassign to remaining
    buildings as the visible building list shrinks. Wing <4 resets
    `KD_KIROV_SENT_N` and runs the old direct attack / probe branch unchanged.
    Logs `ironmarshal: kirov formation n <sent> wing <zn> bld <n> goal x,y
    probe 0/1 force 0/1`.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 12
    mechanism, matrix, ablations, residuals and deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `892e00145d55d8f097a52a6ae351d4280ad9dda0ce92cc8036ee65a254b53577`
    (77,841 bytes).
  - `rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs`
    11 passed; `policy.rs` 3 passed.
  - Final standard matrix logs `target/ai2x-lab/stage12_final/` (11 matches
    + flat120, retail data `WESTWOOD/RA2YR`), compared with stage 11
    `stage11_final5`:
    - 1v1: sov-brutal WIN 36533 -> **WIN 35007** (18 formation logs); amz1
      26675 -> **25624** (10); amz7 31733 -> **25905** (22); amz13 33836 ->
      **32023** (24); cut65 32069 -> **31474** (18); all-brutal DRAW 40000
      unchanged; yuri-brutal DRAW 40000 unchanged.
    - 4v4: roulette DRAW 60000 (4/4 vs 1/4) -> **WIN 51985 (4/4 vs 0/4;
      Computer5-8 all defeated; survivors 14/33/35/36 buildings; 46 formation
      logs)**; death1 DRAW 60000 4/4 vs 4/4 unchanged; death7 DRAW 60000
      3/4 vs 4/4 unchanged; powdrkeg LOSS 41495 0/4 unchanged.
    - All `stopped=no`, `bot_audit` all zero, `domains=0xf`,
      `domains_seen=0xf`, `ironmarshal_sim=0000000000000000`; ops peak 413649
      -> **412479** (powdrkeg, still 12479 over 400k target; roulette 390544
      -> 372496, death1 365849, death7 335165 -> 335113; all 1v1 ops lower:
      sov 218447, amz1 216321, amz7 226822, amz13 241193, cut65 237613,
      all 202262, yuri 274578). flat120 `final_hash=d1d94e344859438c`, sim=0.
  - Ablations: cand3 single-target grid (before building distribution) on
    forced-Kirov diag (amazon seed1 normal,hard 50k) DRAW 50000 with 2 AI
    buildings left and 24 Kirovs stuck Mission::Move over empty slots;
    building-distributed full WIN 23359; old direct baseline WIN 24984.
    Min wing 1: sov DRAW 40000, roulette DRAW 4/4 vs 4/4. Min wing 2: sov
    WIN 36116, roulette DRAW 4/4 vs 3/4. Min wing 4 adopted: sov WIN 35007,
    roulette WIN 51985 4/4 vs 0/4. Spacing 0 vs 2D spacing 1: sov WIN 35066
    vs WIN 35007 (keep 2D). Forced-Kirov diag full formation WIN 23359 vs
    direct WIN 24984.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `892e00145d55d8f097a52a6ae351d4280ad9dda0ce92cc8036ee65a254b53577`
    (77,841 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to sha256
    `4c8ee68ed989a65940aa16703af1bcac3c23832b7f1be4db977ad18a6a5d7c3b`
    (3,607,612 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 11 bot Wasm `c85515f9…` and old replay `e346b97e…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_c85515f9.wasm`,
    `replay_all_brutal_v5_stage11.rep` -> actual `replay_all_brutal_v5_stage11.vrep`),
    alongside earlier archives.
- Residuals / next:
  - Kirov formation only for wing >=4; 1-3 Kirovs keep direct focus attack.
    Death1/Death7/PowDrKeg/all/yuri have no >=4 Kirov wing and are unchanged.
  - Ground-wave attack target re-evaluation/continuous attack still not
    implemented (Kirov already retargets on arrival/building loss); remaining
    feedback: base relocation/siting/multi-base (`ECO_EXPANSION_ON=false`),
    bridge destroy/repair (legacy `bridge_doctrine` not wired), navy/UFO/unit
    tactics and tactical test tooling, pathfinding flicker.
  - Ops peak 412479 (powdrkeg) still 12479 over 400k target (under 500k hard
    cap); roulette now 372496 and all 1v1 lower; next merge duplicate scans.
  - 1v1 all faster and roulette DRAW -> WIN; no regressions.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage12_final/`,
    `stage11_final5/`, `stage12_abl_min/`, `ai2x_offense_y1/`, `ai2x_offense_final/`,
    `ai2x_v5/`, `final4/`, `legacy/`, `bin/`, scripts, `target/playtest/`,
    `target/brutal-lab/`, `target/scale/`.
