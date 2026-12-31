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

- Completed stage 7: branch `feature/ai-2x-arbiter` (from `origin/main` `61917a673c`)
  committed as `dfb5621c4e`, fast-forwarded to `main`, pushed, worktree/branch removed.
  Scope: unit-order leases (`OrderOwner`/`OrderLease`, `operations/orders.rs` 48-slot
  table), `TriggerMode::{Once,While,Edge}` + `PlanState::step_active`, Yuri barracks-first
  `ORDER_YURI_BAR_FIRST`, `defend_recall_radius2`, `wave_send_count`, Doctrine switches
  `yuri_bar_first`/`lease_arbiter`/`defend_recall_all`/`wave_threat_keep`.
  Validated wasm `7a281638594f5e2f563b9728c6fee65bc83bdd35d35deb854f8abc4ad33f086e`
  (50,252 bytes), logs `target/ai2x-lab/arb4`: sov WIN 23395, all DRAW 40000,
  yuri DRAW 40000, amz1 WIN 27668, amz7 WIN 23438, amz13 WIN 25669, cut65 WIN 27032,
  death1 DRAW 60000 (4/4 vs 3/4), death7 DRAW 60000 (4/4 vs 4/4), powdrkeg LOSS 32898,
  roulette WIN 46185 (4/4 vs 0/4); all stopped=no, audit=0, domains=0xf, ops max 363196,
  flat120 no-bot `ironmarshal_sim=0` hash `d1d94e344859438c` (old engine baseline).
  Unit tests plan.rs 9/9, policy.rs 3/3.
- Completed upstream merge: branch `feature/merge-upstream-20270101` (from `main`
  `dfb5621c4e`) merged `upstream/main` `0a58ab3d39` (73 commits: #7365/#7364/#7363
  Viewer Gifts/ping/cheat menu, build version saves, Computer Takeover #7334, Phobos
  re-cloak/InitialStrength, etc.), fast-forwarded to `main` and pushed.
  Resolutions: i18n union (IronMarshal diagnostics + upstream stream/gift keys);
  ABI `PROPERTIES` keeps upstream list then IronMarshal 4 at end (runtime lookup by
  name); `GameOptions`/`SkirmishLaunchOptions`/`TacticalOptions` carry both
  `ironmarshal_pathfinding` and `computer_takeover`; snapshot header order is
  `compatibility, build_version, ironmarshal_sim`; history DAG combines both lines
  and ends at new current layout `0xE51C4D6B`; frozen fixture `E51C4D6B.sav` added
  with SHA256SUMS line; `storage::decode` uses `GameSnapshot::read_stored_header`;
  `client_reads` took upstream normalized sight; `LegacyCompatibleGameSnapshotHeader`
  metadata maps both `build_version` and `ironmarshal_sim` empty/0.
- Validation after merge: `cargo check -p vera20k --tests` OK; snapshot group
  `sim::snapshot` 246 passed/1 ignored (includes release saves, migration, history,
  ironmarshal save/load); `vera20k-ui` `skirmish_shell` 121 passed;
  `vera20k-skirmish-launch` 20 passed; `vera20k-sim-ext` `client_reads` 17 passed;
  `vera20k-sim-base` `game_options` 7 passed; `vera20k-sim-runtime`
  `sim::scenario_session` 14 passed; `vera20k-wasm-ext` property tests 2+4 passed.
  Merge conflicts resolved with no remaining `UU` files.
- Deployed playtest: `target/playtest/Bots/IronMarshal.wasm` = `7a281638` (backup
  `IronMarshal.wasm.bak-f332f553`). `target/playtest/vera20k.exe` still old engine
  build (Dec 31 01:27, before this upstream merge); not yet rebuilt/deployed.
- Residuals: playtest exe is stale relative to merged `main`; `docs/ironmarshal`
  matrix baseline (`flat120` hash `d1d94e344859438c`) was measured on the old engine
  and may differ on merged engine; PowDrKeg LOSS 32898 remains next battlefield target.
- Next: optionally rebuild playtest exe from merged `main` (`--no-default-features`
  release or fast runnable target), backup old exe, re-run sim-bench matrix and update
  docs baseline; otherwise continue AI 2.x stage 8 battlefield decisions.
