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

- Completed: `D:/temp_desktop/Proj/IronMarshal-ai2x`, branch `feature/ai-2x-arbiter`
  (from `origin/main` `61917a673c`), stage 7 committed and merged to `main` and
  pushed; worktree and branch removed after merge. Engine still `3400e9e562`
  (untouched in stage 7).
- Scope (stage 7: unit-order leases + trigger modes + battlefield rules):
  - `strategic/plan.rs`: `Doctrine` adds `yuri_bar_first`, `lease_arbiter`,
    `defend_recall_all`, `wave_threat_keep` (all true by default);
    `ORDER_YURI_BAR_FIRST` table selected by `build_order` for Yuri with
    `open_bar_first`; `TriggerMode::{Once,While,Edge}`, `PlanStep.mode`,
    `PlanState::{prev,done}` + `PlanState::step_active(index, step, view)`;
    `OrderOwner` (Recovery 50, Defense 40, Strike 40, Escort 20, Scout 10,
    None 0; `code`/`from_code`/`priority`), `OrderLease`
    (`active`/`can_claim`/`claim`/`release`);
    `defend_recall_radius2(threat, near_units)` (30 cells normally; full map
    when threat>=4 or threat>=2 with no near defenders);
    `wave_send_count(ready, threat_near)` (keep max(ready/4,1), keep
    max(keep, ready/2) when threat>=2, send max(ready-keep,1)).
  - `operations/orders.rs` (new): 48-slot static lease table using
    `KD_LEASE_HANDLE/OWNER/UNTIL`; `lease_can_claim`/`lease_claim`/
    `lease_release`, gated by `DOCTRINE.lease_arbiter`; `operations/mod.rs`
    declares it and `lib.rs` re-exports `orders::*` and
    `plan::{OrderLease, OrderOwner}`.
  - `runtime/doctrine_state.rs`: `KD_PLAN_PHASE`, `KD_ECO_SCAN_*`,
    `KD_LEASE_HANDLE/OWNER/UNTIL` arrays (48).
  - `tactical/defense.rs`: AA/ground recall claim Defense leases (300/360
    frames), ready ground skips units failing `lease_can_claim(Defense)`;
    `collect_near` takes `radius2`; far recall uses
    `plan::defend_recall_radius2` when `DOCTRINE.defend_recall_all`.
  - `tactical/strike.rs`: `ready_ground` takes frame and skips units failing
    `lease_can_claim(Strike)`; ground wave uses `plan::wave_send_count` when
    `DOCTRINE.wave_threat_keep`, else old formula; claims Strike lease 600
    frames on successful ground attack/attack_move.
  - `operations/squad.rs`: dispatch claims Escort lease (MAX_TASK_FRAMES) on
    successful order; release clears Escort lease for alive escorts; lease
    candidate filtering removed from `pick_nearest` (it flipped `all`
    DRAW->LOSS).
  - `operations/expedition.rs`: scout dog checks `lease_can_claim(Scout)`
    before move_to and claims Scout lease 300 frames on success.
  - Docs: `docs/ironmarshal/AI-2.0-ARCHITECTURE.md` stage 7; 
    `AI-2.0-VALIDATION.md` stage 7; `Achieve/BENCH.md` round 7.
- Validation (Wasm `7a281638594f5e2f563b9728c6fee65bc83bdd35d35deb854f8abc4ad33f086e`,
  50,252 bytes, logs `target/ai2x-lab/arb4`): sov WIN 23395, all DRAW 40000,
  yuri DRAW 40000, amz1 WIN 27668, amz7 WIN 23438, amz13 WIN 25669, cut65
  WIN 27032, death1 DRAW 60000 (4/4 vs 3/4), death7 DRAW 60000 (4/4 vs 4/4,
  improved from LOSS 55336), powdrkeg LOSS 32898 (residual), roulette WIN
  46185 (4/4 vs 0/4); all stopped=no, audit=0, domains=0xf; ops max 363196
  (death7), all below 400k; resell=1 only death7; flat120 no-bot
  ironmarshal_sim=0, final_hash=d1d94e344859438c.
  Unit tests: plan.rs 9/9, policy.rs 3/3; `cargo build --locked --release` ok
  (5 pre-existing warnings). Ablations: arb1 (strict Defense>Strike: death1
  1/4), arb-yb (yuri_bar_first=false: death1 3/4, death7 LOSS 53531), arb-nr
  (recall/wave off: death1 LOSS 0/4), arb-nl (lease off: death1 4/4, death7
  4/4), ab-ns (squad candidate filter: all LOSS 28439), arb2/arb3.
- Deployed: `target/playtest/Bots/IronMarshal.wasm` = 7a281638 (backup
  IronMarshal.wasm.bak-f332f553).
- Upstream: `upstream/main` = `4901876908` (65 commits ahead of main) fetched,
  merge pending on a new feature branch after stage 7 push; touches
  Cargo.lock, wasm-ext ABI/tests, engine/tools/tests; no overlap with
  bots/ironmarshal-bot, docs/ironmarshal or handoff files.
- Residuals: powdrkeg LOSS 32898 is the next battlefield-decision target;
  map-profile openings, aged intelligence/force estimates, offline tuning and
  scan dedup remain future rounds.
- Next: merge upstream/main, resolve Cargo.lock/conflicts if any, run focused
  checks, merge to main and push; verify playtest wasm/exe state.
