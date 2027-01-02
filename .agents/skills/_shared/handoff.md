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

## Active checkpoint (2027-01-02, AI 2.x stage 15)

- Branch `feature/ai2x-base` merged `main` `a58d09643e` (stage 14 ops cache),
  then stage 15 base relocation/siting/multi-base changes were validated and
  fast-forwarded into `main`; worktree/branch removed after push.
- Change (no engine change, still canonical `ironmarshal-sim-v5`):
  - `adapter/units.rs` + `lib.rs`: `owned_on_map` filters `OnMap=1` so an MCV
    still held in factory limbo (`Cell=0,0`) is not treated as on-map.
  - `economy/production.rs`: `kd_vehicle_exit_watch` clears a sustained
    blocked war-factory exit (ready product held >=600f): sells cheapest own
    building covering the stock exit cell (factory Location +5,+1) or scatters
    own army/harvesters within 4 cells of the exit; `kd_expand_strong` +
    `kd_expand_mcv_due` safe multi-base gate (`ECO_EXPANSION_ON=true`, frame
    >=35000, single yard, no MCV, war factory, >=3 refineries, army >=16, not
    Defend, THREAT_NEAR <2, no relocation/expansion, cooldowns, depot_ok for
    Allied/Yuri, Money >=3000 at idle factory window); Soviet service depot
    queued only after plan_slot<0 with lab+radar+war, strong gate and Money
    >=1500.
  - `economy/legacy.rs`: `expansion_move` uses `owned_on_map`, waits while the
    MCV is inside a war-factory 5x3 footprint before issuing Move, penalizes
    targets within 400 d2 of remembered `INTEL_CELL`/`ENEMY_PEAK_CELL`,
    tightens arrival to d2<=4, scatters escort units (within 8 cells to a
    12-cell ring) before deploy, widens retry rings, clears lost-MCV state.
  - `operations/recovery.rs`: `relocate_move` collects all own MCVs and picks
    the one nearest `PREV_YARD_CELL` when multiple exist.
  - `runtime/mod.rs`: `expansion_move` only runs when `EXPAND_CELL !=0` or
    within 20,000 frames of `EXPAND_QUEUED_FRAME` (and budget >300k).
  - `runtime/state.rs`: `ECO_EXPANSION_ON=true`, exit-watch statics.
  - Docs: `AI-2.0-VALIDATION.md` / `AI-2.0-ARCHITECTURE.md` stage 15 section,
    mechanisms, ablations, matrix and deployment hashes.
- Validation (literal):
  - `cd bots/ironmarshal-bot && cargo build --locked --release` OK; final Wasm
    sha256 `fb12c3aa5bd2378434e9425fb85c110c20cfd4c5957b51ebdd5b3550b6303cd1`
    (92,601 bytes).
  - Final standard matrix logs `target/ai2x-lab/stage15_final/` (11 matches +
    flat120, retail `WESTWOOD/RA2YR`), compared with stage 14
    `stage14_final`: all match ticks, winners, per-seat buildings/units/spent,
    `bot_audit` all zero, `domains=0xf`, `domains_seen=0xf`,
    `ironmarshal_sim=0000000000000000` are identical; all `stopped=no`;
    flat120 `final_hash=d1d94e344859438c`, sim=0.
  - Ops peaks (stage 14 -> stage 15): max **365,921** (death1, +72, 34,079
    under 400k target); powdrkeg 347,590 -> 347,658; roulette 324,496 ->
    324,576; death7 287,829 -> 287,925; sov 218,445 -> 218,524; all 202,260 ->
    202,299; yuri 274,576 -> 274,601; amz1 216,319 -> 216,340; amz7 226,820 ->
    226,841; amz13 241,191 -> 241,270; cut65 237,611 -> 237,632.
  - Expansion validation (shipping Wasm): `target/ai2x-lab/stage15_expand_test/death_yuri_2v2.log`
    (2v2 Death.mmx, teams 1,1,2,2, normal x4, seed 1, countries
    Yuri,Russia,Russia,Russia, bot 1=final Wasm): `expansion mcv queued`
    tick 35416, `moving to ore 108,111 yard 95,79 d2 1193` tick 36316,
    `escort scatter units 2` + `deploy try 1 mcv 108,111` tick 37216,
    `expansion yard deployed count 1` tick 37366; match WIN tick 40269,
    stopped=no, bot_audit zero, domains=0xf, ironmarshal_sim=0, ops_max=298296.
  - Ablations: WIP early expansion candidate 4 (18k, refs>=3, money>=5000,
    army>=20, Soviet depot 15k, broad exit corridor placement penalty)
    regressed roulette WIN->DRAW 60000, death1 4/4->2/4 defeated, sov
    WIN 34947->DRAW 40000; rejected (removed corridor penalty, keep active exit
    watcher). Strict gate (refs>=4/money>=8000/army>=24) never fired because
    4v4 idle-window money stays 0-517 after 35k. Late saving gate (>=52k)
    changed death1/death7 per-seat stats without deploying MCV; rejected.
    Team early depot insurance (`DEPOT_TEAM_EARLY_ON` + active team detection)
    regressed roulette WIN->DRAW 60000 with ops 418194 and death7 DRAW->LOSS
    41996; rejected, flag stays false.
- Deployed playtest build:
  - Engine `target/playtest/vera20k.exe` unchanged sha256
    `a2eff88f9d11dfbac448520420ab97adba077f3d2b7206d76b70ec72db4bfd31`
    (166,830,592 bytes).
  - Bot `target/playtest/Bots/IronMarshal.wasm` updated to sha256
    `fb12c3aa5bd2378434e9425fb85c110c20cfd4c5957b51ebdd5b3550b6303cd1`
    (92,601 bytes). Game must be restarted to load the new Wasm.
  - Replay `target/playtest/replays/replay_all_brutal_v5.vrep` updated to
    sha256 `ebff526dde8992bc4a8b5420526b95760d3a719e3f28b4c80957fed63cb6fefd`
    (3,607,587 bytes, 40,000 ticks, 40,000 hashes checked, final_state_hash
    17535331470507611422 / `f35a0310f655951e`); verified with deployed
    `vera20k.exe --replay-verify` exit 0.
  - Old stage 14 bot Wasm `b5ca2e5b…` and old replay `233edfb6…` archived in
    `target/ai2x-lab/legacy/` (`IronMarshal_b5ca2e5b.wasm`,
    `replay_all_brutal_v5_stage14.vrep`).
- Residuals / next:
  - Expansion only fires on true surplus; standard 4v4 keeps credits pinned
    near zero so matrix is unchanged. Yuri 2v2 rich game validated end to end;
    Soviet service-depot path not yet observed in standard/rich tested cells
    (Soviet rich games tended to lose their yard first) — worth a dedicated
    long/rich Soviet validation later.
  - Ops target met (max 365,921 < 400,000).
  - Remaining feedback: bridge destroy/repair (legacy `bridge_doctrine` not
    wired), navy/UFO/unit tactics and tactical test tooling, pathfinding
    flicker; map profile, estimator/trigger cooldown, offline tuning.
  - `.workbuddy/` left untouched. Retained evidence: `target/ai2x-lab/stage15_final/`,
    `stage14_final/`, `stage13_final/`, `stage15_expand_test/`,
    `stage15_final.wasm`, `stage15_strong2.wasm`, `ops_cand*`, `stage14_cand*`,
    `legacy/`, `bin/`, scripts, `target/playtest/`, `target/brutal-lab/`,
    `target/scale/`.
