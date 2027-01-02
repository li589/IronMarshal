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

## Active checkpoint (2027-01-02, AI 2.x stage 13)

- Branch `feature/ai2x-attack` based on `origin/main` `f3e3444da7`; feature
  commit `5563b9161d` (ground wave target retarget/continuous attack + stage 13
  docs), followed by this checkpoint commit; fast-forwarded into `main` and
  pushed to `origin/main`. Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x-attack`
  and branch are removed after push; its build cache is cleaned.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `runtime/doctrine_state.rs`: `KD_WAVE_UNIT[96]`,
    `KD_WAVE_CONTINUE`, `KD_WAVE_CONTINUE_AT`, `KD_WAVE_TARGET_HANDLE`.
  - `tactical/strike.rs`: `kd_ground_wave` records actually sent units in
    `KD_WAVE_UNIT` (compacted against live tanks each launch), stores
    `KD_WAVE_TARGET_HANDLE` (visible building handle; 0 for probe waves) and
    logs `ground wave <N> sent <K> target x,y` / `probe x,y`.
    `kd_ground_continue` runs on each 300-frame strike tick when no wave
    launched that tick, `THREAT_NEAR < 8`, cooldown >=600 frames, previous
    wave had a visible building target (`KD_WAVE_TARGET_HANDLE != 0`) that is
    now gone (not on_map or HealthPercent<=0). It scans already-collected
    ground tanks (no extra collect), picks committed units (`KD_WAVE_UNIT`),
    `lease_can_claim(Strike)`, >25 cells from yard (`MIN_D2=625`), not in
    `Mission::Attack/AttackMove/Move`, requires >=4 (`KD_GROUND_CONTINUE_MIN`),
    then re-evaluates `kd_pick_enemy_building(yard_cell)` and sends one
    `Order::attack` to the next visible building, claims Strike lease 600,
    updates target handle, increments `KD_WAVE_CONTINUE`, logs
    `wave continue n <K> target x,y total <T>`. No visible target -> return;
    fog probes stay on normal wave cadence; <4 survivors wait.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 13
    mechanism, matrix, ablations, residuals and deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `3719cc1194a153272ce4a23a946c07ccc9cd410914f576d5b60b10266ce67807`
    (79,930 bytes).
  - `rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs`
    11 passed; `policy.rs` 3 passed.
  - Final standard matrix logs `target/ai2x-lab/stage13_final/` (11 matches
    + flat120, retail data `WESTWOOD/RA2YR`), compared with stage 12
    `stage12_final`:
    - 1v1: sov-brutal WIN 35007 -> **WIN 34947** (wave 7, continue 7); amz1
      25624 -> **25590** (wave 5, continue 1); amz13 32023 -> **31809**
      (wave 7, continue 1); cut65 31474 -> **31192** (wave 6, continue 1);
      amz7 WIN 25905 unchanged (wave 7, continue 1); all-brutal DRAW 40000
      unchanged (wave 2, continue 0); yuri-brutal DRAW 40000 unchanged
      (wave 6, continue 0).
    - 4v4: roulette WIN 51985 -> **WIN 51428** (4/4 vs 0/4; wave 31,
      continue 4); death1 DRAW 60000 4/4 vs 4/4 unchanged (wave 6, continue
      0); death7 DRAW 60000 3/4 vs 4/4 unchanged (wave 10, continue 0);
      powdrkeg LOSS 41495 0/4 unchanged (wave 1, continue 0).
    - All `stopped=no`, `bot_audit` all zero, `domains=0xf`,
      `domains_seen=0xf`, `ironmarshal_sim=0000000000000000`; ops peak 412479
      -> **412477** (powdrkeg, still 12477 over 400k target; roulette 372494,
      death1 365849, death7 335111; other cells within 2: sov 218445,
      amz1 216319, amz7 226820, amz13 241191, cut65 237611, all 202260,
      yuri 274576). flat120 `final_hash=d1d94e344859438c`, sim=0.
  - Ablations: cand1 naive continuous (every 300f any idle committed incl.
    probe, min1, no cooldown): sov WIN 36972, death1 2/4 DRAW, roulette DRAW
    4/4 vs 4/4, ops 427745 -> rejected. cand2 target-dead gating + min4 +
    cooldown + visible only but allowed after probe wave (handle 0): amz1
    DRAW 40000 (AI 29 buildings), other maps improved -> rejected. cand3
    requires previous visible target handle nonzero and dead -> adopted.
    Min group 1: sov 37040, amz1 25750, roulette WIN 59974 ops 428142;
    min group 2: sov 37040, amz1 25751, roulette WIN 51716; min group 4
    adopted: sov 34947, amz1 25590, roulette 51428.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `3719cc1194a153272ce4a23a946c07ccc9cd410914f576d5b60b10266ce67807`
    (79,930 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to sha256
    `6ce1c99046da9c51e9e0c66cd98bc5d56c3f52ccbe0a2a85a24e19b37f4a6e73`
    (3,607,604 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 12 bot Wasm `892e0014…` and old replay `4c8ee68e…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_892e0014.wasm`,
    `replay_all_brutal_v5_stage12.vrep`), alongside earlier archives.
- Residuals / next:
  - Continuous ground attack only after a visible wave target dies and >=4
    idle committed survivors >25 cells from home, 600-frame cooldown; fog
    probes stay on normal wave cadence; Death1/Death7/PowDrKeg/all/yuri had
    zero continues and are unchanged.
  - Remaining feedback: base relocation/siting/multi-base
    (`ECO_EXPANSION_ON=false`, MCV stuck at factory 0,0/deploy success rate),
    bridge destroy/repair (legacy `bridge_doctrine` not wired), navy/UFO/unit
    tactics and tactical test tooling, pathfinding flicker.
  - Ops peak 412477 (powdrkeg) still 12477 over 400k target (under 500k hard
    cap); roulette 372494, death1 365849, death7 335111; next merge duplicate
    scans to return under 400k.
  - 1v1 all wins/faster, roulette WIN faster, death1 4/4 and death7 3/4
    unchanged; no outcome regressions.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage13_final/`,
    `stage13_cand3/`, `stage13_abl_min/`, `stage12_final/`, `stage11_final5/`,
    `ai2x_offense_y1/`, `ai2x_offense_final/`, `ai2x_v5/`, `final4/`, `legacy/`,
    `bin/`, scripts, `target/playtest/`, `target/brutal-lab/`, `target/scale/`.
