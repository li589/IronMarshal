# IronMarshal Bot

Wasm seat bot for VERA20K: economy, strategic and tactical layers (M5c defend micro). Decision
design: `docs/ironmarshal/AI-DESIGN.md`; route decision:
`docs/ironmarshal/AI-BOT-ROUTE.md`.

- `src/decision.rs` — pure, SDK-free decision core (HFSM mode machine,
  anti-hoard rules, build-order and utility scoring). Integer only,
  deterministic, weights in one place.
- `src/lib.rs` — observation/order adapter over `vera20k-sdk`
  (pinned git revision in `Cargo.toml`).

Behavior (M5b): deploy MCV; extended build order to three refineries /
three war factories with surplus-money conversion; harvesters 3 per
refinery, refineries placed by seen ore, idle harvesters sent back to
ore and threatened harvesters guarded; deep production queues trained
every visit; counter-composition from visible enemy counts (anti-air,
infantry cap); attack threshold scales with money/refineries, combat
production stops at the anti-hoard cap; defend mode when visible enemy
combat units approach the base, with tactical micro there (low-health
vehicles break off, healthy army focus-fires wounded attackers).
Attack waves stay one deathball: formation splits, focus chasing and
attack retreats were ablated on amazon and all lost a won game.
Fair play: enemy information only via `Visible`; no cheat orders
(`bot_audit` stays zero). Allied/Soviet/Yuri.

Difficulty tiers: the seat's room difficulty selects the tier --
easy (later waves, slower economy/reaction, no playbook), normal
(the tuned baseline), hard/Marshal (playbook gates relaxed).
Tiers only tune decision parameters; no money or fog cheats.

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
