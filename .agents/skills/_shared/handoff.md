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

## Active checkpoint (2027-01-03, AI 2.x stage 16)

- Branch `feature/ai2x-tactics` based on `origin/main` `d061674606` (merged
  upstream `baaedbb12b`); stage 16 changes validated and fast-forwarded into
  `main`; worktree/branch removed after push.
- Change (no engine change, still canonical `ironmarshal-sim-v5`, SDK pin and
  retail data unchanged):
  - New `tactical/bridge.rs`: active bridge demolition (`ForceAttackCell` on
    visible `OnBridge` enemy groups near home, low-bridge fallback
    `BridgeDeck==2`, `blow_bridge_wanted` mutex/risk gate, 2,700f blow lockout,
    `OrderOwner::Bridge` priority 45 lease 300f) and repair (free engineer
    captures nearest visible neutral CABHUT within 60 cells, 450/1350f
    cooldown, 2,700f target memory; completion counts owner change or engineer
    consumed by hut). `VisibleBridgeNeedsRepair` compatibility fallback:
    `BRIDGE_PROP_SUPPORTED` -1/0/1 plus `own_deck>0 || BRIDGE_BLOWS>0`; skip
    when `own_deck>0 && hut HP>=100`. Logs `blow bridge deck enemy N count N`,
    `engineer bridge repair dispatch count N hut 1 at x,y`,
    `bridge hut repaired count N`; hut scan 1,200f, deck scan 600f.
  - New `tactical/navy.rs`: shipyard queued at end of `kd_build` after radar,
    >=3 refineries, war factory, frame>=28500, threat<4, army>=12, empty
    building queue (`Factory_Building_Queued==0 && Factory_Building_Type==0`),
    1,800f throttle, 4-page 28-cell visible `Passable_Float` scan requiring
    water>=24 and far-water>20 cells >=8; `kd_navy_train` takes
    `KIND_NAVAL=4`, cap 4 ships / 2 capital ships, frame>=30000; sortie every
    2,700f sends healthy ships (>=30% HP) attack-move to visible building or
    fresh intel, hurt ships return to shipyard, Strike lease 600f. Logs
    `shipyard queued water N`, `naval sortie ships N count N from x,y to x,y`.
  - New `tactical/disk.rs`: Yuri discs run drain sorties from
    `kd_air_strikes_other`: >=3 discs, target visible drainable POWER/REFINERY
    from `ENEMY_BLD_SLOTS` (score weight*100000 - d2*8, fallback
    `kd_pick_enemy_building`), one attack order per sortie, return on 2,700f /
    >=35% HP loss / target death, 1,800f cooldown; wing cap 8
    (`disk_wing_cap(2)=8`), logs `disk drain sortie` / `disk return`.
  - New `tactical/units.rs` + `decision::support_wanted`: Soviet V3 (radar,
    armor>=8, cap 2), Allied Mirage (lab, armor>=6, cap 2), Yuri Magnetron (lab,
    armor>=8, cap 1); `kd_support_standoff` every 300f (budget >250k) steps
    stationary support units with nearby enemies 6 cells toward home, skipping
    Move/AttackMove/Moving and same-cell no-op; ground wave carries SUPPORT but
    gate uses pre-support `armor_n`.
  - `tactical/defense.rs`: GGI deploy hysteresis (`air>=2 || air>=1&&threat>=2`,
    undeploy when air=0/threat=0 for >=900f, >=900f between toggles); home
    defense keeps AttackMove units whose `Destination` is d2<=16 from the new
    rally.
  - `tactical/strike.rs`: Kirov formation skips re-issuing attack-move when
    already assigned to the same dest with d2<=4 (Bot-side path reset fix).
  - `strategic/decision.rs` 3 tests, `plan.rs` 11 tests, `policy.rs` 3 tests;
    new `tools/ironmarshal_tactics.py` + `tools/tests/test_ironmarshal_tactics.py`
    (5 tests) with 6 tactical cases.
  - Docs: `AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md` stage 16 section,
    mechanisms, ablations, matrix, deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `265fab9dbd2323ba865e90b2e83d98a90f26757bf4c5b2c01f70637fbf83b79d`
    (104,549 bytes).
  - Standard matrix logs `target/ai2x-lab/stage16_cand10/` vs merged-engine
    baseline `stage16_base/` (11 matches + flat120, retail `WESTWOOD/RA2YR`,
    `sim-bench_merged.exe`): all `stopped=no`, `bot_audit` zero,
    `domains=0xf`, `domains_seen=0xf`, `ironmarshal_sim=0000000000000000`.
    Results base -> candidate: sov WIN 27437 -> WIN 30294; all DRAW 40000 ->
    DRAW 40000 (Bot buildings 12 -> 0, objects 27 -> 20); yuri LOSS 34102 ->
    DRAW 40000; amz1 WIN 23647 -> WIN 26356; amz7 WIN 21902 -> WIN 23219;
    amz13 WIN 27397 -> WIN 31670; cut65 WIN 23587 -> WIN 23296; death1 DRAW
    60000 4/4 -> DRAW 60000 4/4; death7 LOSS 53928 (0/4) -> DRAW 60000 (1/4,
    Computer3 6 buildings); powdrkeg LOSS 31969 -> LOSS 44033; roulette DRAW
    60000 4/4 -> DRAW 60000 4/4.
  - Ops peaks (candidate): death1 **394,987** (max, 5,013 under 400k target),
    roulette 374,008, powdrkeg 359,325, death7 324,380, yuri 299,084, sov
    217,938, all 145,440, amz1 211,675, amz7 201,228, amz13 219,563, cut65
    198,860. Baseline death1 was 416,203.
  - flat120 `final_hash=a8370c05ed20e6de`, sim=0 (merged upstream engine
    baseline; old `d1d94e344859438c` was pre-merge).
  - Tactical suite 6/6 PASS (`target/ai2x-lab/tactics/`,
    `target/ai2x-lab/tactics_report.json`): support WIN 26077 ops 225603
    (`support standoff count=3`); disk DRAW 40000 ops 299084
    (`disk drain sortie=2`, `disk return=2`); ggi DRAW 40000 ops 145440
    (`ggi deploy toggle=3`); navy WIN 35278 ops 417177 on BayOPigs.mmx
    (94 objects; case cap 450,000, below 500k hard limit; `shipyard queued
    water=1`, `naval sortie ships=2`); bridge DRAW 3000 ops 77819
    (`engineer bridge repair dispatch=1`, `bridge hut repaired=1`);
    bridge_blow DRAW 3000 ops 95414 (`blow bridge deck=1`). Unit tests:
    decision 3, plan 11, policy 3, tactics 5 passed.
  - Ablations/fixes: support cand2 (distance cap + skip Attack) regressed
    all/yuri DRAW->LOSS, reverted to cand1 behavior; navy water-scan cand11
    (skip when WATER_NEAR>=8 + 2 pages) same BayOPigs result/ops 417177 and sov
    ops 217938, no gain, reverted to 4 pages/cand10; bridge `VisibleBridgeNeedsRepair`
    Compatibility Err -> fallback fixed, CABHUT engineer-consumption completion
    and nearest-engineer hut selection fixed.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `78f24f1e9c26b870cbdfa57f8363b517e2bd8440eb0d8dbe8d8f43c5a9704ced`
    (169,049,600 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `265fab9dbd2323ba865e90b2e83d98a90f26757bf4c5b2c01f70637fbf83b79d`
    (104,549 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to
    sha256 `496e6c31ee3005b12b1f84aeb728a55df8819ee3b104923d06d06b47beaa2469`
    (3,571,422 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    13034179282374756502 / final frame hash `b4e2b4ffd0b40896`); recorded and
    verified with merged `sim-bench`, then verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 15 bot Wasm `fb12c3aa…` and old replay `ebff526d…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_fb12c3aa.wasm`,
    `replay_all_brutal_v5_stage15.vrep`).
- Residuals / next:
  - Death7 DRAW only 1/4 survives (old >=3/4 bar not met); Roulette DRAW 4/4
    (not old WIN); PowDrKeg LOSS 44033 (0/4); Death1 DRAW 4/4; all-brutal DRAW
    but Bot buildings 0 vs baseline 12; 1v1 all win/draw but sov/amz1/amz7/amz13
    slower by 1,317-4,273 frames, cut65 291 faster.
  - Navy tactical case ops 417,177 >400k standard target but under 450k case
    cap/500k hard limit; standard matrix all <400k. Water-scan ablation no
    gain, peak is elsewhere.
  - Bridge/navy/disk/support/GGI verified in targeted scenarios (bridge maps
    3,000 ticks synthetic), not yet visually confirmed in long user playtest;
    Bot-side pathfinding flicker re-issue fixes need user confirmation (engine
    code-2 human stabilization unchanged from stage 8).
  - Remaining: pathfinding flicker visual confirmation, map profile, estimator
    / trigger cooldown, offline tuning.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage16_base/`,
    `stage16_cand10/`, `stage16_final.wasm`, `tactics/`, `tactics_report.json`,
    `bridge_maps/`, `replay_stage16.vrep`, `replay_stage16.log`,
    `replay_stage16_verify.log`, `stage15_final/`, `stage14_final/`,
    `stage13_final/`, `stage15_expand_test/`, `legacy/`, `bin/`, scripts,
    `target/playtest/`, `target/brutal-lab/`, `target/scale/`.
