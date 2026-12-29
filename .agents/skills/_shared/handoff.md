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

## Active checkpoint (2026-12-29)

- Worktree: `D:/temp_desktop/Proj/IronMarshal-brutal`, branch
  `feature/brutal-breakthrough` from fetched `origin/main` (`2b22cb80f7`).
  Never commit or push to `main`; do not push without user authority.
  Main checkout `D:/temp_desktop/Proj/IronMarshal` untouched (on `main`).
- Latest validated commit: `f9fffc575f` — `kirov_doc.rs` (`KIROV_DOC_ON=true`),
  oil economy + Kirov ZEP swarm recipe from VERA AI `--ai-report-dir`.
  Wins (audit zero, stopped=no, ops_max <=296k): `sov-brutal` 35373 (Brutal
  razed to 0), `cut65` 39550 (b26 lost 0), `amz1/7/13` 31.5k-35.8k.
  `flat120` final_hash `cd280674714a981d`, `ironmarshal_sim=0`. Details in
  `docs/ironmarshal/BENCH.md` "Brutal breakthrough" section.
- Build: worktree `python -m tools.cargo_run -- build --profile fast --bin
  sim-bench` (binary in `target/owned-worktrees/34a3228e043f27d0/fast`);
  Bot Wasm `cd bots/ironmarshal-bot && cargo build --release --target
  wasm32-unknown-unknown --offline`. Runner:
  `D:/temp_desktop/Proj/IronMarshal/target/brutal-lab/lab.py` (logs there).
- Residuals / next safe actions:
  1. `all-brutal` DEAD 12048: Allied `AIRCRAFT` is fast air on separate
     Aircraft factory queue; `kd_train` checked land `vq==0` so war
     factory never built Grizzly tanks. Add faction branch for Allied
     (land tank production + separate Aircraft queue) and check Yuri
     (`yuri-brutal` DEAD 39694).
  2. 4v4 Brutal losses + some seats `stopped=yes` on per-frame ops budget
     (500k cap): profile per-call `budget_left()` deltas to find and
     throttle single-frame ops spikes; never accept stopped bots.
  3. Multi-seed robustness of 1v1 Brutal wins; run independent critic
     before any PR. No pushes without explicit user authority.