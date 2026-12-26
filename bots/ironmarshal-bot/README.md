# IronMarshal Bot (M5a)

Wasm seat bot for VERA20K: economy + strategic skeleton. Decision
design: `docs/ironmarshal/AI-DESIGN.md`; route decision:
`docs/ironmarshal/AI-BOT-ROUTE.md`.

- `src/decision.rs` — pure, SDK-free decision core (HFSM mode machine,
  anti-hoard rules, build-order and utility scoring). Integer only,
  deterministic, weights in one place.
- `src/lib.rs` — observation/order adapter over `vera20k-sdk`
  (pinned git revision in `Cargo.toml`).

Behavior (M5a): deploy MCV; build order power → barracks → refinery →
war factory → radar/airforce → second refinery → lab → more power;
maintain harvesters (2 per refinery); combat production stops at the
anti-hoard cap; attack waves at the threshold with a home reserve;
defend mode when visible enemy combat units approach the base.
Fair play: enemy information only via `Visible`; no cheat orders
(`bot_audit` stays zero). Allied/Soviet/Yuri.

## Build

```sh
rustup target add wasm32-unknown-unknown
cargo build --release
# -> target/wasm32-unknown-unknown/release/ironmarshal_bot.wasm
```

Copy/rename to `IronMarshal.wasm` in the game's `Bots/` folder; it
then appears in Skirmish computer rows. The `.wasm` artifact is not
committed.

## Headless check

```sh
sim-bench --map amazon.mmx --scenario skirmish --computers 2 \
  --bot 1=bots/IronMarshal.wasm --seed 1 --ticks 40000 --watchers 1 \
  --ra2-dir <RA2YR dir>
```

Watch the `bot` / `bot_audit` summary lines: `stopped=no`,
`ops_max` far below 500000, audit all zero.
