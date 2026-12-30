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

- Active: `D:/temp_desktop/Proj/IronMarshal-ai2x`, branch `feature/ai-2x-next`
  (from `origin/main` `3400e9e562`, merged upstream engine). HEAD `67a3a437f5`
  plus a docs commit pending; nothing pushed, no PR opened (publishing needs
  user/goal authority).
- Scope (AI 2.x architecture, items 1-3 partial):
  - `world_model/intel.rs`: Visible scan walks enemy houses round-robin with
    `visible_enemies(me()).owned_by(House(ref))` (house list from
    `Find::houses` relation query, not learned from yard-near enemies), batched
    `get_many` six props, `Layer >= Air` flying detection, top-8 building
    cache, ore-threat sites, observation-only estimator contacts (yard <= 50
    cells), budget guard in `tactical/defense.rs` (`budget_left() > 380_000`),
    local weight/cost caches.
  - `world_model/targets.rs`: `building_weight` + cache picker (no world Find).
  - `tactical/defense.rs`: air-peak AA order (300f cooldown), 30-cell
    `collect_near` rally, VEHICLE2 included.
  - `operations/squad.rs`: ore escort task lifecycle (Idle/Active; 2 units,
    reserve 4 + pair, clear 180f, timeout 2400f, cooldown 300f).
  - `world_model/estimator.rs`: single-pass upsert; 6 pure tests pass via
    `rustc --edition=2024 --test src/world_model/estimator.rs` (output to a
    Windows-style path; `/d/...` confuses rustc's temp dir).
- Validation (Wasm `150649cd9cdef6eba116fdfee4f316d22985a5051f6a5b7f298973c33e763f17`,
  logs `target/ai2x-lab/final1/`): sov WIN 36332, all LOSS 34344, yuri DRAW
  40000, amz1 WIN 34145, amz7 WIN 32043, amz13 WIN 37950, cut65 WIN 38791,
  death1 DRAW 60000 (4/4 vs 4/4), death7 LOSS 45552, powdrkeg DRAW 60000
  (4/4 vs 3/4), roulette WIN 38828 (4/4 vs 0/4); all stopped=no, audit=0,
  domains=0xf, ops max 333749 < 400000. flat120 no-bot: ironmarshal_sim=0,
  final_hash=d1d94e344859438c (merged-engine baseline; pre-merge was
  cd280674714a981d, changed by upstream merge, engine untouched here).
- Residuals: Death7 regressed DRAW 60000 -> LOSS 45552 (ore escort is the
  cause; removing it restores Death7 but loses Roulette seats and yuri draw).
  Architecture items: 3 utility selection only has the building-cache picker
  (local force/losses/reachability pending); 4 offline integer-parameter
  optimization with holdout/opponent pool not started. MCV deploy retry bug
  in recovery still open.
- Deployed playtest bot: `target/playtest/Bots/IronMarshal.wasm` needs the
  `150649cd…` build copied in (game exe unchanged, engine not modified).
- Next: commit docs/handoff, copy the wasm to the playtest Bots dir, run an
  independent read-only critic on the branch diff before any PR; then continue
  with utility selection (item 3) and offline parameter sweep (item 4), and
  fix the Death7 escort tradeoff.
