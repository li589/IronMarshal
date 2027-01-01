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

## Active checkpoint (2027-01-01, AI 2.x stage 10)

- Branch `feature/ai-2x-yard` based on `origin/main` `c327803b56`;
  feature commit `a9f78ddb01` (two-aircraft reactive AA warning + stage 10
  docs), followed by this checkpoint commit; fast-forwarded into `main` and
  pushed to `origin/main`. Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x-yard`
  and branch are removed after push; its build cache is cleaned.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `bots/ironmarshal-bot/src/economy/production.rs`: `kd_aa_infantry`
    threshold `eff_air < 3` -> `< 2`; `kd_build` static AA threshold
    `aa_air >= 4` -> `>= 2`, with comments. Two remembered enemy aircraft now
    start reactive AA infantry and static AA queuing; stage 9 Soviet post-wave
    mobile AA cap, static AA placement, AA infantry, scouting, defense/waves
    and engine/SDK/retail data are unchanged.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 10
    mechanism, matrix, Y1-Y11 ablations, residuals and deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `6ae760a1d03aca259d48e42ae0d273b952eb728dc1c5d5e2f6b24094d7d451b6`
    (69,703 bytes); same hash before and after adding comments.
  - `rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs`
    9 passed; `policy.rs` 3 passed.
  - Final standard matrix logs `target/ai2x-lab/ai2x_offense_y1/` (11 matches
    + flat120, retail data `WESTWOOD/RA2YR`):
    - 1v1: sov-brutal WIN 36533 (stage 9 35079); all-brutal DRAW 40000;
      yuri-brutal DRAW 40000; amz1 WIN 26675 (24654); amz7 WIN 31733 (30102);
      amz13 WIN 33836 (35638); cut65 WIN 32069 (30860). All wins/draws hold;
      four maps slower, amz13 faster.
    - 4v4: death1 **DRAW 60000 (4/4 bot vs 4/4 AI; surviving buildings
      12/15/10/17, AI buildings_lost 4/0/2/6 = 12; stage 9 was 1/4 with
      Computer2 at 9 buildings)**; death7 DRAW 60000 (3/4 vs 4/4; Computer1
      defeated at 45685, survivors 4/9/4 buildings, AI buildings_lost
      0/0/5/1 = 6; stage 9 was 4/4 with 25 AI buildings lost); powdrkeg LOSS
      41495 (0/4, AI lost 0; stage 9 LOSS 48070); roulette **DRAW 60000
      (4/4 vs 1/4; defeated Computer5@30972, Computer6@42288, Computer7@58610;
      Computer8 left with 4 ATESLA; AI buildings_lost 8/15/23/17 = 63; stage 9
      was 4/4 vs 4/4)**.
    - All `stopped=no`, `bot_audit=0`, `domains=0xf`,
      `ironmarshal_sim=0000000000000000`; ops peak 412533 (powdrkeg, still
      12533 over 400k target, under 500k hard cap; roulette 389440 now under
      target, death1 365848, death7 335163; stage 9 peak was 462939).
      flat120 `final_hash=d1d94e344859438c`, `sim=0`.
  - Ablations (all same v5 engine, four 4v4 maps): Y1 adopted (both thresholds
    2, all sides); Y2 static AA only 2: death1 LOSS 54574, death7 LOSS 51976,
    powdrkeg LOSS 56747, roulette DRAW 4/4 vs 3/4; Y3 AA infantry only 2:
    death1 LOSS 55145, death7 LOSS 47029, powdrkeg LOSS 44235, roulette
    4/4 vs 4/4; Y4 threshold 2 only after WAVES>0: death1 LOSS 58889, death7
    LOSS 57207, powdrkeg LOSS 48070, roulette 4/4 vs 3/4; Y6 infantry cap 2 +
    static cap 1 at eff_air<=2: death1 LOSS 38306, death7 LOSS 51459, powdrkeg
    LOSS 47303, roulette 4/4 vs 3/4; Y7 near-air condition
    (`ENEMY_AIR_NEAR>=2 || ENEMY_AIR_POWER_NEAR>=24`): death1 DRAW 4/4, death7
    LOSS 49044, powdrkeg LOSS 43506, roulette 4/4 vs 4/4; Y8 Soviet-only:
    death1 DRAW 1/4, death7 DRAW 1/4, powdrkeg LOSS 49808, roulette 4/4 vs
    2/4; Y9 near condition `>=1 || >=12`: death1 DRAW 1/4, death7 DRAW 4/4,
    powdrkeg LOSS 43506, roulette 4/4 vs 4/4; Y10 non-Soviet-only: death1
    DRAW 4/4, death7 LOSS 37206, powdrkeg LOSS 31911, roulette 4/4 vs 3/4;
    Y11 AA infantry 2 + static AA 3: death1 LOSS 46743, death7 DRAW 3/4,
    powdrkeg LOSS 54900, roulette 4/4 vs 4/4. Single-sided or near-gated
    variants cannot keep both Death1 4/4 and Death7/PowDrKeg; stopped
    threshold tuning with Y1.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `6ae760a1d03aca259d48e42ae0d273b952eb728dc1c5d5e2f6b24094d7d451b6`
    (69,703 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to sha256
    `a51bb529c3ca9cb539edb74695d20ec8aa923cb838bf85509042a3ba77cdcf63`
    (3,607,641 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 9 bot Wasm `164af892…` and old replay `a28d55cb…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_164af892.wasm`,
    `replay_all_brutal_v5_stage9.vrep`), alongside earlier archives.
- Residuals / next:
  - Death7 regressed from 4/4 to 3/4 DRAW (Computer1@45685 defeated; AI lost 6
    buildings vs 25); PowDrKeg still LOSS and earlier (41495 vs 48070); Roulette
    still DRAW with Computer8 at 4 buildings and Soviet seat Computer2 still
    looping on `refused cmd 9 reason 4` after losing its yard (no-yard recovery
    dead loop persists). Next round: wave commitment/focus fire and early
    defense tradeoff, protect early yard or keep backup MCV/pre-loss relocation.
  - Ops peak 412533 (powdrkeg) still 12533 over 400k target (under 500k hard
    cap); roulette 389440 now under 400k. Compress defensive visibility scans
    and merge placement/mineral `Find::cells` queries (architecture item 5).
  - 1v1 wins slower on sov/amz1/amz7/cut65 (+1454/+2021/+1631/+1209 frames) but
    amz13 faster (-1802); watch these and Death7 3/4 in future tuning.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/ai2x_offense_y1/`,
    `ai2x_offense_final/`, `ai2x_v5/`, `final4/`, `legacy/`, `bin/`, scripts,
    `target/playtest/`, `target/brutal-lab/`, `target/scale/`.
