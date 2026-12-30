# IronMarshal Bot

A deterministic Rust/Wasm computer seat for VERA20K. See the [active architecture](../../docs/ironmarshal/AI-2.0-ARCHITECTURE.md) and [validation](../../docs/ironmarshal/AI-2.0-VALIDATION.md).

`src/runtime/` owns the one active visit loop and the saved Bot state. `src/adapter/` binds observations, ordinary orders and refusal events. `src/world_model/` owns visible hostile observations and bounded memory; it never issues orders. The current policy routes to `economy/`, `operations/`, and `tactical/` through `strategic/`. Legacy logic remains separate and does not run alongside the active policy.

The default keeps the tested three-faction policy. Enemy object reads use the Bot house's current visibility; no money, prerequisites or production cheats. The SDK revision in `Cargo.toml` is pinned.

## Build

From this crate directory:

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release
# -> target/wasm32-unknown-unknown/release/ironmarshal_bot.wasm
```

Use the repository's shared build lock when running other worktrees. Copy the resulting binary into the game's `Bots/` folder only for deployment; the `.wasm` artifact is not committed. Use the same binary on every peer in a multiplayer match, and keep the original binary for resuming an existing match.

## Headless check

```sh
sim-bench --map amazon.mmx --scenario skirmish --computers 2 \
  --bot 1=bots/IronMarshal.wasm --seed 1 --ticks 40000 --watchers 1 \
  --difficulty normal,hard --ra2-dir /path/to/RA2YR
```

Inspect per-seat `bot` and `bot_audit` lines: `stopped=no`, all audit counters zero and operations well below 500000. `src/policy.rs` has standalone Rust tests so the pure policy can be tested without calling the Wasm host. Native `cargo test` for the whole crate is not a substitute for the Wasm integration runs.
