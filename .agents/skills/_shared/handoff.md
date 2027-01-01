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

## Active checkpoint (2027-01-01, AI 2.x stage 9)

- Branch `feature/ai-2x-offense` based on `origin/main` `48c5b8d22c`;
  feature commit `871767bde2` (Soviet post-wave AA cap + stage 9 docs), followed
  by this checkpoint commit; fast-forwarded into `main` and pushed to
  `origin/main`. Worktree `D:/temp_desktop/Proj/IronMarshal-ai2x-offense` and
  branch are removed after push; its build cache is cleaned.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `bots/ironmarshal-bot/src/economy/production.rs::kd_train` Soviet branch:
    after the first ground wave (`WAVES > 0`), with enemy air group remembered
    (`air_group`), armor at least 4, base ground threat below 8, and fewer than
    `early_aa = aa_goal.min(2)` Flak Tracks, build one mobile AA before
    finishing the 8-tank armor core; then finish armor to 8, full AA goal,
    Kirovs/armor as before. Non-Soviet production, static AA, AA infantry,
    ground waves, defense and engine are unchanged.
  - `docs/ironmarshal/AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md`: stage 9
    mechanism, matrix, ablations, Roulette no-yard diagnostic and residuals.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `164af892bbb757c2cd09affe7f4e3902414d8230e31f8e669159a3b669e878ee`
    (69,703 bytes).
  - `rustc --edition=2024 --test bots/ironmarshal-bot/src/strategic/plan.rs`
    9 passed; `policy.rs` 3 passed.
  - Final standard matrix logs `target/ai2x-lab/ai2x_offense_final/` (11 matches
    + flat120, retail data `WESTWOOD/RA2YR`):
    - 1v1: sov-brutal WIN 35079; all-brutal DRAW 40000; yuri-brutal DRAW 40000;
      amz1 WIN 24654; amz7 WIN 30102; amz13 WIN 35638; cut65 WIN 30860.
    - 4v4: death1 DRAW 60000 (1/4 bot vs 4/4 AI; surviving Computer2 9
      buildings, AI buildings_lost 2/35/4/1); death7 **DRAW 60000 (4/4 vs
      4/4; surviving bots 10/6/11/22 buildings, AI buildings_lost 5/0/9/11 = 25
      total, recovered from stage 8 LOSS 45848 0/4)**; powdrkeg LOSS 48070
      (0/4, AI lost 0 buildings, longer than stage 8 45182); roulette DRAW 60000
      (4/4 vs 4/4, identical seat stats to stage 8).
    - All `stopped=no`, `bot_audit=0`, `domains=0xf`,
      `ironmarshal_sim=0000000000000000`; ops peaks roulette 462939 (still over
      400k target, under 500k hard cap), death7 377943, death1 371450,
      powdrkeg 316704. flat120 `final_hash=d1d94e344859438c`, `sim=0`.
  - Ablations (all v5 engine, Death1/Death7): V1 all-side AA after armor/Prism
    death1 LOSS 49040 death7 DRAW 3/4; V2 cap4 before armor death1 57732 death7
    37382; V3 urgent early all sides death1 45975 death7 50316; V4 Soviet-only
    armor-first no early AA death1 LOSS 49665 death7 DRAW 4/4; V5 Soviet urgent
    full AA death1 42139 death7 DRAW 1/4; V6 Soviet cap4 after main_t>=4 death1
    DRAW 1/4 death7 LOSS 46550; V7/V8/V9 Soviet cap2 after main_t>=4 (threat<8 /
    urgent-or-group variants identical outcomes) death1 DRAW 1/4 death7 DRAW 4/4
    roulette DRAW 4/4 powdrkeg LOSS 41507; V10 adds `WAVES > 0` and was adopted.
  - Temporary Roulette no-yard diagnostic (removed from code): both Soviet seats
    lose their construction yard around 9-10k; recovery sees wf 1-2, radar 1,
    depot 0, mcv 0, bq 0, vq 1, growing money and logs `refused cmd 9 reason 4`
    (QueueProduction prerequisite) every ~900 frames: without a yard no service
    depot/MCV chain can start, so recovery loops forever.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `164af892bbb757c2cd09affe7f4e3902414d8230e31f8e669159a3b669e878ee`
    (69,703 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to sha256
    `a28d55cb346e1c2a54237e0987b6fd3540325721e4c55d0cf82282608537600d`
    (40,000 ticks, 40,000 hashes checked, final_state_hash
    4577246768278373264 / `3f85a5af38898390`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old bot Wasm `865025f9…` and old replay archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_865025f9.wasm`,
    `replay_all_brutal_v5_oldbot.vrep`), alongside v3/v4 replays.
- Residuals / next:
  - Death1 still only 1/4 alive DRAW; Death7 4/4 alive DRAW with no AI defeated;
    PowDrKeg still LOSS 48070 (all 4 bots defeated, AI lost 0 buildings);
    Roulette DRAW 4/4 with both Soviet yards lost early and no-yard recovery
    stuck. Next round: protect the yard early / backup MCV or pre-loss
    relocation, then wave commitment/focus fire and PowDrKeg early defense.
  - Roulette ops peak 462939 > 400000 target; compress defensive visibility
    scans and merge placement/mineral `Find::cells` queries (architecture item 5).
  - 1v1 wins slightly slower than stage 8 (sov 34062->35079, amz13
    34895->35638) but remain wins.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/ai2x_offense_final/`,
    `ai2x_v5/`, `final4/`, `legacy/`, `bin/`, scripts, `target/playtest/`,
    `target/brutal-lab/`, `target/scale/`.
