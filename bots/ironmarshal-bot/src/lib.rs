//! IronMarshal Bot (bot tiers): a Wasm seat bot with economy, strategic and
//! tactical layers. It deploys its MCV, follows a build order (power, barracks,
//! refinery, war factory, radar/airforce, second refinery, lab, more
//! power), maintains harvesters, refuses to hoard (combat production
//! stops at a cap and the army is spent on attack waves), and switches
//! between develop / attack / defend modes (HFSM in `decision.rs`).
//!
//! Fair play: enemy information is only read through `Visible` (current
//! sight) for the bot's own viewpoint; start positions are public map
//! knowledge. No AddMoney / InstantProduction / IgnorePrerequisites:
//! `bot_audit` must stay all zero.
//!
//! The decision core (`decision.rs`) is SDK-free integer logic; this
//! file is only the observation/order adapter.
#![no_std]

mod decision;

use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

use decision::Mode;
use vera20k_sdk::prelude::*;
use vera20k_sdk::{Global, NO_HANDLE, get};

// ------------------------------------------------------------ Constants

/// `RefuseReason` "cannot place".
const REASON_CANNOT_PLACE: i64 = 7;
/// `Factory.<Kind>` indices `TakeProduct` takes.
const KIND_INFANTRY: i64 = 2;
const KIND_VEHICLE: i64 = 3;
const KIND_AIRCRAFT: i64 = 5;
/// M5e-1 ablation switches (bench variants flip these).
const HARASS_ON: bool = true;
const AIR_ON: bool = true;
/// M5d ablation switches.
const IM_HARASS_ON: bool = true;
const CRISIS_ON: bool = true;
/// M5e-2 ablation switches.
const AMBUSH_ON: bool = true;
const DUAL_ON: bool = true;
const WEIJIU_ON: bool = true;
/// M5e-3 ablation switches.
const HERO_ON: bool = true;
const KITE_ON: bool = true;
/// Opening ablation switches.
const OPEN_SCOUT_ON: bool = true;
const OPEN_CRATE_ON: bool = true;
const OPEN_NEUTRAL_ON: bool = true;
const OPEN_CLOSE_ON: bool = true;
const LURE_ON: bool = true;
/// The dispatch key of the bot's one trigger.
const ON_REFUSED: i32 = 1;
/// A scouted start counts as reached within this many cells.
const ARRIVED: i64 = 6;
const SCOUT_TIMEOUT: i64 = 3000;

// --------------------------------------------------------------- Memory
// Module memory is saved with the match and hashed, so plain statics are
// safe state.

fn ld(a: &AtomicI64) -> i64 {
    a.load(Relaxed)
}

fn st(a: &AtomicI64, value: i64) {
    a.store(value, Relaxed)
}

static ME: AtomicI64 = AtomicI64::new(0);
/// Seat difficulty tier code (0 easy / 1 normal / 2 hard), read once
/// in start() from the house Difficulty property; -1 until read.
static TIER: AtomicI64 = AtomicI64::new(-1);
static TICK_COUNT: AtomicI64 = AtomicI64::new(0);
static SIDE: AtomicI64 = AtomicI64::new(-1);
static ON_MAP: AtomicI64 = AtomicI64::new(-1);
static VISITS: AtomicI64 = AtomicI64::new(0);
static DEPLOY_FRAME: AtomicI64 = AtomicI64::new(0);
static PLACE_FAILS: AtomicI64 = AtomicI64::new(0);
static PLACE_NOCAND: AtomicI64 = AtomicI64::new(0);
static PLACE_OK: AtomicI64 = AtomicI64::new(0);
static PLACE_LOG_FRAME: AtomicI64 = AtomicI64::new(-100000);
static MODE: AtomicI64 = AtomicI64::new(0);
static WAVE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static WAVES: AtomicI64 = AtomicI64::new(0);
static SCOUT: AtomicI64 = AtomicI64::new(0);
static SCOUT_TARGET: AtomicI64 = AtomicI64::new(0);
static SCOUT_SINCE: AtomicI64 = AtomicI64::new(0);
/// Build-order entry currently being skipped after repeated queue
/// refusals (prerequisite not met yet), and until when.
static SKIP_ENTRY: AtomicI64 = AtomicI64::new(-1);
static SKIP_UNTIL: AtomicI64 = AtomicI64::new(0);
static QUEUE_TRIES: AtomicI64 = AtomicI64::new(0);
static QUEUE_ENTRY: AtomicI64 = AtomicI64::new(-1);
static QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static QUEUE_REFUSED: AtomicI64 = AtomicI64::new(0);
/// Visible enemy composition (updated in strategy, read in train).
static ENEMY_AIR: AtomicI64 = AtomicI64::new(0);
static ENEMY_INF: AtomicI64 = AtomicI64::new(0);
static ENEMY_VEH: AtomicI64 = AtomicI64::new(0);
static GUARD_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// M5c tactical state: current focus target, wave size at launch, and
/// the low-health retreat list (handles + per-unit timeout frame).
static FOCUS: AtomicI64 = AtomicI64::new(0);
static FOCUS_FRAME: AtomicI64 = AtomicI64::new(-100000);
static RETREATING: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
static RETREAT_UNTIL: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
/// M5e-1 enemy intel memory (visible harvesters/refinery, timestamped)
/// and playbook squad state.
static INTEL_CELL: AtomicI64 = AtomicI64::new(0);
static INTEL_FRAME: AtomicI64 = AtomicI64::new(-100000);
static INTEL_HARVESTERS: AtomicI64 = AtomicI64::new(0);
static INTEL_REFINERY: AtomicI64 = AtomicI64::new(0);
static HARASS: [AtomicI64; 6] = [const { AtomicI64::new(0) }; 6];
static HARASS_START: AtomicI64 = AtomicI64::new(0);
static HARASS_SINCE: AtomicI64 = AtomicI64::new(0);
static HARASS_UNTIL: AtomicI64 = AtomicI64::new(0);
static HARASS_COUNT: AtomicI64 = AtomicI64::new(0);
static HARASS_EXITS: AtomicI64 = AtomicI64::new(0);
static AIR_SINCE: AtomicI64 = AtomicI64::new(0);
static AIR_UNTIL: AtomicI64 = AtomicI64::new(0);
static AIR_COUNT: AtomicI64 = AtomicI64::new(0);
static AIR_TARGET: AtomicI64 = AtomicI64::new(0);
static AIR_START_HP: AtomicI64 = AtomicI64::new(0);
/// M5d influence map / crisis state.
static ENEMY_POWER_NEAR: AtomicI64 = AtomicI64::new(0);
static ENEMY_POWER_INTEL: AtomicI64 = AtomicI64::new(0);
static ENEMY_PEAK_CELL: AtomicI64 = AtomicI64::new(0);
static CRISIS_EVALS: AtomicI64 = AtomicI64::new(0);
static RELOCATIONS: AtomicI64 = AtomicI64::new(0);
static RELOCATE_CELL: AtomicI64 = AtomicI64::new(0);
static RELOCATE_SINCE: AtomicI64 = AtomicI64::new(0);
static RELOCATE_ESCORT_FRAME: AtomicI64 = AtomicI64::new(0);
static EXPAND_TRIES: AtomicI64 = AtomicI64::new(0);
static EXPAND_DEPLOY_TRIES: AtomicI64 = AtomicI64::new(0);
static EXPAND_DEPLOY_FRAME: AtomicI64 = AtomicI64::new(0);
static BOTTLENECK_CONTESTED: AtomicI64 = AtomicI64::new(-1);
static BOTTLENECK_WAIT: AtomicI64 = AtomicI64::new(0);
/// M5e-2 playbook state: ambush / dual-route flank / besiege-to-rescue.
static ENEMY_POWER_TOTAL: AtomicI64 = AtomicI64::new(0);
static AMBUSH: [AtomicI64; 12] = [const { AtomicI64::new(0) }; 12];
static AMBUSH_START: AtomicI64 = AtomicI64::new(0);
static AMBUSH_SINCE: AtomicI64 = AtomicI64::new(0);
static AMBUSH_UNTIL: AtomicI64 = AtomicI64::new(0);
static AMBUSH_COUNT: AtomicI64 = AtomicI64::new(0);
static AMBUSH_TRIGGERS: AtomicI64 = AtomicI64::new(0);
static AMBUSH_EXITS: AtomicI64 = AtomicI64::new(0);
static AMBUSH_CELL: AtomicI64 = AtomicI64::new(0);
static DUAL: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
static DUAL_START: AtomicI64 = AtomicI64::new(0);
static DUAL_SINCE: AtomicI64 = AtomicI64::new(0);
static DUAL_UNTIL: AtomicI64 = AtomicI64::new(0);
static DUAL_COUNT: AtomicI64 = AtomicI64::new(0);
static DUAL_EXITS: AtomicI64 = AtomicI64::new(0);
static DUAL_CELL: AtomicI64 = AtomicI64::new(0);
static WEIJIU_SINCE: AtomicI64 = AtomicI64::new(0);
static WEIJIU_UNTIL: AtomicI64 = AtomicI64::new(0);
static WEIJIU_COUNT: AtomicI64 = AtomicI64::new(0);
static WEIJIU_EXITS: AtomicI64 = AtomicI64::new(0);
static WEIJIU_SUCCESS: AtomicI64 = AtomicI64::new(0);
/// M5e-3 playbook state: hero + escort, kite, defensive lure.
static HERO_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
static ESCORT: [AtomicI64; 6] = [const { AtomicI64::new(0) }; 6];
static HERO_SINCE: AtomicI64 = AtomicI64::new(0);
static HERO_UNTIL: AtomicI64 = AtomicI64::new(0);
static HERO_SORTIES: AtomicI64 = AtomicI64::new(0);
static HERO_RETREATS: AtomicI64 = AtomicI64::new(0);
static HERO_SEEN: AtomicI64 = AtomicI64::new(0);
static KITE_SINCE: AtomicI64 = AtomicI64::new(0);
static KITE_UNTIL: AtomicI64 = AtomicI64::new(0);
static KITE_COUNT: AtomicI64 = AtomicI64::new(0);
static KITE_EXITS: AtomicI64 = AtomicI64::new(0);
static KITE_UNIT: AtomicI64 = AtomicI64::new(0);
static KITE_START_HP: AtomicI64 = AtomicI64::new(0);
static KITE_PROBED: AtomicI64 = AtomicI64::new(0);
static LURE_UNIT: AtomicI64 = AtomicI64::new(0);
static LURE_SINCE: AtomicI64 = AtomicI64::new(0);
static LURE_UNTIL: AtomicI64 = AtomicI64::new(0);
static LURE_COUNT: AtomicI64 = AtomicI64::new(0);
static LURE_SUCCESS: AtomicI64 = AtomicI64::new(0);
static LURE_EXITS: AtomicI64 = AtomicI64::new(0);
/// Playtest-fix state (2026-12-26 feedback).
static HARV_HANDLE: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
static HARV_CELL: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
static HARV_SINCE: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
static HARV_RECOVERED: AtomicI64 = AtomicI64::new(0);
static EXPAND_CELL: AtomicI64 = AtomicI64::new(0);
static EXPAND_SINCE: AtomicI64 = AtomicI64::new(0);
static EXPAND_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
static EXPANSIONS: AtomicI64 = AtomicI64::new(0);
static EXPAND_YARDS_BEFORE: AtomicI64 = AtomicI64::new(0);
static ENGINEER_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
static VEH_READY_SINCE: AtomicI64 = AtomicI64::new(-1);
static EXIT_EVALS: AtomicI64 = AtomicI64::new(0);
static EXIT_BLOCKED: AtomicI64 = AtomicI64::new(0);
static SOLD_BLOCKERS: AtomicI64 = AtomicI64::new(0);
static SELL_FRAME: AtomicI64 = AtomicI64::new(-100000);
static BRIDGE_BLOWS: AtomicI64 = AtomicI64::new(0);
static BRIDGE_BLOW_FRAME: AtomicI64 = AtomicI64::new(-100000);
static BRIDGE_REPAIRS: AtomicI64 = AtomicI64::new(0);
static BRIDGE_REPAIR_FRAME: AtomicI64 = AtomicI64::new(-100000);
static ALLY_EVALS: AtomicI64 = AtomicI64::new(0);
static ALLY_AIDS: AtomicI64 = AtomicI64::new(0);
static ALLY_AID_FRAME: AtomicI64 = AtomicI64::new(-100000);
static ALLY_COORD: AtomicI64 = AtomicI64::new(0);
static ALLY_SEEN_MAX: AtomicI64 = AtomicI64::new(0);
static ALLY_THREAT_MAX: AtomicI64 = AtomicI64::new(0);
static ALLY_RELOC: AtomicI64 = AtomicI64::new(0);
/// Own-congestion self-adjustment (Logan screenshot: own army +
/// harvesters jammed on a bridge -- single-side jam is fixable by
/// strategy alone).
static CONG_HANDLE: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
static CONG_CELL: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
static CONG_SINCE: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
static CONGESTION_DETECT: AtomicI64 = AtomicI64::new(0);
static CONGESTION_ADJUST: AtomicI64 = AtomicI64::new(0);
static CONGESTION_RECOVERED: AtomicI64 = AtomicI64::new(0);
static CONGESTION_FRAME: AtomicI64 = AtomicI64::new(-100000);
static REGROUP_FRAME: AtomicI64 = AtomicI64::new(-1);
static REGROUP_CELL: AtomicI64 = AtomicI64::new(0);
static AIR_INTEL_FRAME: AtomicI64 = AtomicI64::new(-100000);
static AIR_INTEL_COUNT: AtomicI64 = AtomicI64::new(0);
static NAVAL_SORTIES: AtomicI64 = AtomicI64::new(0);
static NAVAL_SORTIE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static WATER_CHECK_FRAME: AtomicI64 = AtomicI64::new(-100000);
static WATER_NEAR: AtomicI64 = AtomicI64::new(0);
/// Combined-arms state: visible enemy air power/count near the yard
/// (Kirov-group crisis input) and lifetime production counters.
static ENEMY_AIR_POWER_NEAR: AtomicI64 = AtomicI64::new(0);
static ENEMY_AIR_NEAR: AtomicI64 = AtomicI64::new(0);
static QUEUED_VEHICLES: AtomicI64 = AtomicI64::new(0);
static QUEUED_AA: AtomicI64 = AtomicI64::new(0);
/// Bot-hardening state: threat merged into the composition scan
/// (one enemy scan per strategy visit, not two), crisis trigger
/// accounting, per-frame standing-count cache (ops throttle), and
/// the expansion MCV escort frame.
static THREAT_NEAR: AtomicI64 = AtomicI64::new(0);
static CRISIS_AIR_EVALS: AtomicI64 = AtomicI64::new(0);
static CRISIS_GROUND_EVALS: AtomicI64 = AtomicI64::new(0);
static CRISIS_DEST_NONE: AtomicI64 = AtomicI64::new(0);
static COUNT_CACHE: [AtomicI64; SLOTS] = [const { AtomicI64::new(-1) }; SLOTS];
static COUNT_FRAME: AtomicI64 = AtomicI64::new(-1);
static EXPAND_ESCORT_FRAME: AtomicI64 = AtomicI64::new(-100000);
static DEPLOY_TRIES: AtomicI64 = AtomicI64::new(0);
/// Crisis-survival state: far-radius threat (early warning before the
/// group enters the 30/45-cell near rings), relocation arrival stamp
/// for the post-move rebuild priority, and stop-loss sell accounting.
static ENEMY_POWER_FAR: AtomicI64 = AtomicI64::new(0);
static ENEMY_AIR_POWER_FAR: AtomicI64 = AtomicI64::new(0);
static ENEMY_AIR_FAR: AtomicI64 = AtomicI64::new(0);
static ENEMY_PEAK_FAR_CELL: AtomicI64 = AtomicI64::new(0);
static RELOCATE_ARRIVED_FRAME: AtomicI64 = AtomicI64::new(-100000);
static CRISIS_SOLD: AtomicI64 = AtomicI64::new(0);
/// Distinct enemy houses with combat units within 45 cells
/// (bot-hardening2: multi-house convergence is the 1v3 signature
/// that separates a doomed yard from one staging army).
static ENEMY_HOUSES_NEAR: AtomicI64 = AtomicI64::new(0);
static RELOCATE_YARD_SOLD: AtomicI64 = AtomicI64::new(0);
/// Superweapon state: launches fired, ready sightings, last launch
/// frame (double-fire guard), chrono two-stage stamp.
static SW_LAUNCHES: AtomicI64 = AtomicI64::new(0);
static SW_READY_SEEN: AtomicI64 = AtomicI64::new(0);
static SW_LAST_FRAME: AtomicI64 = AtomicI64::new(-100000);
static SW_CHRONO_SINCE: AtomicI64 = AtomicI64::new(-100000);
static SW_QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Multi-front state: cached map span (start-waypoint diameter),
/// current sector count, peak simultaneous offensive lines.
static MAP_SPAN: AtomicI64 = AtomicI64::new(0);
static MF_SECTORS: AtomicI64 = AtomicI64::new(1);
static MF_PEAK: AtomicI64 = AtomicI64::new(0);
static MF_EVALS: AtomicI64 = AtomicI64::new(0);
/// Air-line probe counters (air-line round): production gate
/// blocks, money peak once other gates pass, queue attempts,
/// strike blocks, wing ammo peak. Diagnosis before tuning.
static AIR_EVALS: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_MONEY: AtomicI64 = AtomicI64::new(0);
static AIR_MONEY_MAX: AtomicI64 = AtomicI64::new(0);
static AIR_QUEUED: AtomicI64 = AtomicI64::new(0);
static AIR_ORDER_ERR: AtomicI64 = AtomicI64::new(0);
static AIR_QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static AIR_AMMO_MAX: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_WING: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_AMMO: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_INTEL: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_FRONT: AtomicI64 = AtomicI64::new(0);
static AIR_BLOCK_OTHER: AtomicI64 = AtomicI64::new(0);
/// Own pipeline accounting: Factory_Aircraft_Queued reads 0 while
/// an airframe is in production (same quirk as superweapon
/// buildings), so standing+queued kept re-queueing every 900
/// frames and eight Kirovs came down the pipe, starving armor
/// (v1 probe seed7: air 8, main vehicles 3, waves stopped).
static AIR_PIPELINE: AtomicI64 = AtomicI64::new(0);
static AIR_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
static AIR_PIPELINE_SINCE: AtomicI64 = AtomicI64::new(-100000);
static DUAL_MAIN_CELL: AtomicI64 = AtomicI64::new(0);
static WAVE_TARGET_CELL: AtomicI64 = AtomicI64::new(0);
static SW_REFUSED: AtomicI64 = AtomicI64::new(0);
static SW_CHECK_FRAME: AtomicI64 = AtomicI64::new(-100000);
static REBUILD_SLOT: AtomicI64 = AtomicI64::new(-1);
static REBUILD_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Opening playbook state (2026-12-27 Logan): scout dog/brute +
/// starting-infantry fog probe, crate pickup, neutral tech capture
/// (oil/hospital/machine shop/airport/bridge hut), garrison via
/// Command::Enter, close-start branch (bunker/rush). Counters are
/// the acceptance evidence; every dispatch is counted.
static OPEN_SCOUT: [AtomicI64; 2] = [const { AtomicI64::new(0) }; 2];
static OPEN_SCOUT_CELL: AtomicI64 = AtomicI64::new(0);
static OPEN_SCOUT_SINCE: AtomicI64 = AtomicI64::new(0);
static OPEN_SCOUT_LEG: AtomicI64 = AtomicI64::new(0);
static OPEN_SCOUT_ORDERS: AtomicI64 = AtomicI64::new(0);
static OPEN_SCOUT_REACHED: AtomicI64 = AtomicI64::new(0);
static OPEN_SCOUT_QUEUED: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_SEEN: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_DISPATCH: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_TAKEN: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_CELL: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_UNIT: AtomicI64 = AtomicI64::new(0);
static OPEN_CRATE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static OPEN_CRATE_SEEN_CELL: AtomicI64 = AtomicI64::new(0);
static OPEN_OVERLAY_PROBE: AtomicI64 = AtomicI64::new(0);
static OPEN_NEUTRAL_SEEN: AtomicI64 = AtomicI64::new(0);
static OPEN_NEUTRAL_CELL: AtomicI64 = AtomicI64::new(0);
static OPEN_CAPTURE_DISPATCH: AtomicI64 = AtomicI64::new(0);
static OPEN_CAPTURED: AtomicI64 = AtomicI64::new(0);
static OPEN_CAPTURE_TARGET: AtomicI64 = AtomicI64::new(0);
static OPEN_CAPTURE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static OPEN_ENG_EARLY: AtomicI64 = AtomicI64::new(0);
static OPEN_CLOSE: AtomicI64 = AtomicI64::new(0);
static OPEN_NEAREST_START: AtomicI64 = AtomicI64::new(0);
static OPEN_GARRISON_DISPATCH: AtomicI64 = AtomicI64::new(0);
static OPEN_GARRISONED: AtomicI64 = AtomicI64::new(0);
static OPEN_GARRISON_TARGET: AtomicI64 = AtomicI64::new(0);
static OPEN_GARRISON_FRAME: AtomicI64 = AtomicI64::new(-100000);
static OPEN_STEAL_DISPATCH: AtomicI64 = AtomicI64::new(0);
static OPEN_FRAME: AtomicI64 = AtomicI64::new(-100000);
static OPEN_BUNKER_FRAME: AtomicI64 = AtomicI64::new(-100000);
static OPEN_BUNKER_QUEUED: AtomicI64 = AtomicI64::new(0);
static OPEN_NEUTRAL_PROBE: AtomicI64 = AtomicI64::new(0);
/// Neutral tech building type refs (oil, machine shop, hospital,
/// airport, bridge hut) resolved in start().
static TECH_TYPES: [AtomicI64; 5] = [const { AtomicI64::new(0) }; 5];

fn me() -> House {
    House(ld(&ME))
}

fn on_map() -> Prop {
    Prop(ld(&ON_MAP) as i32)
}

fn tier() -> decision::Tier {
    decision::tier_params(ld(&TIER))
}

fn mode() -> Mode {
    Mode::from_code(ld(&MODE))
}

// ---------------------------------------------------------------- Sides

struct Side {
    mcv: &'static str,
    yard: &'static str,
    power: &'static str,
    barracks: &'static str,
    refinery: &'static str,
    war_factory: &'static str,
    radar: &'static str,
    lab: &'static str,
    harvester: &'static str,
    infantry: &'static str,
    vehicle: &'static str,
    vehicle2: &'static str,
    anti_air: &'static str,
    defense: &'static str,
    aircraft: &'static str,
    hero: &'static str,
    engineer: &'static str,
    shipyard: &'static str,
    naval: &'static str,
    support: &'static str,
    infantry2: &'static str,
    naval2: &'static str,
    aa_defense: &'static str,
    depot: &'static str,
    /// Superweapon buildings + their [SuperWeaponTypes] section names.
    /// The engine/SDK surface already exists end to end (host
    /// `find` scope 8 `SuperWeapons` with Ready/ChargePercent props,
    /// order kind 19, SDK `Find::super_weapons` /
    /// `TypeRef::super_weapon` / `Order::launch_super_weapon`); the
    /// bot simply never built or fired one.
    super1: &'static str,
    super1_sw: &'static str,
    super2: &'static str,
    super2_sw: &'static str,
    fast_air: bool,
    /// Opening scout: attack dog (Soviet/Allied), brute (Yuri).
    scout: &'static str,
}

const SIDES: [Side; 3] = [
    Side {
        mcv: "SMCV",
        yard: "NACNST",
        power: "NAPOWR",
        barracks: "NAHAND",
        refinery: "NAREFN",
        war_factory: "NAWEAP",
        radar: "NARADR",
        lab: "NATECH",
        harvester: "HARV",
        infantry: "E2",
        vehicle: "HTNK",
        vehicle2: "APOC",
        anti_air: "HTK",
        defense: "TESLA",
        aircraft: "ZEP",
        hero: "BORIS",
        engineer: "SENGINEER",
        shipyard: "NAYARD",
        naval: "SUB",
        support: "V3",
        infantry2: "FLAKT",
        naval2: "DRED",
        aa_defense: "NAFLAK",
        depot: "NADEPT",
        super1: "NAMISL",
        super1_sw: "NukeSpecial",
        super2: "NAIRON",
        super2_sw: "IronCurtainSpecial",
        fast_air: false,
        scout: "DOG",
    },
    Side {
        mcv: "AMCV",
        yard: "GACNST",
        power: "GAPOWR",
        barracks: "GAPILE",
        refinery: "GAREFN",
        war_factory: "GAWEAP",
        radar: "GAAIRC",
        lab: "GATECH",
        harvester: "CMIN",
        infantry: "E1",
        vehicle: "MTNK",
        vehicle2: "SREF",
        anti_air: "FV",
        defense: "ATESLA",
        aircraft: "ORCA",
        hero: "TANYA",
        engineer: "ENGINEER",
        shipyard: "GAYARD",
        naval: "DEST",
        support: "MGTK",
        infantry2: "GGI",
        naval2: "CARRIER",
        aa_defense: "GAPILL",
        depot: "GADEPT",
        super1: "GAWEAT",
        super1_sw: "LightningStormSpecial",
        super2: "GACSPH",
        super2_sw: "ChronoSphereSpecial",
        fast_air: true,
        scout: "ADOG",
    },
    Side {
        mcv: "PCV",
        yard: "YACNST",
        power: "YAPOWR",
        barracks: "YABRCK",
        refinery: "YAREFN",
        war_factory: "YAWEAP",
        radar: "YAGRND",
        lab: "YATECH",
        harvester: "SMIN",
        infantry: "INIT",
        vehicle: "YTNK",
        vehicle2: "YHVR",
        anti_air: "YGAT",
        defense: "YAPSYT",
        aircraft: "DISC",
        hero: "YURIPR",
        engineer: "YENGINEER",
        shipyard: "YAYARD",
        naval: "BOOMER",
        support: "MAGNET",
        infantry2: "BRUTE",
        naval2: "BOOMER",
        aa_defense: "YAGGUN",
        depot: "YADEPT",
        super1: "YAPPET",
        super1_sw: "PsychicDominatorSpecial",
        // Genetic Mutator has no dedicated building in stock YR
        // rules; it is granted alongside the dominator/lab chain.
        // Empty building name = fire-only slot.
        super2: "",
        super2_sw: "GeneticMutatorSpecial",
        fast_air: true,
        scout: "BRUTE",
    },
];

const MCV: usize = 0;
const YARD: usize = 1;
const POWER: usize = 2;
const BARRACKS: usize = 3;
const REFINERY: usize = 4;
const WAR_FACTORY: usize = 5;
const RADAR: usize = 6;
const LAB: usize = 7;
const HARVESTER: usize = 8;
const INFANTRY: usize = 9;
const VEHICLE: usize = 10;
const VEHICLE2: usize = 11;
const DEFENSE: usize = 12;
const ANTI_AIR: usize = 13;
const AIRCRAFT: usize = 14;
const HERO: usize = 15;
const ENGINEER: usize = 16;
const SHIPYARD: usize = 17;
const NAVAL: usize = 18;
const SUPPORT: usize = 19;
const INFANTRY2: usize = 20;
const NAVAL2: usize = 21;
const AA_DEFENSE: usize = 22;
const DEPOT: usize = 23;
const SUPER1: usize = 24;
const SUPER2: usize = 25;
const SCOUT_UNIT: usize = 26;
const SLOTS: usize = 27;
/// Resolved [SuperWeaponTypes] refs per side (super1, super2, chrono warp).
static SW_TYPES: [[AtomicI64; 3]; 3] = [const { [const { AtomicI64::new(0) }; 3] }; 3];

/// Build order: (slot, standing target). The second refinery is the
/// M5a expansion step; deeper expansion is M5b.
const BUILD_ORDER: [(usize, i64); 19] = [
    (POWER, 1),
    (BARRACKS, 1),
    (REFINERY, 1),
    (WAR_FACTORY, 1),
    (RADAR, 1),
    (REFINERY, 2),
    (WAR_FACTORY, 2),
    // Economy first (1v1 brutal diagnosis): refineries stuck at
    // 2, money pinned at 0, lab standing with veh2/support never
    // queued for lack of the money gate. Third refinery and the
    // depot (MCV unlock) come before the lab now.
    (REFINERY, 3),
    // Service depot unlocks MCV production (MCV prerequisite is
    // war factory + depot, not the lab): without it expansion
    // MCV queue orders are refused forever. Moving it before
    // radar ablated bot-hardening2 (1v3 spent 20764 -> 13322,
    // infantry-heavy army, insurance MCV still never queued).
    (DEPOT, 1),
    (LAB, 1),
    (DEFENSE, 2),
    (WAR_FACTORY, 3),
    (BARRACKS, 2),
    (POWER, 3),
    (DEFENSE, 4),
    (REFINERY, 5),
    (WAR_FACTORY, 5),
    (POWER, 5),
    (DEFENSE, 8),
];

/// Allied build order (bot-hardening): second refinery before
/// radar/airforce, and explicit power steps before radar/lab.
/// Baseline Allied seat (amazon seed7) never built radar/lab/
/// defense at all -- buildings stuck at 7, entry 4 (radar) refused
/// for the whole match on one GAPOWR (200 output vs refinery x2 +
/// war factory x2 + barracks drain, radar would push it negative).
/// Soviet/Yuri keep BUILD_ORDER.
const BUILD_ORDER_ALLIED: [(usize, i64); 19] = [
    (POWER, 1),
    (BARRACKS, 1),
    (REFINERY, 1),
    (WAR_FACTORY, 1),
    (REFINERY, 2),
    (POWER, 2),
    (RADAR, 1),
    // Prism towers right after radar: Grizzly cannot trade with
    // Rhino in the open, so the Allied base needs static defense
    // before the second war factory / lab spend.
    (DEFENSE, 2),
    (WAR_FACTORY, 2),
    (POWER, 3),
    (LAB, 1),
    (DEPOT, 1),
    (REFINERY, 3),
    (WAR_FACTORY, 3),
    (BARRACKS, 2),
    (DEFENSE, 4),
    (REFINERY, 5),
    (WAR_FACTORY, 5),
    (DEFENSE, 8),
];

fn build_order() -> &'static [(usize, i64); 19] {
    if ld(&SIDE) == 1 {
        &BUILD_ORDER_ALLIED
    } else {
        &BUILD_ORDER
    }
}

static TYPES: [[AtomicI64; SLOTS]; 3] = [const { [const { AtomicI64::new(0) }; SLOTS] }; 3];

fn ty(slot: usize) -> TypeRef {
    let side = ld(&SIDE).max(0) as usize;
    TypeRef(ld(&TYPES[side][slot]))
}

// -------------------------------------------------------------- Searches

fn owned(house: House, ty: TypeRef) -> Techno {
    if ty.is_none() {
        return Techno(NO_HANDLE);
    }
    Techno(Find::objects().owned_by(house).of_type(ty).first())
}

fn side_of(house: House) -> Option<usize> {
    (0..SIDES.len()).find(|&side| {
        [MCV, YARD, INFANTRY, VEHICLE]
            .iter()
            .any(|&slot| !owned(house, TypeRef(ld(&TYPES[side][slot]))).is_none())
    })
}

/// Standing (on-map) count of one of the bot's types. The factory-held
/// off-map building is excluded by the OnMap filter.
fn count_standing(slot: usize) -> i64 {
    // Ops throttle: train + build/strategy run in the same visit
    // and each recounts every slot; cache standing counts per
    // frame. Standing counts change at most a unit exit per
    // frame, so a same-frame cache is exact enough for queueing.
    let now = i64::from(frame());
    if ld(&COUNT_FRAME) != now {
        st(&COUNT_FRAME, now);
        for cached in COUNT_CACHE.iter() {
            st(cached, -1);
        }
    } else if ld(&COUNT_CACHE[slot]) >= 0 {
        return ld(&COUNT_CACHE[slot]);
    }
    let t = ty(slot);
    if t.is_none() {
        st(&COUNT_CACHE[slot], 0);
        return 0;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut total = 0i64;
    loop {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        total += count as i64;
        if next == 0 {
            break;
        }
        after = next;
    }
    st(&COUNT_CACHE[slot], total);
    total
}

fn collect(slot: usize, army: &mut [Techno], mut len: usize) -> usize {
    let t = ty(slot);
    if t.is_none() {
        return len;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 16];
    let mut after = 0;
    while len < army.len() {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &unit in &page[..count] {
            if len < army.len() {
                army[len] = Techno(unit);
                len += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    len
}

fn army_size() -> i64 {
    count_standing(INFANTRY)
        + count_standing(INFANTRY2)
        + count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(ANTI_AIR)
        + count_standing(SUPPORT)
}

fn distance2(a: Cell, b: Cell) -> i64 {
    let dx = i64::from(a.x()) - i64::from(b.x());
    let dy = i64::from(a.y()) - i64::from(b.y());
    dx * dx + dy * dy
}

// ----------------------------------------------------------------- Start

fn start() {
    for (side, names) in SIDES.iter().enumerate() {
        let all = [
            names.mcv,
            names.yard,
            names.power,
            names.barracks,
            names.refinery,
            names.war_factory,
            names.radar,
            names.lab,
            names.harvester,
            names.infantry,
            names.vehicle,
            names.vehicle2,
            names.defense,
            names.anti_air,
            names.aircraft,
            names.hero,
            names.engineer,
            names.shipyard,
            names.naval,
            names.support,
            names.infantry2,
            names.naval2,
            names.aa_defense,
            names.depot,
            names.super1,
            names.super2,
            names.scout,
        ];
        for (slot, name) in all.iter().enumerate() {
            if let Ok(found) = TypeRef::techno_type(name) {
                st(&TYPES[side][slot], found.0);
            }
        }
    }
    for (side, names) in SIDES.iter().enumerate() {
        for (slot, name) in [names.super1_sw, names.super2_sw, "ChronoWarpSpecial"]
            .iter()
            .enumerate()
        {
            if let Ok(found) = TypeRef::super_weapon(name) {
                st(&SW_TYPES[side][slot], found.0);
            }
        }
    }
    for (slot, name) in ["CAOILD", "CAMACH", "CAHOSP", "CAAIRP", "CABHUT"]
        .iter()
        .enumerate()
    {
        if let Ok(found) = TypeRef::techno_type(name) {
            st(&TECH_TYPES[slot], found.0);
        }
    }
    // Yuri Prime type name varies by rules set; fall back to YURI.
    if ld(&TYPES[2][HERO]) == 0 {
        if let Ok(found) = TypeRef::techno_type("YURI") {
            st(&TYPES[2][HERO], found.0);
        }
    }
    st(&ON_MAP, Prop::named("OnMap").map_or(-1, |p| i64::from(p.0)));
    let seat = Prop::named("SeatHouse").and_then(|prop| get(Global, prop));
    let Ok(house) = seat.map(House) else {
        log("ironmarshal: no seat");
        return;
    };
    if house.is_none() {
        log("ironmarshal: no seat");
        return;
    }
    st(&ME, house.0);
    let difficulty = Prop::named("Difficulty")
        .and_then(|prop| get(house, prop))
        .unwrap_or(1);
    st(&TIER, difficulty);
    // Country-specific radar/airforce types: Americans cannot build
    // GAAIRC (ForbiddenHouses) -- their airforce HQ is AMRADR, and
    // without it radar/lab/defense never unlock (Allied-seat
    // baseline buildings stuck at 7). Koreans keep GAAIRC (bench
    // verified radar builds); other Allied countries use GAAIRC.
    if let Ok(country_ref) = get(house, Prop::Country) {
        let mut buf = [0u8; 32];
        if let Ok(country) = vera20k_sdk::name_of(
            vera20k_sdk::NameKind::Country,
            TypeRef(country_ref).id(),
            &mut buf,
        ) {
            Line::new()
                .text("ironmarshal: country ")
                .text(country)
                .log();
            if country == "Americans" {
                if let Ok(found) = TypeRef::techno_type("AMRADR") {
                    st(&TYPES[1][RADAR], found.0);
                }
            }
        }
    }
    Line::new()
        .text("ironmarshal: seated on house ")
        .num(get(house, Prop::Index).unwrap_or(-1))
        .text(" tier ")
        .text(tier().name())
        .log();
    let _ = Trigger::on(Event::ORDER_REFUSED).enqueue(ON_REFUSED).done();
}

fn on_refused(r: &EventRecord) {
    if r.house == ld(&ME) {
        let frame = i64::from(frame());
        if frame - ld(&PLACE_LOG_FRAME) >= 900 {
            st(&PLACE_LOG_FRAME, frame);
            Line::new()
                .text("ironmarshal: refused cmd ")
                .num(r.value)
                .text(" reason ")
                .num(r.value2)
                .log();
        }
    }
    if r.house == ld(&ME) && r.value == 9 {
        st(&QUEUE_REFUSED, ld(&QUEUE_REFUSED) + 1);
    }
    if r.house == ld(&ME) && r.value == Command::LaunchSuperWeapon as i64 {
        st(&SW_REFUSED, ld(&SW_REFUSED) + 1);
    }
    if r.house == ld(&ME)
        && r.value == Command::PlaceReadyBuilding as i64
        && r.value2 == REASON_CANNOT_PLACE
    {
        st(&PLACE_FAILS, ld(&PLACE_FAILS) + 1);
    }
}

// ---------------------------------------------------------------- Frames

/// Every 15 frames: one job a visit (build / train / strategy), so no
/// visit does all the work and the ops budget stays far from the cap.
fn tick() {
    let tick_count = ld(&TICK_COUNT);
    st(&TICK_COUNT, tick_count + 1);
    // Easy tier reacts slower: act only every other visit. The first
    // visit always runs so deployment is not delayed.
    if tier().visit_divisor > 1 && tick_count % tier().visit_divisor != 0 {
        return;
    }
    let house = me();
    if house.is_none() || get(house, Prop::IsDefeated).unwrap_or(1) != 0 {
        return;
    }
    if ld(&SIDE) < 0 {
        match side_of(house) {
            Some(side) => {
                st(&SIDE, side as i64);
                Line::new()
                    .text("ironmarshal: side ")
                    .num(side as i64)
                    .log();
            }
            None => return,
        }
    }
    let yard = owned(house, ty(YARD));
    if yard.is_none() {
        if ld(&RELOCATE_CELL) != 0 && relocate_move() {
            return;
        }
        deploy();
        return;
    }
    let Ok(yard_cell) = get(yard, Prop::Cell).map(Cell) else {
        if ld(&RELOCATE_CELL) != 0 {
            Line::new()
                .text("ironmarshal: relocate yard cell err yard ")
                .num(yard.0)
                .text(" mcvs ")
                .num(count_standing(MCV))
                .log();
            // Yard is gone/limbo but still the first owned match:
            // drive the MCV directly instead of idling.
            if relocate_move() {
                return;
            }
        }
        return;
    };
    // Crisis pack delay: keep the yard footprint clear. Running
    // the normal jobs here let strategy recall the army onto the
    // yard (1v3 hard: own_near 8 / enemy_near 6 at pack time, MCV
    // unlimbo refused, refund paid, no MCV). Re-scatter every 90
    // frames and skip train/build/strategy until the pack order.
    if ld(&RELOCATE_CELL) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) < 450 {
        if i64::from(frame()) - ld(&RELOCATE_ESCORT_FRAME) >= 90 {
            st(&RELOCATE_ESCORT_FRAME, i64::from(frame()));
            let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
            let mut len = collect_army(&mut units);
            len = collect(HARVESTER, &mut units, len);
            len = collect(ENGINEER, &mut units, len);
            for (i, &unit) in units[..len].iter().enumerate() {
                // Only footprint blockers scatter; the rest guard
                // the yard so it is not shot apart mid-pack (1v3:
                // whole-army scatter left the yard naked, it died
                // during the selling mission, no MCV).
                let on_footprint = get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 9);
                if !on_footprint {
                    // Defend from an 8-cell ring: guarding the yard
                    // itself clusters the escort back onto the
                    // footprint and blocks the MCV unlimbo cell.
                    let offsets = [(8i64, 0i64), (-8, 0), (0, 8), (0, -8)];
                    let (dx, dy) = offsets[i % 4];
                    let ring = Cell::at(
                        (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = house.order(&Order::attack_move(&[unit], ring));
                    continue;
                }
                let offsets = [(16i64, 0i64), (-16, 0), (0, 16), (0, -16)];
                let (dx, dy) = offsets[i % 4];
                let ring = Cell::at(
                    (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
                );
                let _ = house.order(&Order::move_to(&[unit], ring));
            }
        }
        return;
    }
    // Crisis two-phase pack, phase 2: escort scattered 450 frames
    // ago, now pack the yard up into its MCV. This must be the
    // UndeployBuilding order, not SellBuilding: a plain sell of a
    // construction yard is only a refund sale (no ArchiveTarget /
    // explicit undeploy route, so `qualifying_undeploy` fails and
    // no MCV ever appears -- 1v3 hard probe yards 0 / mcv 0, and
    // Logan saw the yard simply sold in a live game). The undeploy
    // order takes the delegated-redeploy route and converts.
    if ld(&RELOCATE_CELL) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) >= 450 {
        // Pack once: re-issuing every tick restarts the selling
        // mission and the MCV never unlimboes.
        if ld(&RELOCATE_YARD_SOLD) == 0 {
            st(&RELOCATE_YARD_SOLD, 1);
            let packed = house
                .order(&Order::new(Command::UndeployBuilding, 0, 0, &[yard]))
                .is_ok();
            let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
            let alen = collect_army(&mut army);
            let own_near = army[..alen]
                .iter()
                .filter(|&&u| {
                    get(u, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 25)
                })
                .count();
            Line::new()
                .text("ironmarshal: crisis yard undeploy order ok ")
                .num(i64::from(packed))
                .text(" yard_hp ")
                .num(get(yard, Prop::HealthPercent).unwrap_or(-1))
                .text(" enemy_near ")
                .num(get(yard, Prop::NearbyEnemyCount).unwrap_or(-1))
                .text(" own_near ")
                .num(own_near as i64)
                .text(" yard ")
                .num(i64::from(yard_cell.x()))
                .text(",")
                .num(i64::from(yard_cell.y()))
                .log();
            if !packed {
                // MCVRedeploy off or yard cannot pack: abort the
                // relocation instead of idling with a live yard.
                st(&RELOCATE_CELL, 0);
                Line::new()
                    .text("ironmarshal: crisis undeploy refused, relocation aborted")
                    .log();
            }
        } else if i64::from(frame()) % 150 < 15 {
            Line::new()
                .text("ironmarshal: crisis pack wait yard_hp ")
                .num(get(yard, Prop::HealthPercent).unwrap_or(-1))
                .text(" mcvs ")
                .num(count_standing(MCV))
                .text(" since ")
                .num(i64::from(frame()) - ld(&RELOCATE_SINCE))
                .log();
        }
        if ld(&RELOCATE_YARD_SOLD) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) > 1800 {
            // Yard still standing long after the pack order: the
            // selling mission never completed. Abort and resume
            // normal play rather than freezing every job.
            st(&RELOCATE_CELL, 0);
            Line::new()
                .text("ironmarshal: crisis yard still standing, relocation aborted")
                .log();
        }
        return;
    }
    let visit = ld(&VISITS);
    st(&VISITS, visit + 1);
    // Train every visit so production queues never idle between jobs;
    // build and strategy alternate.
    train();
    if tier().both_jobs {
        // Hard tier reacts faster: build and strategy every visit
        // instead of alternating.
        build(yard_cell);
        strategy(yard_cell);
    } else if visit % 2 == 0 {
        build(yard_cell);
    } else {
        strategy(yard_cell);
    }
}

fn deploy() {
    let frame = i64::from(frame());
    if frame - ld(&DEPLOY_FRAME) < 60 {
        return;
    }
    st(&DEPLOY_FRAME, frame);
    let mcv = owned(me(), ty(MCV));
    if !mcv.is_none() {
        // Deploy can refuse in place (packed yard cell after a
        // crisis sell, ore cell blocked): alternate deploy with a
        // short move to a ring offset so the MCV finds open ground
        // instead of refusing forever (bench: cmd 6 refused every
        // 900 frames, money piling with no yard).
        let tries = ld(&DEPLOY_TRIES) + 1;
        st(&DEPLOY_TRIES, tries);
        // Crisis-survival: the whole-army escort guarding the MCV
        // surrounds it and blocks the deploy footprint (seed13:
        // arrived 28516, deploy refused for 11000 frames, buildings
        // stuck at 1 with 9521 credits unspent). Scatter the escort
        // to a 12-cell ring before deploying; AA stays in range of
        // the new yard without standing on it.
        if ld(&RELOCATIONS) > 0 && tries % 6 == 1 {
            if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
                let len = collect_army(&mut army);
                let offsets = [(12i64, 0i64), (-12, 0), (0, 12), (0, -12)];
                for (i, &unit) in army[..len].iter().enumerate() {
                    let (dx, dy) = offsets[i % 4];
                    let dest = Cell::at(
                        (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = me().order(&Order::attack_move(&[unit], dest));
                }
                st(&DEPLOY_FRAME, frame + 180);
                Line::new()
                    .text("ironmarshal: crisis escort scatter for deploy units ")
                    .num(len as i64)
                    .log();
                return;
            }
        }
        if tries % 3 == 0 {
            if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                // Escalating search radius: fixed +-6/8 offsets can
                // orbit a deploy-refusing cell forever (4v4 Death:
                // Allied seat arrived 14686, still undeployed at
                // 29986+, spent frozen at 26k -- a whole seat lost
                // to a bad destination). Widen the ring every six
                // retry moves, up to 42 cells, so the MCV walks
                // out of ore/cliff/water-edge pockets.
                let radius = (6 + (tries / 18) * 6).min(42);
                let offsets = [
                    (radius, 0i64),
                    (-radius, 0),
                    (0, radius),
                    (0, -radius),
                    (radius, radius),
                    (-radius, -radius),
                    (radius, -radius),
                    (-radius, radius),
                ];
                let (dx, dy) = offsets[(tries / 3 % 8) as usize];
                let dest = Cell::at(
                    (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                );
                let _ = me().order(&Order::move_to(&[mcv], dest));
                st(&DEPLOY_FRAME, frame + 240);
                Line::new()
                    .text("ironmarshal: deploy retry move tries ")
                    .num(tries)
                    .log();
                return;
            }
        }
        let _ = me().order(&Order::deploy_mcv(&[mcv]));
        return;
    }
    // Fallback (e.g. a side whose MCV type name differs): try deploying
    // each owned vehicle; only the MCV accepts.
    let mut find =
        Find::objects()
            .owned_by(me())
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64);
    let mut page = [NO_HANDLE; 16];
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let _ = me().order(&Order::deploy_mcv(&[Techno(raw)]));
        }
    }
}

// ----------------------------------------------------------------- Build

fn build(yard_cell: Cell) {
    let house = me();
    // Defense structures have their own factory queue (M5f root cause:
    // a ready defense was never placed, its queue stayed full, and
    // every later defense queue attempt was refused asynchronously).
    if get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0 {
        let product = TypeRef(get(house, Prop::Factory_Defense_Type).unwrap_or(0));
        place(product, yard_cell);
        return;
    }
    if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0 {
        let product = TypeRef(get(house, Prop::Factory_Building_Type).unwrap_or(0));
        place(product, yard_cell);
        return;
    }
    // Low power jumps the build order.
    if get(house, Prop::LowPower).unwrap_or(0) != 0
        && count_standing(POWER) < 6
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
    {
        let _ = house.order(&Order::queue_production(ty(POWER)));
        return;
    }
    // Opening close-start branch: nearest enemy start <= 52 cells
    // means contact comes early -- one static defense ahead of the
    // normal order once barracks+refinery stand (throttled: a
    // prerequisite refusal must not spam the queue).
    if OPEN_CLOSE_ON
        && tier().playbook
        && ld(&OPEN_CLOSE) == 1
        && count_standing(DEFENSE) == 0
        && count_standing(BARRACKS) > 0
        && count_standing(REFINERY) > 0
        // Tesla/prism prerequisites include radar: queueing before
        // it stands only draws async prerequisite refusals and
        // blocks that visit's building queue (amazon probe).
        && (ld(&SIDE) == 2 || count_standing(RADAR) > 0)
        && (ld(&THREAT_NEAR) > 0 || ld(&ENEMY_POWER_NEAR) > 0 || i64::from(frame()) > 9000)
        && get(house, Prop::Factory_Defense_Queued).unwrap_or(0) == 0
        && get(house, Prop::Money).unwrap_or(0) >= 600
        && ld(&OPEN_BUNKER_QUEUED) == 0
        && i64::from(frame()) < 15000
        && i64::from(frame()) - ld(&OPEN_BUNKER_FRAME) >= 1800
    {
        st(&OPEN_BUNKER_FRAME, i64::from(frame()));
        st(&OPEN_BUNKER_QUEUED, 1);
        if house.order(&Order::queue_production(ty(DEFENSE))).is_ok() {
            Line::new()
                .text("ironmarshal: opening close-start defense queued")
                .log();
            return;
        }
    }
    // Crisis-survival rebuild: for a while after a relocation
    // arrival, the new site gets power -> refinery -> AA defense
    // -> barracks -> war factory by near-yard counts, ahead of the
    // normal order (old-site survivors otherwise satisfy every
    // target and the new yard stands naked under the next wave).
    if ld(&RELOCATIONS) > 0 && i64::from(frame()) - ld(&RELOCATE_ARRIVED_FRAME) < 12000 {
        let air_threat = i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 12000;
        let rebuild: [(usize, i64); 5] = [
            (POWER, 1),
            (REFINERY, 2),
            (AA_DEFENSE, if air_threat { 2 } else { 0 }),
            (BARRACKS, 1),
            (WAR_FACTORY, 2),
        ];
        for (slot, target) in rebuild {
            if target == 0 || ty(slot).is_none() || count_near(slot, yard_cell) >= target {
                continue;
            }
            let busy = if slot == AA_DEFENSE {
                get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
            } else {
                get(house, Prop::Factory_Building_Queued).unwrap_or(0)
            };
            // AA defense needs radar standing; without it the queue
            // order is refused asynchronously every visit and blocks
            // barracks/war-factory rebuild behind it (seed13 slot 22
            // spam, 15879 credits idle). Throttle repeat attempts of
            // the same slot for the same reason.
            if slot == AA_DEFENSE && count_standing(RADAR) == 0 {
                continue;
            }
            if ld(&REBUILD_SLOT) == slot as i64 && i64::from(frame()) - ld(&REBUILD_FRAME) < 900 {
                continue;
            }
            // Team-play rebuild speed: queue two deep when rich
            // (stop-loss refunds pile up; a single-deep queue left
            // the new site naked for thousands of frames).
            let money = get(house, Prop::Money).unwrap_or(0);
            if (busy == 0 || (busy < 2 && money >= 3000)) && money >= 600 {
                st(&REBUILD_SLOT, slot as i64);
                st(&REBUILD_FRAME, i64::from(frame()));
                if house.order(&Order::queue_production(ty(slot))).is_ok() {
                    Line::new()
                        .text("ironmarshal: crisis rebuild queue slot ")
                        .num(slot as i64)
                        .log();
                }
                return;
            }
            break;
        }
    }
    // Playtest navy: waterside maps get a shipyard after radar.
    // Water = seen cells passable to float movement near the yard.
    if tier().playbook
        && !ty(SHIPYARD).is_none()
        && count_standing(RADAR) > 0
        && count_standing(SHIPYARD) == 0
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
        && count_standing(REFINERY) >= 3
        && get(house, Prop::Money).unwrap_or(0) >= 5000
    {
        let frame = i64::from(frame());
        if frame - ld(&WATER_CHECK_FRAME) >= 1800 {
            st(&WATER_CHECK_FRAME, frame);
            let mut find = Find::cells()
                .near(yard_cell, 28 * 256)
                .seen_by(me())
                .where_prop(Prop::Passable_Float, Op::Eq, 1);
            let mut page = [NO_HANDLE; 32];
            let water = find.page(&mut page, 0).map_or(0, |(c, _)| c as i64);
            st(&WATER_NEAR, water);
        }
        if ld(&WATER_NEAR) >= 8 {
            if house.order(&Order::queue_production(ty(SHIPYARD))).is_ok() {
                Line::new().text("ironmarshal: shipyard queued").log();
                return;
            }
        }
    }
    // Superweapon buildings after the lab, economy established
    // (refineries >= 3), money gate low: production cost is paid over build time and
    // the bot pins credits near zero, so a rich gate never fires
    // (90k amazon probe: money < 2000 at every status line).
    // Playbook tiers only: the easy tier neither builds nor fires.
    // Late-game gate: queuing a 2500-credit super building at
    // lab time stalls the building queue for tens of thousands
    // of frames (amazon seed13 defeated, seed1 spent 76820 ->
    // 52649). Superweapons are a late-game lever; start them
    // once the economy/army can absorb the queue time. Expert
    // tier starts earlier (15000): its whole point is the full
    // playbook, and a normal-tier 33000 start never finished
    // paying for the building in the 90k amazon probe (queued
    // 52651, money pinned at 0, super1/2 stayed 0/0). No money/
    // army gate on retries: a single queued attempt can be
    // refused asynchronously, and money>=800/army>=18 rarely
    // re-align for the retry (expert 90k probe: one attempt at
    // 16771, never landed). Frame+lab+refinery is the gate.
    if tier().playbook
        && i64::from(frame()) >= if ld(&TIER) >= 2 { 15000 } else { 33000 }
        && count_standing(LAB) > 0
        && count_standing(REFINERY) >= 3
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
    {
        // Throttle attempts: Factory_Building_Queued reads 0 while
        // the super building itself is in production, so an
        // unthrottled check re-queues it every visit and spams
        // async QUEUE_FULL refusals (90k probe).
        if i64::from(frame()) - ld(&SW_QUEUE_FRAME) < 1800 {
            // fall through to the normal build order
        } else {
            for slot in [SUPER1, SUPER2] {
                if !ty(slot).is_none() && count_standing(slot) == 0 {
                    st(&SW_QUEUE_FRAME, i64::from(frame()));
                    if house.order(&Order::queue_production(ty(slot))).is_ok() {
                        Line::new()
                            .text("ironmarshal: superweapon building queued slot ")
                            .num(slot as i64)
                            .log();
                        return;
                    }
                    break;
                }
            }
        }
    }
    // Combined arms: AA defense structures only when remembered
    // enemy air is real (bench ablation: unconditional AA cannons
    // delayed lab/economy and lost the amazon cell; Kirov groups in
    // live 4v4 are exactly the remembered-air case).
    if tier().playbook
        && !ty(AA_DEFENSE).is_none()
        && count_standing(RADAR) > 0
        && count_standing(AA_DEFENSE) < 2
        && i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 9000
        && ld(&AIR_INTEL_COUNT) >= 4
        && get(house, Prop::Factory_Defense_Queued).unwrap_or(0) == 0
        && get(house, Prop::Money).unwrap_or(0) >= 1500
    {
        let _ = house.order(&Order::queue_production(ty(AA_DEFENSE)));
        return;
    }
    let order = build_order();
    let mut counts = [0i64; 19];
    let mut targets = [0i64; 19];
    for (i, &(slot, target)) in order.iter().enumerate() {
        counts[i] = count_standing(slot);
        targets[i] = target;
    }
    let frame = i64::from(frame());
    let mut entry = decision::next_build(&counts, &targets);
    // Skip an entry whose prerequisites are not met yet (queue keeps
    // being refused): try the next unsatisfied entry for a while.
    if entry == Some(ld(&SKIP_ENTRY) as usize) && frame < ld(&SKIP_UNTIL) {
        entry = (0..order.len()).find(|&i| i as i64 != ld(&SKIP_ENTRY) && counts[i] < targets[i]);
    }
    let Some(entry) = entry else {
        // Build order exhausted: convert surplus money into more
        // economy/production instead of letting it sit.
        let kind = tier().surplus_build(
            get(house, Prop::Money).unwrap_or(0),
            count_standing(REFINERY),
            count_standing(WAR_FACTORY),
            count_standing(DEFENSE),
        );
        let slot = match kind {
            1 => REFINERY,
            2 => WAR_FACTORY,
            3 => BARRACKS,
            4 => DEFENSE,
            5 => POWER,
            _ => return,
        };
        if slot == POWER {
            let margin = get(house, Prop::PowerOutput).unwrap_or(0)
                - get(house, Prop::PowerDrain).unwrap_or(0);
            if !decision::power_plant_wanted(false, margin, count_standing(POWER)) {
                return;
            }
        }
        let busy = if slot == DEFENSE || slot == AA_DEFENSE {
            get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
        } else {
            get(house, Prop::Factory_Building_Queued).unwrap_or(0)
        };
        if busy == 0 {
            let _ = house.order(&Order::queue_production(ty(slot)));
        }
        return;
    };
    let (slot, slot_target) = order[entry];
    // Playtest: power plants were overbuilt. Above the margin cap the
    // POWER entry is skipped (low power still jumps the order above).
    if slot == POWER {
        let margin =
            get(house, Prop::PowerOutput).unwrap_or(0) - get(house, Prop::PowerDrain).unwrap_or(0);
        if !decision::power_plant_wanted(
            get(house, Prop::LowPower).unwrap_or(0) != 0,
            margin,
            counts[entry],
        ) {
            if let Some(next) =
                (entry + 1..order.len()).find(|&i| counts[i] < targets[i] && order[i].0 != POWER)
            {
                let (nslot, _) = order[next];
                let nbusy = if nslot == DEFENSE || nslot == AA_DEFENSE {
                    get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
                } else {
                    get(house, Prop::Factory_Building_Queued).unwrap_or(0)
                };
                if nbusy == 0 {
                    let _ = house.order(&Order::queue_production(ty(nslot)));
                }
            }
            return;
        }
    }
    // Bot-hardening rebuild guard: lab/radar/third-plus production
    // waits while the army is below fighting strength and money is
    // tight, so a lost wave can be rebuilt instead of watching a
    // lab finish over an empty base.
    let essential = matches!(slot, POWER | DEFENSE | AA_DEFENSE)
        || (matches!(slot, BARRACKS | REFINERY | WAR_FACTORY) && slot_target <= 2);
    // While saving for the expansion MCV, non-essential buildings
    // also wait -- otherwise the build queue drains the fund the
    // combat-queue cap is trying to pile up.
    if !essential
        && decision::expansion_saving(
            frame,
            get(house, Prop::Money).unwrap_or(0),
            count_standing(REFINERY),
            army_size(),
            count_standing(YARD),
            count_standing(MCV),
            mode() == Mode::Defend,
            count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
        )
    {
        return;
    }
    if !decision::building_queue_allowed(
        essential,
        army_size(),
        get(house, Prop::Money).unwrap_or(0),
        frame,
    ) {
        return;
    }
    let busy = if slot == DEFENSE || slot == AA_DEFENSE {
        get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
    } else {
        get(house, Prop::Factory_Building_Queued).unwrap_or(0)
    };
    if busy != 0 {
        return;
    }
    // Watchdog: queue_production is accepted synchronously but refused
    // asynchronously (prerequisite), so the refusal streak below never
    // fires and one entry can stall the whole build order (M5f root
    // cause: defense before lab, buildings stuck at 9). If the same
    // entry was queued a while ago and nothing is queued/ready, count
    // a failed attempt; after a few, skip the entry and move on.
    if ld(&QUEUE_ENTRY) == entry as i64
        && frame - ld(&QUEUE_FRAME) >= 90
        && get(house, Prop::Money).unwrap_or(0) >= 2000
    {
        let tries = ld(&QUEUE_TRIES) + 1;
        st(&QUEUE_TRIES, tries);
        st(&QUEUE_FRAME, frame);
        if tries >= 3 {
            st(&SKIP_ENTRY, entry as i64);
            st(&SKIP_UNTIL, frame + 1800);
            st(&QUEUE_TRIES, 0);
            st(&QUEUE_ENTRY, -1);
            Line::new()
                .text("ironmarshal: build watchdog skipping entry ")
                .num(entry as i64)
                .text(" refused ")
                .num(ld(&QUEUE_REFUSED))
                .log();
            return;
        }
    }
    if house.order(&Order::queue_production(ty(slot))).is_ok() {
        if ld(&QUEUE_ENTRY) != entry as i64 {
            st(&QUEUE_ENTRY, entry as i64);
            st(&QUEUE_TRIES, 0);
            st(&QUEUE_FRAME, frame);
        }
        return;
    }
    // Refused (money or prerequisite). Money resolves itself; a long
    // refusal streak on one entry means prerequisite: skip it briefly.
    if ld(&QUEUE_ENTRY) != entry as i64 {
        st(&QUEUE_ENTRY, entry as i64);
        st(&QUEUE_TRIES, 0);
    }
    let tries = ld(&QUEUE_TRIES) + 1;
    st(&QUEUE_TRIES, tries);
    if tries >= 20 && get(house, Prop::Money).unwrap_or(0) >= 2000 {
        st(&SKIP_ENTRY, entry as i64);
        st(&SKIP_UNTIL, frame + 900);
        st(&QUEUE_TRIES, 0);
        Line::new()
            .text("ironmarshal: skipping build entry ")
            .num(entry as i64)
            .log();
    }
}

fn place(building: TypeRef, yard_cell: Cell) {
    // Refineries anchor to the nearest seen ore patch (expansion
    // utility: ore first, then distance); everything else rings the yard.
    // With an expansion yard standing, new refineries anchor to
    // the expansion field (farthest yard from home), not home ore.
    let refinery_anchor_yard = if building.0 == ty(REFINERY).0 && count_standing(YARD) >= 2 {
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(YARD, &mut yards, 0);
        let mut best_yard = yard_cell;
        let mut best_d2 = 0i64;
        for &yard in &yards[..ylen] {
            if let Ok(cell) = get(yard, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 > best_d2 {
                    best_d2 = d2;
                    best_yard = cell;
                }
            }
        }
        best_yard
    } else {
        yard_cell
    };
    let anchor = if building.0 == ty(REFINERY).0 {
        nearest_ore(refinery_anchor_yard).unwrap_or(refinery_anchor_yard)
    } else {
        yard_cell
    };
    // Playtest: buildings packed so tight one superweapon wiped the
    // block, and new buildings sealed production/refinery exits.
    // Wider ring + spacing penalty + exit-corridor penalty (soft:
    // a cramped start can still place, just not by preference).
    let mut own_cells = [0i64; 64];
    let mut own_prod = [0i64; 24];
    let (mut own_len, mut prod_len) = (0usize, 0usize);
    for slot in [
        POWER,
        BARRACKS,
        REFINERY,
        WAR_FACTORY,
        RADAR,
        LAB,
        DEFENSE,
        AA_DEFENSE,
        YARD,
    ] {
        let mut buf = [Techno(NO_HANDLE); 16];
        let n = collect(slot, &mut buf, 0);
        for &b in &buf[..n] {
            if let Ok(cell) = get(b, Prop::Cell).map(Cell) {
                if own_len < own_cells.len() {
                    own_cells[own_len] = cell.0;
                    own_len += 1;
                }
                if matches!(slot, BARRACKS | REFINERY | WAR_FACTORY) && prod_len < own_prod.len() {
                    own_prod[prod_len] = cell.0;
                    prod_len += 1;
                }
            }
        }
    }
    let placing_prod = building.0 == ty(BARRACKS).0
        || building.0 == ty(REFINERY).0
        || building.0 == ty(WAR_FACTORY).0;
    let target = 36 + 12 * ld(&PLACE_FAILS).min(8);
    let mut find = Find::cells()
        .near(
            yard_cell,
            ((24 + ld(&PLACE_NOCAND).min(16) + ld(&PLACE_FAILS).min(8)) * 256) as i32,
        )
        .of_type(building)
        .seen_by(me())
        .where_prop(Prop::Placeable, Op::Eq, 1);
    let mut cells = [NO_HANDLE; 64];
    let mut best = NO_HANDLE;
    let mut best_score = i64::MAX;
    let mut after = 0;
    // Ops throttle: 2 pages (128 candidates) score as well as 4.
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut cells, after) else {
            break;
        };
        for &raw in &cells[..count] {
            let cand = Cell(raw);
            let mut score = if anchor.0 != yard_cell.0 {
                distance2(cand, anchor) + distance2(cand, yard_cell) / 4
            } else {
                (distance2(cand, yard_cell) - target).abs()
            };
            let mut nearest = i64::MAX;
            for &own in &own_cells[..own_len] {
                nearest = nearest.min(distance2(cand, Cell(own)));
            }
            score += decision::spacing_penalty(nearest);
            for &prod in &own_prod[..prod_len] {
                let p = Cell(prod);
                // Candidate sealing a standing exit corridor.
                score += decision::exit_corridor_penalty(
                    i64::from(cand.x()) - i64::from(p.x()),
                    i64::from(cand.y()) - i64::from(p.y()),
                );
                // Production candidate whose own corridor is blocked.
                if placing_prod {
                    score += decision::exit_corridor_penalty(
                        i64::from(p.x()) - i64::from(cand.x()),
                        i64::from(p.y()) - i64::from(cand.y()),
                    );
                }
            }
            if score < best_score {
                best = raw;
                best_score = score;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if best != NO_HANDLE {
        if me()
            .order(&Order::place_ready_building(building, Cell(best)))
            .is_ok()
        {
            st(&PLACE_OK, ld(&PLACE_OK) + 1);
        }
    } else {
        st(&PLACE_NOCAND, ld(&PLACE_NOCAND) + 1);
        let frame = i64::from(frame());
        if frame - ld(&PLACE_LOG_FRAME) >= 900 {
            st(&PLACE_LOG_FRAME, frame);
            Line::new()
                .text("ironmarshal: place no candidate type ")
                .num(building.0)
                .text(" fails ")
                .num(ld(&PLACE_FAILS))
                .text(" nocand ")
                .num(ld(&PLACE_NOCAND))
                .log();
        }
    }
}

/// Nearest ore cell the bot has seen (fair play: `seen_by`).
fn nearest_ore(from: Cell) -> Option<Cell> {
    nearest_ore_radius(from, 32)
}

fn nearest_ore_radius(from: Cell, radius: i32) -> Option<Cell> {
    let mut find = Find::cells()
        .near(from, radius * 256)
        .seen_by(me())
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<Cell> = None;
    let mut best_utility = i64::MIN;
    for _ in 0..3 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let cell = Cell(raw);
            let utility = decision::expansion_utility(1, distance2(cell, from), 0);
            if utility > best_utility {
                best_utility = utility;
                best = Some(cell);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best
}

/// M5b harvester care: idle harvesters go back to ore; a harvester with
/// visible enemies close by gets a guard detachment from the reserve.
fn harvester_care(yard_cell: Cell, frame: i64) {
    let mut harvesters = [Techno(NO_HANDLE); 16];
    let len = collect(HARVESTER, &mut harvesters, 0);
    if len == 0 {
        return;
    }
    let mut idle = [Techno(NO_HANDLE); 8];
    let mut idle_len = 0usize;
    let mut threatened: Option<Techno> = None;
    for &unit in &harvesters[..len] {
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        let moving = get(unit, Prop::Moving).unwrap_or(0);
        if idle_len < idle.len()
            && moving == 0
            && (mission == Mission::Guard as i64
                || mission == Mission::AreaGuard as i64
                || mission == Mission::Stop as i64)
        {
            idle[idle_len] = unit;
            idle_len += 1;
        }
        if threatened.is_none() && get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
            threatened = Some(unit);
        }
    }
    if idle_len > 0 {
        if let Some(ore) = nearest_ore(yard_cell) {
            let _ = me().order(&Order::harvest(&idle[..idle_len], ore));
            st(&HARV_RECOVERED, ld(&HARV_RECOVERED) + idle_len as i64);
        }
    }
    // Playtest: harvester on strike -- same cell for a long stretch
    // (blocked refinery exit / lost route). Re-dispatch to ore.
    let mut stuck = [Techno(NO_HANDLE); 8];
    let mut stuck_len = 0usize;
    for &unit in &harvesters[..len] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut slot = None;
        for i in 0..HARV_HANDLE.len() {
            if ld(&HARV_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&HARV_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&HARV_HANDLE[i]) != unit.0 || ld(&HARV_CELL[i]) != cell.0 {
            st(&HARV_HANDLE[i], unit.0);
            st(&HARV_CELL[i], cell.0);
            st(&HARV_SINCE[i], frame);
        } else if frame - ld(&HARV_SINCE[i]) >= decision::HARVESTER_STUCK_FRAMES
            && get(unit, Prop::Storage).unwrap_or(0) == 0
            && stuck_len < stuck.len()
        {
            stuck[stuck_len] = unit;
            stuck_len += 1;
            st(&HARV_SINCE[i], frame);
        }
    }
    if stuck_len > 0 {
        if let Some(ore) = nearest_ore(yard_cell) {
            let _ = me().order(&Order::harvest(&stuck[..stuck_len], ore));
            st(&HARV_RECOVERED, ld(&HARV_RECOVERED) + stuck_len as i64);
            Line::new()
                .text("ironmarshal: harvester strike recovered ")
                .num(stuck_len as i64)
                .text(" total ")
                .num(ld(&HARV_RECOVERED))
                .log();
        }
    }
    if let Some(victim) = threatened {
        if frame - ld(&GUARD_FRAME) >= 600 {
            st(&GUARD_FRAME, frame);
            let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
            let army_len = collect_army(&mut army);
            let guards = army_len.min(4);
            if guards > 0 {
                let _ = me().order(&Order::guard(&army[..guards], victim));
                Line::new()
                    .text("ironmarshal: harvester guard dispatched")
                    .log();
            }
        }
    }
}

/// Playtest expansion: drive the expansion MCV to a remote seen ore
/// field and deploy a second yard there (VERA AI behaviour reference:
/// expand_bases / manage_mcv). Crisis relocation takes precedence.
fn expansion_move(yard_cell: Cell, frame: i64) {
    if frame % 300 >= 45 && ld(&EXPAND_CELL) == 0 {
        return;
    }
    if ld(&RELOCATE_CELL) != 0
        || (ld(&EXPAND_CELL) != 0 && count_standing(YARD) > ld(&EXPAND_YARDS_BEFORE))
    {
        if ld(&EXPAND_CELL) != 0 && count_standing(YARD) > ld(&EXPAND_YARDS_BEFORE) {
            st(&EXPAND_CELL, 0);
            st(&EXPANSIONS, ld(&EXPANSIONS) + 1);
            Line::new()
                .text("ironmarshal: expansion yard deployed count ")
                .num(ld(&EXPANSIONS))
                .log();
        }
        return;
    }
    let mcv = owned(me(), ty(MCV));
    if mcv.is_none() {
        return;
    }
    if ld(&EXPAND_CELL) == 0 {
        // Remote ore: seen, 24-50 cells from the home yard, prefer
        // ~34 cells (a real second base, not a yard annex, and not
        // so far the MCV dies en route). Bot-hardening: the old
        // >=30-cell nearest-ore pick plus a 39391-tick queue meant
        // yards stayed 1 in every bench cell.
        let mut find = Find::cells()
            .near(yard_cell, 56 * 256)
            .seen_by(me())
            .where_prop(Prop::Ore, Op::Gt, 0);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let mut best: Option<Cell> = None;
        let mut best_utility = i64::MIN;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let cell = Cell(raw);
                let d2 = distance2(cell, yard_cell);
                if !(576..=2500).contains(&d2) {
                    continue;
                }
                // Ore density is not readable per cell here; band
                // distance to ~34 cells is the utility.
                let utility = decision::expansion_utility(1, (d2 - 1156).abs(), 0);
                if utility > best_utility {
                    best_utility = utility;
                    best = Some(cell);
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if best.is_none() {
            // No seen remote ore: fall back to a start-position
            // band cell (public map knowledge; ore fields sit by
            // starts), away from the remembered enemy intel cell.
            for n in 0..8u32 {
                if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                    let d2 = distance2(cell, yard_cell);
                    if (900..=3600).contains(&d2)
                        && (ld(&INTEL_CELL) == 0 || distance2(cell, Cell(ld(&INTEL_CELL))) >= 900)
                    {
                        best = Some(cell);
                        break;
                    }
                }
            }
        }
        match best {
            Some(cell) => {
                // Deploy beside the ore, not on it: ore cells refuse
                // MCV deployment (seed1 MCV sat on 30,92 retrying).
                // Rotate the offset quadrant on each retry.
                let tries = ld(&EXPAND_TRIES);
                st(&EXPAND_TRIES, tries + 1);
                let offsets = [(5i64, 5i64), (-5, 5), (5, -5), (-5, -5), (7, 0), (0, 7)];
                let (dx, dy) = offsets[(tries % 6) as usize];
                let cell = Cell::at(
                    (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                );
                st(&EXPAND_CELL, cell.0);
                st(&EXPAND_DEPLOY_TRIES, 0);
                st(&EXPAND_SINCE, frame);
                st(&EXPAND_YARDS_BEFORE, count_standing(YARD));
                Line::new()
                    .text("ironmarshal: expansion mcv moving to ore ")
                    .num(i64::from(cell.x()))
                    .text(",")
                    .num(i64::from(cell.y()))
                    .log();
            }
            None => return,
        }
    }
    if get(mcv, Prop::Cell)
        .map(Cell)
        .is_ok_and(|c| c.x() == 0 && c.y() == 0)
    {
        return; // still in the war factory
    }
    let dest = Cell(ld(&EXPAND_CELL));
    // Escort: 4 reserve vehicles guard the MCV on the road (the
    // reserve is exactly what a wave leaves home; an unescorted
    // MCV is a free kill for a roaming squad).
    if frame - ld(&EXPAND_ESCORT_FRAME) >= 1800 {
        st(&EXPAND_ESCORT_FRAME, frame);
        let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
        let len = collect_army(&mut army);
        let mut guards = [Techno(NO_HANDLE); 4];
        let mut glen = 0usize;
        for &unit in army[..len].iter().rev() {
            if glen < guards.len()
                && get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 625)
            {
                guards[glen] = unit;
                glen += 1;
            }
        }
        if glen > 0 {
            let _ = me().order(&Order::guard(&guards[..glen], mcv));
        }
    }
    if frame % 3000 < 45 {
        if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
            Line::new()
                .text("ironmarshal: expansion mcv at ")
                .num(i64::from(cell.x()))
                .text(",")
                .num(i64::from(cell.y()))
                .text(" dest ")
                .num(i64::from(dest.x()))
                .text(",")
                .num(i64::from(dest.y()))
                .text(" d2 ")
                .num(distance2(cell, dest))
                .log();
        }
    }
    let arrived = get(mcv, Prop::Cell)
        .map(Cell)
        .is_ok_and(|cell| distance2(cell, dest) <= 64);
    if arrived || frame - ld(&EXPAND_SINCE) > 6000 {
        // Deploy can refuse at the destination (escort/ore/trees in
        // the footprint): alternate deploy with a ring-offset move
        // around the destination, with time to actually move.
        if frame - ld(&EXPAND_DEPLOY_FRAME) < 300 {
            return;
        }
        st(&EXPAND_DEPLOY_FRAME, frame);
        let tries = ld(&EXPAND_DEPLOY_TRIES) + 1;
        st(&EXPAND_DEPLOY_TRIES, tries);
        if tries % 3 == 0 {
            let offsets = [(6i64, 0i64), (0, 6), (-6, 0), (0, -6), (8, 8), (-8, -8)];
            let (dx, dy) = offsets[(tries / 3 % 6) as usize];
            let cell = Cell::at(
                (i64::from(dest.x()) + dx).clamp(2, 249) as u16,
                (i64::from(dest.y()) + dy).clamp(2, 249) as u16,
            );
            let _ = me().order(&Order::move_to(&[mcv], cell));
            Line::new()
                .text("ironmarshal: expansion deploy retry move tries ")
                .num(tries)
                .log();
        } else {
            let _ = me().order(&Order::deploy_mcv(&[mcv]));
        }
        if frame - ld(&EXPAND_SINCE) > 9000 {
            // Deploy kept failing (blocked cell): pick a new field
            // next time instead of retrying the same cell forever.
            st(&EXPAND_CELL, 0);
            Line::new()
                .text("ironmarshal: expansion deploy retry new field")
                .log();
        }
    } else {
        let _ = me().order(&Order::move_to(&[mcv], dest));
    }
}

/// Playtest: a production exit sealed by our own building. When a
/// finished vehicle cannot leave for a long stretch, sell the
/// cheapest own building standing in the war factory's exit corridor.
fn sell_blocker(frame: i64) {
    if frame % 300 >= 45 {
        return;
    }
    st(&EXIT_EVALS, ld(&EXIT_EVALS) + 1);
    let ready_since = ld(&VEH_READY_SINCE);
    if ready_since < 0 || frame - ready_since < 600 || frame - ld(&SELL_FRAME) < 2700 {
        return;
    }
    let mut factories = [Techno(NO_HANDLE); 8];
    let flen = collect(WAR_FACTORY, &mut factories, 0);
    let mut best: Option<Techno> = None;
    let mut best_cost = i64::MAX;
    for &factory in &factories[..flen] {
        let Ok(fcell) = get(factory, Prop::Cell).map(Cell) else {
            continue;
        };
        for slot in [POWER, DEFENSE, RADAR, LAB, BARRACKS, REFINERY] {
            let mut buf = [Techno(NO_HANDLE); 16];
            let n = collect(slot, &mut buf, 0);
            for &b in &buf[..n] {
                let Ok(cell) = get(b, Prop::Cell).map(Cell) else {
                    continue;
                };
                let dx = i64::from(cell.x()) - i64::from(fcell.x());
                let dy = i64::from(cell.y()) - i64::from(fcell.y());
                if decision::exit_corridor_penalty(dx, dy) > 0 {
                    let cost =
                        get(Techno(get(b, Prop::Type).unwrap_or(0)), Prop::Cost).unwrap_or(1000);
                    if cost < best_cost {
                        best_cost = cost;
                        best = Some(b);
                    }
                }
            }
        }
    }
    if let Some(blocker) = best {
        st(&EXIT_BLOCKED, ld(&EXIT_BLOCKED) + 1);
        if decision::sell_blocker_worth(frame - ready_since, best_cost, 4000)
            && me().order(&Order::sell(&[blocker])).is_ok()
        {
            st(&SELL_FRAME, frame);
            st(&SOLD_BLOCKERS, ld(&SOLD_BLOCKERS) + 1);
            Line::new()
                .text("ironmarshal: sold exit blocker cost ")
                .num(best_cost)
                .text(" blocked_frames ")
                .num(frame - ready_since)
                .log();
        }
    }
}

/// Playtest bridge doctrine: losing a defense against an enemy
/// crossing a bridge -> force-attack the deck to drop it; repair
/// (engineer capture of a neutral bridge hut) only outside that
/// window and after the post-blow lockout, so the two never fight.
fn bridge_doctrine(yard_cell: Cell, frame: i64, current: Mode) {
    if frame % 600 >= 45 {
        return;
    }
    // Visible enemy / own units on a bridge deck.
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut enemy_deck, mut deck_cell) = (0i64, 0i64);
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let unit = Techno(raw);
            if get(unit, Prop::OnBridge).unwrap_or(0) != 0 {
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    if distance2(cell, yard_cell) <= 2500 {
                        enemy_deck += 1;
                        deck_cell = cell.0;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    let own_deck = army[..len]
        .iter()
        .filter(|&&u| get(u, Prop::OnBridge).unwrap_or(0) != 0)
        .count() as i64;
    let defense_power =
        len as i64 * decision::unit_power(900, 100, 100) + count_standing(DEFENSE) * 8;
    if frame - ld(&BRIDGE_BLOW_FRAME) >= 2700
        && deck_cell != 0
        && decision::blow_bridge_wanted(
            current == Mode::Defend,
            ld(&ENEMY_POWER_NEAR),
            defense_power,
            own_deck,
            enemy_deck,
            frame - ld(&WAVE_FRAME) < 1800 && ld(&WAVES) > 0,
        )
    {
        let shooters = len.min(16);
        if shooters > 0
            && me()
                .order(&Order::new(
                    Command::ForceAttackCell,
                    deck_cell,
                    0,
                    &army[..shooters],
                ))
                .is_ok()
        {
            st(&BRIDGE_BLOW_FRAME, frame);
            st(&BRIDGE_BLOWS, ld(&BRIDGE_BLOWS) + 1);
            Line::new()
                .text("ironmarshal: blow bridge deck enemy ")
                .num(enemy_deck)
                .text(" count ")
                .num(ld(&BRIDGE_BLOWS))
                .log();
            return;
        }
    }
    // Repair: engineer captures a visible neutral building (bridge
    // hut) -- only when not losing and lockout expired.
    if frame - ld(&BRIDGE_REPAIR_FRAME) < 2700
        || !decision::repair_bridge_wanted(current == Mode::Defend, frame - ld(&BRIDGE_BLOW_FRAME))
    {
        return;
    }
    let engineer = owned(me(), ty(ENGINEER));
    if engineer.is_none() {
        return;
    }
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let mut page = [NO_HANDLE; 16];
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let hut = Techno(raw);
            if let Ok(cell) = get(hut, Prop::Cell).map(Cell) {
                if distance2(cell, yard_cell) <= 1600
                    && me()
                        .order(&Order::capture_building(&[engineer], hut))
                        .is_ok()
                {
                    st(&BRIDGE_REPAIR_FRAME, frame);
                    st(&BRIDGE_REPAIRS, ld(&BRIDGE_REPAIRS) + 1);
                    Line::new()
                        .text("ironmarshal: engineer bridge repair dispatch count ")
                        .num(ld(&BRIDGE_REPAIRS))
                        .log();
                    return;
                }
            }
        }
    }
}

/// Playtest ally cooperation: an ally building under visible attack
/// gets an aid detachment from our surplus (reserve stays home);
/// attack coordination is logged when ally units are already
/// engaging near our wave target (same target, same timing window).
fn ally_aid(frame: i64, current: Mode) {
    // Team-play root cause (probe 2026-12-27): ally buildings ARE
    // visible (shared vision, seen 8-33) but NearbyEnemyCount only
    // counts enemies inside the building's own Sight= radius, so
    // worst_threat never exceeded 1 in a whole 4v4 and the >=3
    // gate never fired. Count visible enemy units within 12 cells
    // of any ally building instead, and evaluate every 300 frames
    // (a rush is decided long before the old 900-frame cadence).
    if frame % 300 >= 45 {
        return;
    }
    st(&ALLY_EVALS, ld(&ALLY_EVALS) + 1);
    if frame - ld(&ALLY_AID_FRAME) < 1350 {
        return;
    }
    let mut ally_cells = [0i64; 96];
    let mut ally_len = 0usize;
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if ally_len < ally_cells.len() {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        ally_cells[ally_len] = cell.0;
                        ally_len += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
    if (ally_len as i64) > ld(&ALLY_SEEN_MAX) {
        st(&ALLY_SEEN_MAX, ally_len as i64);
    }
    if ally_len == 0 {
        return;
    }
    // Visible enemy combat units near ally buildings: per-building
    // count, worst building is the aid destination.
    let mut counts = [0i64; 96];
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let unit = Techno(raw);
                if get(unit, Prop::Category).unwrap_or(-1) == Category::Building as i64 {
                    continue;
                }
                let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                    continue;
                };
                for i in 0..ally_len {
                    if distance2(cell, Cell(ally_cells[i])) <= 144 {
                        counts[i] += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
    let mut worst: Option<Cell> = None;
    let mut worst_threat = 0i64;
    for i in 0..ally_len {
        if counts[i] > worst_threat {
            worst_threat = counts[i];
            worst = Some(Cell(ally_cells[i]));
        }
    }
    if worst_threat > ld(&ALLY_THREAT_MAX) {
        st(&ALLY_THREAT_MAX, worst_threat);
    }
    let Some(cell) = worst else { return };
    let army = army_size();
    // Do not strip home defense while our own yard is threatened
    // (VERA 4v4 ablation: unconditional aid pulled the army out
    // and survival fell 20921 -> 17359).
    if ld(&THREAT_NEAR) > 2 && worst_threat < 12 {
        return;
    }
    let aid = (army / 3).clamp(0, 8);
    // A big ally rush overrides our own defend mode: the team
    // loses the seat either way, and our reserve stays home.
    let defending = current == Mode::Defend && worst_threat < 10;
    if !decision::ally_aid_wanted(worst_threat, army, aid, defending, tier().reserve_percent) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut units);
    let send = (aid as usize).min(len);
    if send == 0 {
        return;
    }
    // Aid comes from the tail (reserve side), not the wave front.
    if me()
        .order(&Order::attack_move(&units[len - send..len], cell))
        .is_ok()
    {
        st(&ALLY_AID_FRAME, frame);
        st(&ALLY_AIDS, ld(&ALLY_AIDS) + 1);
        Line::new()
            .text("ironmarshal: ally aid dispatched units ")
            .num(send as i64)
            .text(" ally_threat ")
            .num(worst_threat)
            .text(" count ")
            .num(ld(&ALLY_AIDS))
            .log();
    }
}

/// Own-congestion self-adjustment: own units/harvesters stuck in one
/// cell for a long stretch, clustered (bridge/narrow road jam).
/// Adjustment: harvesters yield back toward the yard then re-route
/// to ore; stuck combat units scatter to regroup points around the
/// yard and re-attack-move after a pause (staggered re-entry instead
/// of everyone pushing at once).
fn congestion_adjust(yard_cell: Cell, frame: i64, current: Mode) {
    // Regroup re-entry: scattered squad attack-moves again.
    if ld(&REGROUP_FRAME) > 0 && frame - ld(&REGROUP_FRAME) >= 600 {
        st(&REGROUP_FRAME, -1);
        if current == Mode::Attack && ld(&REGROUP_CELL) != 0 {
            let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
            let len = collect_army(&mut army);
            let near: [Techno; 24] = [Techno(NO_HANDLE); 24];
            let mut near = near;
            let mut n = 0usize;
            for &unit in &army[..len] {
                if n < near.len()
                    && get(unit, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 400)
                {
                    near[n] = unit;
                    n += 1;
                }
            }
            if n >= 4 {
                let _ = me().order(&Order::attack_move(&near[..n], Cell(ld(&REGROUP_CELL))));
                Line::new()
                    .text("ironmarshal: congestion regroup re-entry units ")
                    .num(n as i64)
                    .log();
            }
        }
    }
    if frame - ld(&CONGESTION_FRAME) < 900 || frame % 300 >= 45 {
        return;
    }
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let mut len = collect_army(&mut units);
    len = collect(HARVESTER, &mut units, len);
    // Stuck = same cell >= 300 frames while on a move/harvest mission.
    let mut stuck = [Techno(NO_HANDLE); 32];
    let mut stuck_cells = [0i64; 32];
    let mut stuck_len = 0usize;
    for &unit in &units[..len] {
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        if mission != Mission::Move as i64
            && mission != Mission::AttackMove as i64
            && mission != Mission::Harvest as i64
            && mission != Mission::Return as i64
        {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut slot = None;
        for i in 0..CONG_HANDLE.len() {
            if ld(&CONG_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&CONG_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&CONG_HANDLE[i]) != unit.0 || ld(&CONG_CELL[i]) != cell.0 {
            st(&CONG_HANDLE[i], unit.0);
            st(&CONG_CELL[i], cell.0);
            st(&CONG_SINCE[i], frame);
        } else if frame - ld(&CONG_SINCE[i]) >= 300 && stuck_len < stuck.len() {
            stuck[stuck_len] = unit;
            stuck_cells[stuck_len] = cell.0;
            stuck_len += 1;
            st(&CONG_SINCE[i], frame);
        }
    }
    if stuck_len < 6 {
        return;
    }
    // Cluster check: most stuck units near each other (one jam), or
    // several on a bridge deck.
    let on_bridge = stuck[..stuck_len]
        .iter()
        .filter(|&&u| get(u, Prop::OnBridge).unwrap_or(0) != 0)
        .count();
    let anchor = Cell(stuck_cells[0]);
    let clustered = stuck_cells[..stuck_len]
        .iter()
        .filter(|&&c| distance2(Cell(c), anchor) <= 64)
        .count();
    if clustered < 6 && on_bridge < 4 {
        return;
    }
    st(&CONGESTION_DETECT, ld(&CONGESTION_DETECT) + 1);
    st(&CONGESTION_FRAME, frame);
    // Adjust: harvesters yield toward yard, combat units scatter to
    // regroup offsets (staggered), then re-enter together.
    let mut yielded = 0i64;
    let mut scattered = 0i64;
    for &unit in &stuck[..stuck_len] {
        let is_harvester = get(unit, Prop::Type).unwrap_or(0) == ty(HARVESTER).0;
        if is_harvester {
            let _ = me().order(&Order::move_to(&[unit], yard_cell));
            yielded += 1;
        } else {
            let dx = [8i32, -8, 8, -8][(scattered % 4) as usize];
            let dy = [8i32, 8, -8, -8][(scattered % 4) as usize];
            let dest = Cell::at(
                (i32::from(yard_cell.x()) + dx).clamp(1, 250) as u16,
                (i32::from(yard_cell.y()) + dy).clamp(1, 250) as u16,
            );
            let _ = me().order(&Order::move_to(&[unit], dest));
            scattered += 1;
        }
    }
    if scattered > 0 {
        st(&REGROUP_FRAME, frame);
        if ld(&INTEL_CELL) != 0 {
            st(&REGROUP_CELL, ld(&INTEL_CELL));
        } else if ld(&ENEMY_PEAK_CELL) != 0 {
            st(&REGROUP_CELL, ld(&ENEMY_PEAK_CELL));
        }
    }
    st(&CONGESTION_ADJUST, ld(&CONGESTION_ADJUST) + 1);
    st(
        &CONGESTION_RECOVERED,
        ld(&CONGESTION_RECOVERED) + yielded + scattered,
    );
    Line::new()
        .text("ironmarshal: congestion adjust stuck ")
        .num(stuck_len as i64)
        .text(" on_bridge ")
        .num(on_bridge as i64)
        .text(" harvesters_yielded ")
        .num(yielded)
        .text(" scattered ")
        .num(scattered)
        .text(" detect ")
        .num(ld(&CONGESTION_DETECT))
        .log();
}

/// Naval sortie: fleet >= 3 attack-moves the intel/peak cell
/// (shore bombardment / sea control within command surface).
fn naval_sortie(frame: i64) {
    if frame % 600 >= 45 || frame - ld(&NAVAL_SORTIE_FRAME) < 2700 {
        return;
    }
    let mut ships = [Techno(NO_HANDLE); 16];
    let len = collect(NAVAL, &mut ships, 0);
    if len < 3 {
        return;
    }
    let target = if ld(&INTEL_CELL) != 0 {
        Cell(ld(&INTEL_CELL))
    } else if ld(&ENEMY_PEAK_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_CELL))
    } else {
        return;
    };
    if me()
        .order(&Order::attack_move(&ships[..len], target))
        .is_ok()
    {
        st(&NAVAL_SORTIE_FRAME, frame);
        st(&NAVAL_SORTIES, ld(&NAVAL_SORTIES) + 1);
        Line::new()
            .text("ironmarshal: naval sortie ships ")
            .num(len as i64)
            .text(" count ")
            .num(ld(&NAVAL_SORTIES))
            .log();
    }
}

// ----------------------------------------------------------------- Train

fn train() {
    let house = me();
    let army = army_size();
    let money = get(house, Prop::Money).unwrap_or(0);
    // Expansion saving (bot-hardening): while an expansion MCV is
    // due but unaffordable, combat queues stay shallow so money
    // can pile instead of being drained the tick it arrives.
    let saving = tier().playbook
        && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700
        && decision::expansion_saving(
            i64::from(frame()),
            money,
            count_standing(REFINERY),
            army,
            count_standing(YARD),
            count_standing(MCV),
            mode() == Mode::Defend,
            count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
        );
    // Money-pile spend (seed13 post-relocation: 13229 credits idle
    // with army 45 -- sell-returned infantry inflated the army past
    // the hoard cap, so may_train_combat stopped all vehicle
    // production while the vehicle core was 5 tanks). Rich houses
    // keep queueing armor until the vehicle core is real again.
    let vehicle_core = count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(ANTI_AIR)
        + count_standing(SUPPORT);
    let rich_spend = money >= 6000 && vehicle_core < 20;
    let queue_cap = if saving {
        2
    } else if money >= 8000 {
        tier().queue_cap + 3
    } else {
        tier().queue_cap
    };
    // Barracks: infantry to the composition cap, queue kept deep so the
    // barracks never idles while money lasts.
    if count_standing(BARRACKS) > 0 {
        if get(house, Prop::Factory_Infantry_Ready).unwrap_or(0) != 0 {
            let _ = house.order(&Order::take_product(KIND_INFANTRY));
        }
        // Bot-hardening infantry discipline: basic + AA/AT share
        // one cap (cap + 2). The old split let inf 11-14 + inf2
        // 5-9 inflate the army count, launch infantry waves and
        // drain tank money; AA/AT infantry target is 4.
        // Allied GGI cap/target raise ablated bot-hardening2: army
        // count inflated, wave launched early and died, yard fell
        // to the counterattack (ally7 defeated 30992, ally1
        // buildings 0). Shared cap stays.
        let cap = tier().infantry_cap(ld(&ENEMY_INF), ld(&ENEMY_VEH))
            + 2
            + if OPEN_CLOSE_ON && ld(&OPEN_CLOSE) == 1 {
                2
            } else {
                0
            };
        let mut infantry = count_standing(INFANTRY);
        let mut infantry2 = count_standing(INFANTRY2);
        let mut queued = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
        for _ in 0..8 {
            if queued >= queue_cap
                || infantry + infantry2 + queued >= cap
                || !tier().may_train_combat(army)
                || (saving && infantry + infantry2 >= 6)
            {
                break;
            }
            // GGI deployed is the Allied anti-Rhino answer: target 6
            // instead of the generic AA/AT infantry 4.
            let inf2_target = if ld(&SIDE) == 1 { 6 } else { 4 };
            let slot = if !ty(INFANTRY2).is_none()
                && infantry2 < inf2_target
                && (ld(&SIDE) == 1 || infantry2 * 2 < infantry.max(4))
            {
                INFANTRY2
            } else {
                INFANTRY
            };
            if house.order(&Order::queue_production(ty(slot))).is_err() {
                break;
            }
            queued += 1;
            if slot == INFANTRY2 {
                infantry2 += 1;
            } else {
                infantry += 1;
            }
        }
        // Opening scout dog: one, early, cheap fog probe (Yuri
        // scouts with brutes from the infantry2 line instead).
        if OPEN_SCOUT_ON
            && tier().playbook
            && ld(&SIDE) != 2
            && !ty(SCOUT_UNIT).is_none()
            && count_standing(SCOUT_UNIT) == 0
            && ld(&OPEN_SCOUT_QUEUED) == 0
            && i64::from(frame()) < 6000
            && money >= 300
        {
            st(&OPEN_SCOUT_QUEUED, 1);
            if house
                .order(&Order::queue_production(ty(SCOUT_UNIT)))
                .is_ok()
            {
                Line::new()
                    .text("ironmarshal: opening scout dog queued")
                    .log();
            }
        }
        // Engineer (playtest): keep one for bridge repair/capture.
        // Opening: a seen neutral tech building pulls the engineer
        // far earlier (oil income pays for itself).
        let eng_early = OPEN_NEUTRAL_ON
            && ld(&OPEN_NEUTRAL_CELL) != 0
            && i64::from(frame()) < 15000
            && money >= 800
            && army >= 10;
        if tier().playbook
            && !ty(ENGINEER).is_none()
            && count_standing(ENGINEER) == 0
            && (money >= 6000 && army >= 18 || eng_early)
            && i64::from(frame()) - ld(&ENGINEER_QUEUED_FRAME) >= 4500
        {
            if eng_early && money < 6000 {
                st(&OPEN_ENG_EARLY, ld(&OPEN_ENG_EARLY) + 1);
            }
            st(&ENGINEER_QUEUED_FRAME, i64::from(frame()));
            if house.order(&Order::queue_production(ty(ENGINEER))).is_ok() {
                Line::new().text("ironmarshal: engineer queued").log();
            }
        }
        // Hero (M5e-3): one, late, only with lab + spare money so it
        // never starves the army. Queue attempts are rate-limited;
        // unique-limit refusals are harmless.
        let frame = i64::from(frame());
        if HERO_ON
            && tier().playbook
            && !ty(HERO).is_none()
            && count_standing(LAB) > 0
            && count_standing(HERO) == 0
            && money >= tier().hero_money
            && army >= tier().hero_army
            && frame - ld(&HERO_QUEUED_FRAME) >= 2700
        {
            st(&HERO_QUEUED_FRAME, frame);
            if house.order(&Order::queue_production(ty(HERO))).is_ok() {
                Line::new().text("ironmarshal: hero queued").log();
            }
        }
    }
    // War factory: harvesters first (economy), then counter-composition
    // combat vehicles. Queue kept deep; multiple war factories speed
    // the same house queue.
    if count_standing(WAR_FACTORY) > 0 {
        if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
            if ld(&VEH_READY_SINCE) < 0 {
                st(&VEH_READY_SINCE, i64::from(frame()));
            }
            let _ = house.order(&Order::take_product(KIND_VEHICLE));
        } else {
            st(&VEH_READY_SINCE, -1);
        }
        let mut harvesters = count_standing(HARVESTER);
        let refineries = count_standing(REFINERY);
        let want = tier().harvester_target_side(ld(&SIDE), refineries);
        let (mut aa, mut veh, mut veh2, lab, radar) = (
            count_standing(ANTI_AIR),
            count_standing(VEHICLE),
            count_standing(VEHICLE2),
            count_standing(LAB) > 0,
            count_standing(RADAR) > 0,
        );
        let mut support = count_standing(SUPPORT);
        let mut vqueued = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
        for _ in 0..8 {
            if vqueued >= queue_cap && !(harvesters < want && vqueued < tier().queue_cap) {
                break;
            }
            // Playtest: expand like VERA AI -- a second MCV takes a
            // remote ore field once economy+army can afford it.
            // Crisis insurance: two-plus enemy houses converging
            // queue an escape MCV early; expansion_move drives it
            // to remote ore and deploys a second yard, so losing
            // the main yard (or its repack failing) is not death.
            let insurance = tier().playbook
                && ld(&ENEMY_HOUSES_NEAR) >= 2
                && i64::from(frame()) > 4500
                && money >= 1200
                && refineries >= 1
                && army >= 10
                && count_standing(YARD) < 2
                && count_standing(MCV) == 0
                && count_standing(DEPOT) > 0;
            let expand = insurance
                || tier().playbook
                    && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700
                    && decision::expansion_mcv_wanted(
                        i64::from(frame()),
                        money,
                        refineries,
                        army,
                        count_standing(YARD),
                        count_standing(MCV),
                        mode() == Mode::Defend,
                        count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
                    );
            let slot = if expand {
                st(&EXPAND_QUEUED_FRAME, i64::from(frame()));
                Line::new().text("ironmarshal: expansion mcv queued").log();
                MCV
            } else if harvesters < want && vqueued < 3 {
                // Harvester first when the queue is shallow; the old
                // harvesters+vqueued<want test starved harvesters
                // whenever combat filled the queue.
                HARVESTER
            } else if tier().may_train_combat(army + vqueued) || rich_spend {
                // Playtest: AA was barely built. Remember enemy air
                // for a long window and keep a standing AA floor
                // once radar/airforce stands, not only reactively.
                let eff_air = if i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 9000 {
                    ld(&ENEMY_AIR).max(ld(&AIR_INTEL_COUNT))
                } else if radar {
                    1
                } else {
                    ld(&ENEMY_AIR)
                };
                match decision::pick_vehicle(
                    tier(),
                    ld(&SIDE),
                    eff_air,
                    ld(&ENEMY_VEH),
                    ld(&ENEMY_INF),
                    aa,
                    veh,
                    veh2,
                    support,
                    lab,
                    money,
                ) {
                    decision::VehiclePick::AntiAir if !ty(ANTI_AIR).is_none() => ANTI_AIR,
                    decision::VehiclePick::Advanced => VEHICLE2,
                    // Support prerequisites: V3 needs radar, Mirage /
                    // Magnetron need the lab; fall back to main armor
                    // instead of queueing a refused order.
                    decision::VehiclePick::Support
                        if !ty(SUPPORT).is_none() && (if ld(&SIDE) == 0 { radar } else { lab }) =>
                    {
                        SUPPORT
                    }
                    _ => VEHICLE,
                }
            } else {
                break;
            };
            if house.order(&Order::queue_production(ty(slot))).is_err() {
                break;
            }
            vqueued += 1;
            if slot == HARVESTER {
                harvesters += 1;
            }
            match slot {
                ANTI_AIR => {
                    aa += 1;
                    st(&QUEUED_AA, ld(&QUEUED_AA) + 1);
                }
                VEHICLE => veh += 1,
                VEHICLE2 => veh2 += 1,
                SUPPORT => support += 1,
                _ => {}
            }
            if matches!(slot, VEHICLE | VEHICLE2 | ANTI_AIR | SUPPORT) {
                st(&QUEUED_VEHICLES, ld(&QUEUED_VEHICLES) + 1);
            }
        }
    }
    // Aircraft line (M5e-1 + air-line round). Diagnosis: the old
    // money gate (fast 2000 / slow 5000) never fired -- production
    // cost is paid over build time and the ground/building queues
    // pin credits near zero, so money >= gate and radar/lab
    // standing never align (amazon seed7: money 5356 at frame
    // 3015 before radar, <=401 at every status line after the lab
    // stood; Allied seat peak sample 1274 < 2000). Lowering the
    // gate queued three Kirovs at once and drained the building
    // fund (multi-front v2: amazon7 buildings 24 -> 9, reverted).
    // Fix, same shape as superweapon buildings: no money gate,
    // ONE aircraft at a time, late-economy gate (refineries >= 3,
    // army floor), attempts throttled. The aircraft factory is
    // its own queue; a single 1200-2000 credit airframe paid over
    // build time is absorbable, three at once was not.
    let fast_air = SIDES[ld(&SIDE).max(0) as usize].fast_air;
    if get(house, Prop::Factory_Aircraft_Ready).unwrap_or(0) != 0 {
        let _ = house.order(&Order::take_product(KIND_AIRCRAFT));
    }
    if AIR_ON && tier().playbook && !ty(AIRCRAFT).is_none() && count_standing(RADAR) > 0 {
        st(&AIR_EVALS, ld(&AIR_EVALS) + 1);
        // Pipeline accounting (see AIR_PIPELINE): produced
        // airframes decrement, deaths do not; a pipeline stuck
        // 12000 frames with no delivery was refused async, reset.
        let standing_air = count_standing(AIRCRAFT);
        if standing_air > ld(&AIR_STANDING_PREV) {
            let delivered = standing_air - ld(&AIR_STANDING_PREV);
            st(&AIR_PIPELINE, (ld(&AIR_PIPELINE) - delivered).max(0));
            st(&AIR_PIPELINE_SINCE, i64::from(frame()));
        }
        st(&AIR_STANDING_PREV, standing_air);
        if ld(&AIR_PIPELINE) > 0 && i64::from(frame()) - ld(&AIR_PIPELINE_SINCE) > 12000 {
            st(&AIR_PIPELINE, 0);
        }
        let wing_have = standing_air
            + ld(&AIR_PIPELINE).max(get(house, Prop::Factory_Aircraft_Queued).unwrap_or(0));
        let wing_target = if fast_air { 4 } else { 2 };
        let frame = i64::from(frame());
        if (fast_air || count_standing(LAB) > 0) && army >= tier().air_army {
            if money > ld(&AIR_MONEY_MAX) {
                st(&AIR_MONEY_MAX, money);
            }
            if money < if fast_air { tier().air_money } else { 5000 } {
                st(&AIR_BLOCK_MONEY, ld(&AIR_BLOCK_MONEY) + 1);
            }
        }
        if (fast_air || count_standing(LAB) > 0)
            && army >= tier().air_army
            && count_standing(REFINERY) >= 3
            && wing_have < wing_target
            && frame - ld(&AIR_QUEUE_FRAME) >= 900
            && mode() != Mode::Defend
        {
            st(&AIR_QUEUE_FRAME, frame);
            if house.order(&Order::queue_production(ty(AIRCRAFT))).is_ok() {
                st(&AIR_QUEUED, ld(&AIR_QUEUED) + 1);
                if ld(&AIR_PIPELINE) == 0 {
                    st(&AIR_PIPELINE_SINCE, frame);
                }
                st(&AIR_PIPELINE, ld(&AIR_PIPELINE) + 1);
                Line::new()
                    .text("ironmarshal: aircraft queued wing_have ")
                    .num(wing_have)
                    .text(" money ")
                    .num(money)
                    .text(" count ")
                    .num(ld(&AIR_QUEUED))
                    .log();
            } else {
                st(&AIR_ORDER_ERR, ld(&AIR_ORDER_ERR) + 1);
            }
        }
    }
    // Navy (playtest): keep a small fleet when a shipyard stands.
    if tier().playbook && !ty(NAVAL).is_none() && count_standing(SHIPYARD) > 0 {
        if get(house, Prop::Factory_Naval_Ready).unwrap_or(0) != 0 {
            let _ = house.order(&Order::take_product(4));
        }
        for _ in 0..3 {
            let queued = get(house, Prop::Factory_Naval_Queued).unwrap_or(0);
            if count_standing(NAVAL) + queued >= 4 || money < 4000 {
                break;
            }
            // Capital ship (Dreadnought / Carrier) as the second
            // naval slot once the screen exists; Yuri has none, its
            // naval2 aliases the Boomer and is skipped by handle.
            let capital = !ty(NAVAL2).is_none()
                && ty(NAVAL2).0 != ty(NAVAL).0
                && count_standing(NAVAL) >= 2
                && count_standing(NAVAL2) < 2
                && money >= 6000;
            let slot = if capital { NAVAL2 } else { NAVAL };
            if house.order(&Order::queue_production(ty(slot))).is_err() {
                break;
            }
        }
    }
}

// ------------------------------------------------------- Opening playbook
// Logan 2026-12-27: no-vision opening -- dog/brute + starting
// infantry fog probe, crate pickup, neutral tech capture
// (oil/hospital), garrison, close-start bunker/rush branch.
// Fair play: only Visible/seen_by reads; start waypoints are
// public map knowledge. Every dispatch is counted for bench
// evidence; gates keep the economy first (one dog, one early
// engineer only when a tech building is actually seen).

fn is_open_scout(unit: Techno) -> bool {
    unit.0 != 0 && OPEN_SCOUT.iter().any(|h| ld(h) == unit.0)
}

fn opening(yard_cell: Cell, frame: i64, current: Mode) {
    if !tier().playbook || frame > 40000 || frame - ld(&OPEN_FRAME) < 150 {
        return;
    }
    st(&OPEN_FRAME, frame);
    // Nearest other start (public waypoints): close-start branch.
    if ld(&OPEN_CLOSE) == 0 {
        let mut best = i64::MAX;
        for n in 0..8u32 {
            if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                let d = isqrt(distance2(cell, yard_cell));
                if d > 12 && d < best {
                    best = d;
                }
            }
        }
        if best != i64::MAX {
            st(&OPEN_NEAREST_START, best);
            st(&OPEN_CLOSE, if best <= 52 { 1 } else { 2 });
            Line::new()
                .text("ironmarshal: opening nearest_start ")
                .num(best)
                .text(" close ")
                .num(ld(&OPEN_CLOSE))
                .text(" scout_type ")
                .num(ty(SCOUT_UNIT).0)
                .log();
        }
    }
    // --- Scout legs (frame < 9000): midpoint toward nearest start,
    // perpendicular midpoint, then home. Avoid conflict: visible
    // enemies beside a scout send it home early.
    if OPEN_SCOUT_ON && frame < 9000 && current != Mode::Defend && ld(&OPEN_SCOUT_LEG) < 3 {
        // Assign: produced dog/brute first, one starting infantry.
        let mut cands = [Techno(NO_HANDLE); 8];
        let mut clen = collect(SCOUT_UNIT, &mut cands, 0);
        if ld(&SIDE) == 2 {
            clen = collect(INFANTRY2, &mut cands, clen);
        }
        clen = collect(INFANTRY, &mut cands, clen);
        for slot in OPEN_SCOUT[..1].iter() {
            let cur = ld(slot);
            let alive = cur != 0
                && get(Techno(cur), Prop::Cell).is_ok()
                && get(Techno(cur), Prop::HealthPercent).unwrap_or(0) > 0;
            if !alive {
                st(slot, 0);
                for &u in &cands[..clen] {
                    if !is_open_scout(u) {
                        st(slot, u.0);
                        break;
                    }
                }
            }
        }
        // Leg target.
        let leg = ld(&OPEN_SCOUT_LEG);
        let reached = ld(&OPEN_SCOUT_CELL) != 0
            && OPEN_SCOUT.iter().any(|h| {
                ld(h) != 0
                    && get(Techno(ld(h)), Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, Cell(ld(&OPEN_SCOUT_CELL))) <= 36)
            });
        if ld(&OPEN_SCOUT_CELL) == 0 || reached || frame - ld(&OPEN_SCOUT_SINCE) > 2700 {
            if reached {
                st(&OPEN_SCOUT_REACHED, ld(&OPEN_SCOUT_REACHED) + 1);
            }
            let next_leg = if ld(&OPEN_SCOUT_CELL) == 0 {
                0
            } else {
                leg + 1
            };
            st(&OPEN_SCOUT_LEG, next_leg);
            st(&OPEN_SCOUT_SINCE, frame);
            // Nearest start cell again for the leg geometry.
            let mut start_cell = yard_cell;
            let mut best = i64::MAX;
            for n in 0..8u32 {
                if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                    let d = distance2(cell, yard_cell);
                    if d > 144 && d < best {
                        best = d;
                        start_cell = cell;
                    }
                }
            }
            let (yx, yy) = (i64::from(yard_cell.x()), i64::from(yard_cell.y()));
            let (sx, sy) = (i64::from(start_cell.x()), i64::from(start_cell.y()));
            let target = match next_leg {
                0 => Cell::at(
                    (yx + (sx - yx) * 55 / 100).clamp(2, 249) as u16,
                    (yy + (sy - yy) * 55 / 100).clamp(2, 249) as u16,
                ),
                1 => Cell::at(
                    (yx + (sx - yx) / 3 - (sy - yy) / 3).clamp(2, 249) as u16,
                    (yy + (sy - yy) / 3 + (sx - yx) / 3).clamp(2, 249) as u16,
                ),
                _ => yard_cell,
            };
            st(&OPEN_SCOUT_CELL, target.0);
            for slot in OPEN_SCOUT.iter() {
                if ld(slot) != 0
                    && me()
                        .order(&Order::move_to(&[Techno(ld(slot))], target))
                        .is_ok()
                {
                    st(&OPEN_SCOUT_ORDERS, ld(&OPEN_SCOUT_ORDERS) + 1);
                }
            }
            Line::new()
                .text("ironmarshal: opening scout leg ")
                .num(next_leg)
                .text(" target ")
                .num(i64::from(target.x()))
                .text(",")
                .num(i64::from(target.y()))
                .text(" scouts ")
                .num(ld(&OPEN_SCOUT[0]))
                .text("/")
                .num(ld(&OPEN_SCOUT[1]))
                .log();
        }
        // Conflict avoidance + reissue on a slow cadence.
        for slot in OPEN_SCOUT.iter() {
            let unit = Techno(ld(slot));
            if unit.is_none() {
                continue;
            }
            if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 && ld(&OPEN_SCOUT_LEG) < 2 {
                st(&OPEN_SCOUT_LEG, 2);
                st(&OPEN_SCOUT_CELL, yard_cell.0);
                st(&OPEN_SCOUT_SINCE, frame);
                let _ = me().order(&Order::move_to(&[unit], yard_cell));
            }
        }
    }
    // --- Crate pickup: crates are cell overlays (WoodCrateImg /
    // WaterCrateImg). Scan seen cells near the yard, match the
    // overlay name, send the nearest spare unit.
    if OPEN_CRATE_ON && frame - ld(&OPEN_CRATE_FRAME) >= 900 && ld(&OPEN_CRATE_DISPATCH) < 8 {
        // Taken check for the last dispatch.
        if ld(&OPEN_CRATE_CELL) != 0 && ld(&OPEN_CRATE_UNIT) != 0 {
            let at = get(Techno(ld(&OPEN_CRATE_UNIT)), Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, Cell(ld(&OPEN_CRATE_CELL))) <= 2);
            let overlay_gone = get(Cell(ld(&OPEN_CRATE_CELL)), Prop::Overlay)
                .map(|v| {
                    let mut buf = [0u8; 32];
                    !vera20k_sdk::name_of(vera20k_sdk::NameKind::Overlay, TypeRef(v).id(), &mut buf)
                        .unwrap_or("")
                        .contains("CRATE")
                })
                .unwrap_or(false);
            if at || overlay_gone {
                st(&OPEN_CRATE_TAKEN, ld(&OPEN_CRATE_TAKEN) + 1);
                st(&OPEN_CRATE_CELL, 0);
                st(&OPEN_CRATE_UNIT, 0);
            }
        }
        let mut find = Find::cells()
            .near(yard_cell, 48 * 256)
            .seen_by(me())
            .where_prop(Prop::Overlay, Op::Gt, 0);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let mut crate_cell = 0i64;
        for _ in 0..2 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let cell = Cell(raw);
                let overlay = get(cell, Prop::Overlay).unwrap_or(0);
                if overlay <= 0 {
                    continue;
                }
                let mut buf = [0u8; 32];
                let name = vera20k_sdk::name_of(
                    vera20k_sdk::NameKind::Overlay,
                    TypeRef(overlay).id(),
                    &mut buf,
                )
                .unwrap_or("");
                if ld(&OPEN_OVERLAY_PROBE) < 6 {
                    st(&OPEN_OVERLAY_PROBE, ld(&OPEN_OVERLAY_PROBE) + 1);
                    Line::new()
                        .text("ironmarshal: opening overlay probe ")
                        .text(name)
                        .text(" at ")
                        .num(i64::from(cell.x()))
                        .text(",")
                        .num(i64::from(cell.y()))
                        .log();
                }
                if name.contains("CRATE") || name.contains("Crate") {
                    if ld(&OPEN_CRATE_SEEN_CELL) != cell.0 {
                        st(&OPEN_CRATE_SEEN_CELL, cell.0);
                        st(&OPEN_CRATE_SEEN, ld(&OPEN_CRATE_SEEN) + 1);
                    }
                    if crate_cell == 0 {
                        crate_cell = cell.0;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if crate_cell != 0 && ld(&OPEN_CRATE_CELL) == 0 {
            // Nearest spare: scout first, then infantry/vehicle.
            let mut units = [Techno(NO_HANDLE); 16];
            let mut len = collect(INFANTRY, &mut units, 0);
            len = collect(VEHICLE, &mut units, len);
            let mut best_unit = Techno(NO_HANDLE);
            let mut best_d = i64::MAX;
            for slot in OPEN_SCOUT.iter() {
                if ld(slot) != 0 {
                    if let Ok(c) = get(Techno(ld(slot)), Prop::Cell).map(Cell) {
                        let d = distance2(c, Cell(crate_cell));
                        if d < best_d {
                            best_d = d;
                            best_unit = Techno(ld(slot));
                        }
                    }
                }
            }
            for &u in &units[..len] {
                if is_open_scout(u) {
                    continue;
                }
                if let Ok(c) = get(u, Prop::Cell).map(Cell) {
                    let d = distance2(c, Cell(crate_cell));
                    if d < best_d {
                        best_d = d;
                        best_unit = u;
                    }
                }
            }
            if !best_unit.is_none()
                && best_d <= 18 * 18
                && me()
                    .order(&Order::move_to(&[best_unit], Cell(crate_cell)))
                    .is_ok()
            {
                st(&OPEN_CRATE_FRAME, frame);
                st(&OPEN_CRATE_CELL, crate_cell);
                st(&OPEN_CRATE_UNIT, best_unit.0);
                st(&OPEN_CRATE_DISPATCH, ld(&OPEN_CRATE_DISPATCH) + 1);
                Line::new()
                    .text("ironmarshal: opening crate dispatch count ")
                    .num(ld(&OPEN_CRATE_DISPATCH))
                    .log();
            }
        }
    }
    // --- Neutral buildings: tech capture + garrison candidates.
    if OPEN_NEUTRAL_ON && frame < 24000 {
        // Captured check: target now owned by us.
        if ld(&OPEN_CAPTURE_TARGET) != 0 {
            let target = Techno(ld(&OPEN_CAPTURE_TARGET));
            if get(target, Prop::Owner).unwrap_or(-1) == me().0 {
                st(&OPEN_CAPTURED, ld(&OPEN_CAPTURED) + 1);
                st(&OPEN_CAPTURE_TARGET, 0);
                Line::new()
                    .text("ironmarshal: opening neutral captured count ")
                    .num(ld(&OPEN_CAPTURED))
                    .log();
            }
        }
        if ld(&OPEN_GARRISON_TARGET) != 0
            && get(Techno(ld(&OPEN_GARRISON_TARGET)), Prop::PassengerCount).unwrap_or(0) > 0
            && ld(&OPEN_GARRISONED) < ld(&OPEN_GARRISON_DISPATCH)
        {
            st(&OPEN_GARRISONED, ld(&OPEN_GARRISONED) + 1);
        }
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let (mut tech, mut tech_score, mut tech_cell) = (Techno(NO_HANDLE), i64::MIN, 0i64);
        let (mut gar, mut gar_cell) = (Techno(NO_HANDLE), 0i64);
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                let building = Techno(raw);
                let Ok(cell) = get(building, Prop::Cell).map(Cell) else {
                    continue;
                };
                let d2 = distance2(cell, yard_cell);
                if d2 > 60 * 60 {
                    continue;
                }
                let btype = get(building, Prop::Type).unwrap_or(0);
                let prio = TECH_TYPES
                    .iter()
                    .position(|t| ld(t) != 0 && ld(t) == btype)
                    .map(|i| 5 - i as i64);
                if ld(&OPEN_NEUTRAL_PROBE) < 8 {
                    st(&OPEN_NEUTRAL_PROBE, ld(&OPEN_NEUTRAL_PROBE) + 1);
                    let mut buf = [0u8; 32];
                    let tname = vera20k_sdk::name_of(
                        vera20k_sdk::NameKind::TechnoType,
                        TypeRef(btype).id(),
                        &mut buf,
                    )
                    .unwrap_or("");
                    Line::new()
                        .text("ironmarshal: opening neutral probe ")
                        .text(tname)
                        .text(" at ")
                        .num(i64::from(cell.x()))
                        .text(",")
                        .num(i64::from(cell.y()))
                        .text(" dist ")
                        .num(isqrt(d2))
                        .text(" prio ")
                        .num(prio.unwrap_or(0))
                        .text(" space ")
                        .num(get(building, Prop::TransportSpaceLeft).unwrap_or(-9))
                        .text(" cap ")
                        .num(if btype > 0 {
                            get(Techno(btype), Prop::Passengers).unwrap_or(-9)
                        } else {
                            -9
                        })
                        .log();
                }
                // Bridge huts (prio 1) belong to bridge doctrine;
                // opening capture is for income/tech buildings.
                if let Some(prio) = prio.filter(|&p| p >= 3) {
                    if ld(&OPEN_NEUTRAL_CELL) != cell.0 {
                        st(&OPEN_NEUTRAL_SEEN, ld(&OPEN_NEUTRAL_SEEN) + 1);
                    }
                    st(&OPEN_NEUTRAL_CELL, cell.0);
                    let score = prio * 10000 - d2;
                    if score > tech_score {
                        tech_score = score;
                        tech = building;
                        tech_cell = cell.0;
                    }
                } else if gar.is_none() && d2 <= 30 * 30 {
                    let space = get(building, Prop::TransportSpaceLeft).unwrap_or(0);
                    let cap = if btype > 0 {
                        get(Techno(btype), Prop::Passengers).unwrap_or(0)
                    } else {
                        0
                    };
                    if space > 0 || cap > 0 {
                        gar = building;
                        gar_cell = cell.0;
                    }
                }
            }
        }
        // Capture dispatch. Engineer must be on-map: owned() also
        // matches the factory-held queued engineer, whose capture
        // order is refused GONE (BayOPigs probe cmd17 reason1).
        let mut eng = [Techno(NO_HANDLE); 4];
        let engineer = if collect(ENGINEER, &mut eng, 0) > 0 {
            eng[0]
        } else {
            Techno(NO_HANDLE)
        };
        if !tech.is_none()
            && !engineer.is_none()
            && ld(&OPEN_CAPTURE_DISPATCH) < 2
            && army_size() >= 22
            && distance2(Cell(tech_cell), yard_cell) <= 42 * 42
            && frame - ld(&OPEN_CAPTURE_FRAME) >= 4500
            && current != Mode::Defend
            && me()
                .order(&Order::capture_building(&[engineer], tech))
                .is_ok()
        {
            st(&OPEN_CAPTURE_FRAME, frame);
            st(&OPEN_CAPTURE_TARGET, tech.0);
            st(&OPEN_CAPTURE_DISPATCH, ld(&OPEN_CAPTURE_DISPATCH) + 1);
            // Bridge doctrine must not double-dispatch the engineer.
            st(&BRIDGE_REPAIR_FRAME, frame);
            // No escort attack-move onto the building cell: the
            // escort stands on the entry cell and the engineer
            // never gets in (BayOPigs oil dist 15, dispatch at
            // 1156, still neutral at 12016).
            let sent = 0;
            Line::new()
                .text("ironmarshal: opening neutral capture dispatch count ")
                .num(ld(&OPEN_CAPTURE_DISPATCH))
                .text(" escort ")
                .num(sent)
                .log();
        } else if !gar.is_none()
            && frame < 9000
            && frame - ld(&OPEN_GARRISON_FRAME) >= 2700
            && count_standing(INFANTRY) >= 8
            && current != Mode::Defend
        {
            // Garrison: Enter order on a civilian building near
            // home (defensive strongpoint, Logan opening idea).
            let mut inf = [Techno(NO_HANDLE); 8];
            let len = collect(INFANTRY, &mut inf, 0);
            let mut squad = [Techno(NO_HANDLE); 3];
            let mut n = 0;
            for &u in &inf[..len] {
                if n < 3 && !is_open_scout(u) {
                    squad[n] = u;
                    n += 1;
                }
            }
            if n == 3
                && me()
                    .order(&Order::new(Command::Enter, gar.0, 0, &squad))
                    .is_ok()
            {
                st(&OPEN_GARRISON_FRAME, frame);
                st(&OPEN_GARRISON_TARGET, gar.0);
                st(&OPEN_GARRISON_DISPATCH, ld(&OPEN_GARRISON_DISPATCH) + 1);
                Line::new()
                    .text("ironmarshal: opening garrison dispatch count ")
                    .num(ld(&OPEN_GARRISON_DISPATCH))
                    .text(" at ")
                    .num(i64::from(Cell(gar_cell).x()))
                    .text(",")
                    .num(i64::from(Cell(gar_cell).y()))
                    .log();
            }
        }
        // Engineer steal: visible enemy yard close by, engineer
        // idle, army escort available (close-start branch).
        if ld(&OPEN_CLOSE) == 1
            && !engineer.is_none()
            && frame < 15000
            && frame - ld(&OPEN_CAPTURE_FRAME) >= 2700
            && army_size() >= 14
            && current != Mode::Defend
        {
            let mut find = Find::objects()
                .seen_by(me())
                .where_prop(Prop::Visible, Op::Eq, 1)
                .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
                .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
            let mut page = [NO_HANDLE; 16];
            if let Ok((count, _)) = find.page(&mut page, 0) {
                for &raw in &page[..count] {
                    let building = Techno(raw);
                    let btype = get(building, Prop::Type).unwrap_or(0);
                    let is_yard = (0..3).any(|side| ld(&TYPES[side][YARD]) == btype);
                    let near = get(building, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 45 * 45);
                    if is_yard
                        && near
                        && me()
                            .order(&Order::capture_building(&[engineer], building))
                            .is_ok()
                    {
                        st(&OPEN_CAPTURE_FRAME, frame);
                        st(&OPEN_STEAL_DISPATCH, ld(&OPEN_STEAL_DISPATCH) + 1);
                        Line::new()
                            .text("ironmarshal: opening engineer steal dispatch count ")
                            .num(ld(&OPEN_STEAL_DISPATCH))
                            .log();
                        break;
                    }
                }
            }
        }
    }
}

// -------------------------------------------------------------- Strategy

fn strategy(yard_cell: Cell) {
    let frame = i64::from(frame());
    let army = army_size();
    // One enemy scan per visit: threat is merged into the
    // composition scan (ops throttle; the old visible_threat scan
    // duplicated 4 pages of the same query every visit).
    scan_enemy_composition(yard_cell);
    let threat = ld(&THREAT_NEAR);
    let since_wave = frame - ld(&WAVE_FRAME);
    let threshold = tier().attack_threshold(
        get(me(), Prop::Money).unwrap_or(0),
        count_standing(REFINERY),
    ) + if ld(&SIDE) == 1 { 4 } else { 0 };
    let next = decision::next_mode(
        mode(),
        army,
        threat,
        since_wave >= tier().wave_cooldown,
        threshold,
    );
    if CRISIS_ON && crisis(yard_cell, frame, army) {
        return;
    }
    if budget_left() > 400_000 {
        opening(yard_cell, frame, next);
    }
    // Harvester care at 150-frame cadence is plenty for idle/stuck
    // recovery and saves a collect + per-unit reads every visit.
    if frame % 150 < 45 {
        harvester_care(yard_cell, frame);
    }
    if budget_left() > 250_000 {
        expansion_move(yard_cell, frame);
    }
    sell_blocker(frame);
    if budget_left() > 250_000 {
        bridge_doctrine(yard_cell, frame, next);
        congestion_adjust(yard_cell, frame, next);
        naval_sortie(frame);
    }
    if tier().playbook && budget_left() > 250_000 {
        superweapon(yard_cell, frame);
    }
    // Ops throttle: playbook scans are the last big spender in
    // the visit; when the frame budget is already mostly spent
    // (long-lived 4v4 seats, Death1 ops_max 460155) skip this
    // visit's rotation instead of stacking toward the hard cap.
    // Squad exit checks run again next strategy visit.
    if budget_left() > 200_000 {
        playbook(yard_cell, frame, next);
    }
    if next != mode() {
        st(&MODE, next.code());
        Line::new()
            .text("ironmarshal: mode ")
            .text(next.name())
            .text(" army ")
            .num(army)
            .text(" threat ")
            .num(threat)
            .log();
    }
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: status frame ")
            .num(frame)
            .text(" mode ")
            .text(next.name())
            .text(" army ")
            .num(army)
            .text(" harvesters ")
            .num(count_standing(HARVESTER))
            .text(" refineries ")
            .num(count_standing(REFINERY))
            .text(" money ")
            .num(get(me(), Prop::Money).unwrap_or(0))
            .text(" buildings pow/bar/ref/war/rad/def/lab ")
            .num(count_standing(POWER))
            .text("/")
            .num(count_standing(BARRACKS))
            .text("/")
            .num(count_standing(REFINERY))
            .text("/")
            .num(count_standing(WAR_FACTORY))
            .text("/")
            .num(count_standing(RADAR))
            .text("/")
            .num(count_standing(DEFENSE))
            .text("/")
            .num(count_standing(LAB))
            .log();
        Line::new()
            .text("ironmarshal: place ok ")
            .num(ld(&PLACE_OK))
            .text(" fail ")
            .num(ld(&PLACE_FAILS))
            .text(" nocand ")
            .num(ld(&PLACE_NOCAND))
            .text(" ready ")
            .num(get(me(), Prop::Factory_Building_Ready).unwrap_or(-9))
            .text(" queued ")
            .num(get(me(), Prop::Factory_Building_Queued).unwrap_or(-9))
            .text(" type ")
            .num(get(me(), Prop::Factory_Building_Type).unwrap_or(-9))
            .log();
        Line::new()
            .text("ironmarshal: playtest harv_recovered ")
            .num(ld(&HARV_RECOVERED))
            .text(" expansions ")
            .num(ld(&EXPANSIONS))
            .text(" yards ")
            .num(count_standing(YARD))
            .text(" exit_evals ")
            .num(ld(&EXIT_EVALS))
            .text(" exit_blocked ")
            .num(ld(&EXIT_BLOCKED))
            .text(" sold_blockers ")
            .num(ld(&SOLD_BLOCKERS))
            .text(" bridge_blows ")
            .num(ld(&BRIDGE_BLOWS))
            .text(" bridge_repairs ")
            .num(ld(&BRIDGE_REPAIRS))
            .log();
        Line::new()
            .text("ironmarshal: playtest2 mf_peak ")
            .num(ld(&MF_PEAK))
            .text(" sectors ")
            .num(ld(&MF_SECTORS))
            .text(" span ")
            .num(ld(&MAP_SPAN))
            .text(" harass/dual/air ")
            .num(ld(&HARASS_COUNT))
            .text("/")
            .num(ld(&DUAL_COUNT))
            .text("/")
            .num(ld(&AIR_COUNT))
            .text(" ally_evals ")
            .num(ld(&ALLY_EVALS))
            .text(" ally_aids ")
            .num(ld(&ALLY_AIDS))
            .text(" ally_seen_max ")
            .num(ld(&ALLY_SEEN_MAX))
            .text(" ally_threat_max ")
            .num(ld(&ALLY_THREAT_MAX))
            .text(" sw_launches ")
            .num(ld(&SW_LAUNCHES))
            .text(" sw_refused ")
            .num(ld(&SW_REFUSED))
            .text(" sw_ready ")
            .num(ld(&SW_READY_SEEN))
            .text(" super1/2 ")
            .num(count_standing(SUPER1))
            .text("/")
            .num(count_standing(SUPER2))
            .text(" ally_reloc ")
            .num(ld(&ALLY_RELOC))
            .text(" congestion_detect ")
            .num(ld(&CONGESTION_DETECT))
            .text(" congestion_adjust ")
            .num(ld(&CONGESTION_ADJUST))
            .text(" congestion_recovered ")
            .num(ld(&CONGESTION_RECOVERED))
            .text(" shipyard ")
            .num(count_standing(SHIPYARD))
            .text(" naval ")
            .num(count_standing(NAVAL))
            .text(" naval_sorties ")
            .num(ld(&NAVAL_SORTIES))
            .text(" anti_air ")
            .num(count_standing(ANTI_AIR))
            .text(" aircraft ")
            .num(count_standing(AIRCRAFT))
            .text(" power_margin ")
            .num(
                get(me(), Prop::PowerOutput).unwrap_or(0)
                    - get(me(), Prop::PowerDrain).unwrap_or(0),
            )
            .log();
        Line::new()
            .text("ironmarshal: opening close ")
            .num(ld(&OPEN_CLOSE))
            .text(" nearest_start ")
            .num(ld(&OPEN_NEAREST_START))
            .text(" scout ")
            .num(ld(&OPEN_SCOUT_ORDERS))
            .text("/")
            .num(ld(&OPEN_SCOUT_REACHED))
            .text(" crate ")
            .num(ld(&OPEN_CRATE_SEEN))
            .text("/")
            .num(ld(&OPEN_CRATE_DISPATCH))
            .text("/")
            .num(ld(&OPEN_CRATE_TAKEN))
            .text(" neutral ")
            .num(ld(&OPEN_NEUTRAL_SEEN))
            .text("/")
            .num(ld(&OPEN_CAPTURE_DISPATCH))
            .text("/")
            .num(ld(&OPEN_CAPTURED))
            .text(" gar ")
            .num(ld(&OPEN_GARRISON_DISPATCH))
            .text("/")
            .num(ld(&OPEN_GARRISONED))
            .text(" steal ")
            .num(ld(&OPEN_STEAL_DISPATCH))
            .text(" eng_early ")
            .num(ld(&OPEN_ENG_EARLY))
            .log();
        Line::new()
            .text("ironmarshal: combined veh/veh2/aa/support/inf/inf2/air/naval ")
            .num(count_standing(VEHICLE))
            .text("/")
            .num(count_standing(VEHICLE2))
            .text("/")
            .num(count_standing(ANTI_AIR))
            .text("/")
            .num(count_standing(SUPPORT))
            .text("/")
            .num(count_standing(INFANTRY))
            .text("/")
            .num(count_standing(INFANTRY2))
            .text("/")
            .num(count_standing(AIRCRAFT))
            .text("/")
            .num(count_standing(NAVAL) + count_standing(NAVAL2))
            .text(" queued_vehicles ")
            .num(ld(&QUEUED_VEHICLES))
            .text(" queued_aa ")
            .num(ld(&QUEUED_AA))
            .text(" aa_defense ")
            .num(count_standing(AA_DEFENSE))
            .text(" yards ")
            .num(count_standing(YARD))
            .text(" mcvs ")
            .num(count_standing(MCV))
            .text(" crisis_air/ground/destnone/reloc ")
            .num(ld(&CRISIS_AIR_EVALS))
            .text("/")
            .num(ld(&CRISIS_GROUND_EVALS))
            .text("/")
            .num(ld(&CRISIS_DEST_NONE))
            .text("/")
            .num(ld(&RELOCATIONS))
            .log();
        Line::new()
            .text("ironmarshal: airline evals ")
            .num(ld(&AIR_EVALS))
            .text(" block_money ")
            .num(ld(&AIR_BLOCK_MONEY))
            .text(" money_max ")
            .num(ld(&AIR_MONEY_MAX))
            .text(" queued ")
            .num(ld(&AIR_QUEUED))
            .text(" order_err ")
            .num(ld(&AIR_ORDER_ERR))
            .text(" ammo_max ")
            .num(ld(&AIR_AMMO_MAX))
            .text(" strike_block wing/intel/other/front/ammo ")
            .num(ld(&AIR_BLOCK_WING))
            .text("/")
            .num(ld(&AIR_BLOCK_INTEL))
            .text("/")
            .num(ld(&AIR_BLOCK_OTHER))
            .text("/")
            .num(ld(&AIR_BLOCK_FRONT))
            .text("/")
            .num(ld(&AIR_BLOCK_AMMO))
            .log();
    }
    match next {
        Mode::Defend => {
            // Heavy threat: recall everything home first (defend
            // orders the whole army to the yard); micro focus-fire
            // must not veto the recall while a wave is out.
            if threat >= 8 || ld(&ENEMY_POWER_NEAR) >= 64 {
                defend(yard_cell);
            } else if !micro(yard_cell, frame, next) {
                defend(yard_cell);
            }
        }
        Mode::Attack => {
            // No suicide wave with the starting escort: the economy
            // (refinery + war factory) must stand first, and the
            // wave needs a tank core, not an infantry headcount.
            let main_vehicles =
                count_standing(VEHICLE) + count_standing(VEHICLE2) + count_standing(SUPPORT);
            if tier().should_attack(next, army, since_wave, threshold)
                && decision::wave_ready_with_air(main_vehicles, army, count_standing(AIRCRAFT))
                && count_standing(REFINERY) > 0
                && count_standing(WAR_FACTORY) > 0
            {
                attack_wave(yard_cell, frame, threshold);
            }
        }
        Mode::Develop => {}
    }
    ally_aid(frame, next);
}

/// Visible enemy composition counts for counter-production
/// (fair play: `Visible` only).
fn scan_enemy_composition(yard_cell: Cell) {
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut air, mut inf, mut veh) = (0i64, 0i64, 0i64);
    let (mut harv, mut refinery_cell) = (0i64, 0i64);
    let (mut power_near, mut power_intel, mut peak_cell, mut peak_power) = (0i64, 0i64, 0i64, 0i64);
    let mut power_total = 0i64;
    let (mut air_power_near, mut air_near) = (0i64, 0i64);
    let (mut power_far, mut air_power_far, mut air_far) = (0i64, 0i64, 0i64);
    let (mut peak_far_cell, mut peak_far_power) = (0i64, 0i64);
    let mut threat = 0i64;
    let mut enemy_owners = [0i64; 8];
    let mut enemy_owner_count = 0usize;
    let intel = Cell(ld(&INTEL_CELL));
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let unit_type = get(unit, Prop::Type).unwrap_or(0);
            let is_harvester =
                (0..SIDES.len()).any(|side| ld(&TYPES[side][HARVESTER]) == unit_type);
            let is_refinery = (0..SIDES.len()).any(|side| ld(&TYPES[side][REFINERY]) == unit_type);
            if is_harvester {
                harv += 1;
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            if is_refinery {
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            let category = get(unit, Prop::Category).unwrap_or(-1);
            match category {
                c if c == Category::Aircraft as i64 => air += 1,
                c if c == Category::Infantry as i64 => inf += 1,
                c if c == Category::Vehicle as i64 => veh += 1,
                _ => {}
            }
            if category == Category::Infantry as i64
                || category == Category::Vehicle as i64
                || category == Category::Aircraft as i64
            {
                let cost = if unit_type > 0 {
                    get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                } else {
                    700
                };
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                let power = decision::unit_power(cost, hp, 100);
                power_total += power;
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 2025 {
                        air_power_near += power;
                        air_near += 1;
                    }
                    // Crisis early warning: air groups tracked to 70
                    // cells, ground power to 45. Ground at 70 ablated
                    // bot-hardening2: staging armies counted as a
                    // crisis and seed1/13/ally1/7 relocated into
                    // death (MCV lost, buildings 5/0/0).
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 4900 {
                        air_power_far += power;
                        air_far += 1;
                    }
                    if distance2(cell, yard_cell) <= 2025 {
                        power_far += power;
                        if let Ok(owner) = get(unit, Prop::Owner) {
                            if owner > 0
                                && !enemy_owners[..enemy_owner_count].contains(&owner)
                                && enemy_owner_count < enemy_owners.len()
                            {
                                enemy_owners[enemy_owner_count] = owner;
                                enemy_owner_count += 1;
                            }
                        }
                        if power > peak_far_power {
                            peak_far_power = power;
                            peak_far_cell = cell.0;
                        }
                    }
                    if distance2(cell, yard_cell) <= 900 {
                        power_near += power;
                        if power > peak_power {
                            peak_power = power;
                            peak_cell = cell.0;
                        }
                    }
                    // Threat for Defend mode: ground combat units
                    // within 28 cells (early recall; the old 20-cell
                    // radius noticed the counterattack too late).
                    if (category == Category::Infantry as i64
                        || category == Category::Vehicle as i64)
                        && distance2(cell, yard_cell) <= 784
                    {
                        threat += 1;
                    }
                    if ld(&INTEL_CELL) != 0 && distance2(cell, intel) <= 225 {
                        power_intel += power;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    st(&THREAT_NEAR, threat);
    st(&ENEMY_HOUSES_NEAR, enemy_owner_count as i64);
    st(&ENEMY_POWER_NEAR, power_near);
    st(&ENEMY_AIR_POWER_NEAR, air_power_near);
    st(&ENEMY_AIR_NEAR, air_near);
    st(&ENEMY_POWER_FAR, power_far);
    st(&ENEMY_AIR_POWER_FAR, air_power_far);
    st(&ENEMY_AIR_FAR, air_far);
    if peak_far_cell != 0 {
        st(&ENEMY_PEAK_FAR_CELL, peak_far_cell);
    }
    st(&ENEMY_POWER_TOTAL, power_total);
    st(&ENEMY_POWER_INTEL, power_intel);
    if peak_cell != 0 {
        st(&ENEMY_PEAK_CELL, peak_cell);
    }
    st(&ENEMY_AIR, air);
    if air > 0 {
        st(&AIR_INTEL_FRAME, i64::from(frame()));
        st(&AIR_INTEL_COUNT, air);
    }
    st(&ENEMY_INF, inf);
    st(&ENEMY_VEH, veh);
    if refinery_cell != 0 {
        st(&INTEL_CELL, refinery_cell);
        st(&INTEL_FRAME, i64::from(frame()));
        st(&INTEL_HARVESTERS, harv);
        st(&INTEL_REFINERY, 1);
    }
}

fn collect_army(army: &mut [Techno; vera20k_sdk::ORDER_UNITS]) -> usize {
    let len = collect(VEHICLE, army, 0);
    let len = collect(VEHICLE2, army, len);
    let len = collect(ANTI_AIR, army, len);
    let len = collect(SUPPORT, army, len);
    let len = collect(INFANTRY, army, len);
    let mut len = collect(INFANTRY2, army, len);
    // Opening scouts stay on their fog-probe legs instead of being
    // recalled by defend/wave orders (frame < 9000 only).
    if i64::from(frame()) < 9000 || ld(&OPEN_CRATE_UNIT) != 0 {
        let mut write = 0;
        for read in 0..len {
            if !is_open_scout(army[read]) && army[read].0 != ld(&OPEN_CRATE_UNIT) {
                army[write] = army[read];
                write += 1;
            }
        }
        len = write;
    }
    len
}

fn defend(yard_cell: Cell) {
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    let frame = i64::from(frame());
    let mut keep = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let mut keep_len = 0usize;
    for &unit in &army[..len] {
        if is_retreating(unit, frame) || in_squad(&AMBUSH, unit) || is_hero_squad(unit) {
            continue;
        }
        // Multi-front: side lines are not recalled by a routine
        // defend order (that collapsed every second front); only a
        // heavy threat (>=12 near) pulls them home.
        if ld(&THREAT_NEAR) < 12 && (in_squad(&HARASS, unit) || in_squad(&DUAL, unit)) {
            continue;
        }
        if ld(&WEIJIU_SINCE) > 0
            && get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, yard_cell) > 900)
        {
            continue;
        }
        keep[keep_len] = unit;
        keep_len += 1;
    }
    if keep_len == 0 {
        return;
    }
    let (army, len) = (keep, keep_len);
    // Fight at home: attack-move onto the yard area; visible enemies
    // there are engaged on the way.
    let _ = me().order(&Order::attack_move(&army[..len], yard_cell));
}

fn attack_wave(yard_cell: Cell, frame: i64, threshold: i64) {
    // M5c lesson (ablated on amazon): splitting the wave into formation
    // groups with offset destinations feeds units in piecemeal and loses
    // the deathball trade M5b won with. The wave stays one attack-move
    // blob; tactical value comes from micro (focus/retreat) between
    // waves, not from splitting the order.
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    if (len as i64) < threshold {
        return;
    }
    // Harass squad is independent: it never joins the deathball wave.
    let mut wave = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let mut wave_len = 0usize;
    for &unit in &army[..len] {
        if !HARASS.iter().any(|h| ld(h) == unit.0 && unit.0 != 0) && !is_hero_squad(unit) {
            wave[wave_len] = unit;
            wave_len += 1;
        }
    }
    let (army, len) = (wave, wave_len);
    if (len as i64) < threshold {
        return;
    }
    let reserve = tier().reserve_count(Mode::Attack, len as i64) as usize;
    let send = len - reserve.min(len);
    let (focus_building, target) = match visible_enemy_building(yard_cell) {
        Some((building, cell)) => {
            st(&SCOUT_TARGET, 0);
            (Some(building), cell)
        }
        None => match scout_target(&army[..send], yard_cell, frame) {
            Some(cell) => (None, cell),
            None => return,
        },
    };
    // M5e-2 dual-route: flank (<=35%) to the intel cell when gates
    // pass; otherwise the whole wave stays one deathball.
    let mut main_send = send;
    // Flank target: fresh intel cell when it is a genuinely second
    // axis; otherwise a perpendicular offset from the main target
    // (feint sector). The intel-only version never fired in team
    // games -- intel was stale or on top of the main target.
    let intel_cell = Cell(ld(&INTEL_CELL));
    let intel_fresh = ld(&INTEL_CELL) != 0
        && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2
        && distance2(intel_cell, target) > 64;
    let flank_target = if intel_fresh {
        intel_cell
    } else {
        let side = if ld(&WAVES) % 2 == 0 { 1i64 } else { -1 };
        Cell::at(
            (i64::from(target.x()) + 12 * side).clamp(2, 249) as u16,
            (i64::from(target.y()) - 12 * side).clamp(2, 249) as u16,
        )
    };
    if DUAL_ON
        && ld(&DUAL_START) <= 0
        && frame >= ld(&DUAL_UNTIL)
        && ld(&DUAL_COUNT) < decision::DUAL_MAX_PER_MATCH
        && len >= 30
    {
        let flank = (send as i64 * 25 / 100).clamp(4, 12);
        let own_power = decision::unit_power(900, 100, 100) * send as i64;
        let flank_power = decision::unit_power(900, 100, 100) * flank;
        let eta_main = decision::eta_frames(isqrt(distance2(yard_cell, target)), 100)
            + ld(&BOTTLENECK_WAIT).max(0) * 15;
        let eta_flank = decision::eta_frames(isqrt(distance2(yard_cell, flank_target)), 100)
            + ld(&BOTTLENECK_WAIT).max(0) * 15;
        if front_slot_open(frame, len as i64)
            && decision::occupation_ok(
                len as i64,
                harass_alive() + squad_alive(&AMBUSH),
                flank,
                tier().reserve_percent,
            )
            && decision::dual_eligible(
                len as i64,
                flank,
                own_power,
                flank_power,
                if intel_fresh {
                    decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME))
                } else {
                    0
                },
                eta_main,
                eta_flank,
                if intel_fresh {
                    frame - ld(&INTEL_FRAME)
                } else {
                    0
                },
            )
        {
            let f = flank as usize;
            if me()
                .order(&Order::attack_move(&army[send - f..send], flank_target))
                .is_ok()
            {
                for (i, h) in DUAL.iter().enumerate() {
                    st(h, if i < f { army[send - f + i].0 } else { 0 });
                }
                st(&DUAL_START, flank);
                st(&DUAL_SINCE, frame);
                st(&DUAL_CELL, flank_target.0);
                st(&DUAL_MAIN_CELL, target.0);
                st(&DUAL_COUNT, ld(&DUAL_COUNT) + 1);
                main_send = send - f;
                Line::new()
                    .text("ironmarshal: dual start count ")
                    .num(ld(&DUAL_COUNT))
                    .text(" flank ")
                    .num(flank)
                    .text(" main ")
                    .num(main_send as i64)
                    .text(" sector ")
                    .num(decision::sector_of(
                        i64::from(flank_target.x()) - i64::from(yard_cell.x()),
                        i64::from(flank_target.y()) - i64::from(yard_cell.y()),
                        ld(&MF_SECTORS),
                    ))
                    .text(" fronts ")
                    .num(active_fronts(frame))
                    .log();
            }
        }
    }
    // Ally coordination: ally combat units already near the target
    // means a joint timing window; we keep the same target.
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64);
        let mut page = [NO_HANDLE; 16];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            let near = page[..count]
                .iter()
                .filter(|&&raw| {
                    get(Techno(raw), Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, target) <= 900)
                })
                .count();
            if near > 0 {
                st(&ALLY_COORD, ld(&ALLY_COORD) + 1);
                Line::new()
                    .text("ironmarshal: ally coordinated attack ally_units ")
                    .num(near as i64)
                    .text(" count ")
                    .num(ld(&ALLY_COORD))
                    .log();
            }
        }
    }
    if me()
        .order(&Order::attack_move(&army[..main_send], target))
        .is_ok()
    {
        st(&WAVE_FRAME, frame);
        st(&WAVE_TARGET_CELL, target.0);
        st(&WAVES, ld(&WAVES) + 1);
        if let Some(building) = focus_building {
            st(&FOCUS, building.0);
            st(&FOCUS_FRAME, frame);
        }
        Line::new()
            .text("ironmarshal: wave ")
            .num(ld(&WAVES))
            .text(" frame ")
            .num(frame)
            .text(" units ")
            .num(send as i64)
            .text(" reserve ")
            .num(reserve as i64)
            .text(" target ")
            .num(i64::from(target.x()))
            .text(",")
            .num(i64::from(target.y()))
            .log();
    }
}

/// Best visible enemy building by utility (nearer/weaker first).
/// Fair play: `Visible` for the bot's own viewpoint only.
fn visible_enemy_building(from: Cell) -> Option<(Techno, Cell)> {
    // Team-play joint timing: enemy buildings already near ally
    // combat units get a utility bonus, so independent bot seats
    // converge on the same target in the same window instead of
    // four separate waves hitting four bases.
    let mut ally_cells = [0i64; 32];
    let mut ally_len = 0usize;
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64);
        let mut page = [NO_HANDLE; 32];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                if ally_len < ally_cells.len()
                    && get(Techno(raw), Prop::Category).unwrap_or(-1) != Category::Building as i64
                {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        ally_cells[ally_len] = cell.0;
                        ally_len += 1;
                    }
                }
            }
        }
    }
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<(Techno, Cell)> = None;
    let mut best_utility = i64::MIN;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let building = Techno(raw);
            let Ok(cell) = get(building, Prop::Cell).map(Cell) else {
                continue;
            };
            let health = get(building, Prop::HealthPercent).unwrap_or(100);
            let joint = ally_cells[..ally_len]
                .iter()
                .any(|&c| distance2(cell, Cell(c)) <= 400);
            let utility = decision::target_utility(distance2(cell, from), health, 0)
                + if joint { 4000 } else { 0 };
            if utility > best_utility {
                best_utility = utility;
                best = Some((building, cell));
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best
}

// ------------------------------------------------------- Tactical (M5c)

/// Building valuation for focus fire: production, power and defense
/// first, then economy, then everything else. Type comparison against
/// all three sides' known types; only called on visible buildings.
fn building_kind_bonus(building: Techno) -> i64 {
    let Ok(ty) = get(building, Prop::Type) else {
        return 0;
    };
    for side in 0..SIDES.len() {
        for (slot, bonus) in [
            (WAR_FACTORY, 6),
            (BARRACKS, 5),
            (POWER, 5),
            (DEFENSE, 4),
            (REFINERY, 3),
            (LAB, 3),
            (RADAR, 2),
            (YARD, 2),
        ] {
            if ld(&TYPES[side][slot]) == ty {
                return bonus;
            }
        }
    }
    0
}

fn is_retreating(unit: Techno, frame: i64) -> bool {
    RETREATING
        .iter()
        .zip(RETREAT_UNTIL.iter())
        .any(|(handle, until)| ld(handle) == unit.0 && frame < ld(until))
}

fn mark_retreating(unit: Techno, frame: i64) {
    for (handle, until) in RETREATING.iter().zip(RETREAT_UNTIL.iter()) {
        if ld(handle) == unit.0 || ld(handle) == 0 || frame >= ld(until) {
            st(handle, unit.0);
            st(until, frame + 1800);
            return;
        }
    }
}

fn clear_retreating(unit: Techno) {
    for handle in RETREATING.iter() {
        if ld(handle) == unit.0 {
            st(handle, 0);
        }
    }
}

/// Defend-only tactical micro, evaluated every strategy visit
/// (30 frames): low-health vehicles break off to the yard, and the
/// healthy army focus-fires wounded visible attackers. Attack waves
/// are deliberately NOT microed: amazon ablations (formation split,
/// focus chasing, low-health/wave retreat, kiting, AA following) all
/// broke the M5b deathball trade and lost a won game, while defend
/// micro won earlier with a better exchange. Returns true when an
/// order was issued (defend fallback skipped). Fair play: `Visible`.
fn micro(yard_cell: Cell, frame: i64, _current: Mode) -> bool {
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    if len == 0 {
        return false;
    }
    // 1. Low-health break-off (vehicles; infantry trades cheaply).
    let mut healthy = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let mut healthy_len = 0usize;
    let mut broke_off = false;
    for &unit in &army[..len] {
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        if hp >= decision::RECOVER_HP {
            clear_retreating(unit);
        }
        let category = get(unit, Prop::Category).unwrap_or(-1);
        let far = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|cell| distance2(cell, yard_cell) > 64);
        if category == Category::Vehicle as i64
            && hp < decision::RETREAT_HP
            && far
            && get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0
            && !is_retreating(unit, frame)
        {
            mark_retreating(unit, frame);
            let _ = me().order(&Order::move_to(&[unit], yard_cell));
            broke_off = true;
            continue;
        }
        if !is_retreating(unit, frame) && !in_squad(&AMBUSH, unit) && !is_hero_squad(unit) {
            healthy[healthy_len] = unit;
            healthy_len += 1;
        }
    }
    if healthy_len == 0 {
        return broke_off;
    }
    // Army centroid of healthy units away from home (the wave), else all.
    let (mut cx, mut cy, mut far_count) = (0i64, 0i64, 0i64);
    for &unit in &healthy[..healthy_len] {
        if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
            if distance2(cell, yard_cell) > 625 {
                cx += i64::from(cell.x());
                cy += i64::from(cell.y());
                far_count += 1;
            }
        }
    }
    let centroid = if far_count > 0 {
        Cell::at((cx / far_count) as u16, (cy / far_count) as u16)
    } else {
        yard_cell
    };
    // Scan visible enemies near the centroid: focus candidate + count.
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut focus: Option<(Techno, Cell)> = None;
    let mut focus_is_building = false;
    let mut focus_hp = 100i64;
    let mut focus_utility = i64::MIN;
    for _ in 0..6 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let enemy = Techno(raw);
            let category = get(enemy, Prop::Category).unwrap_or(-1);
            let Ok(cell) = get(enemy, Prop::Cell).map(Cell) else {
                continue;
            };
            let dist2 = distance2(cell, centroid);
            if dist2 > 20 * 20 {
                continue;
            }
            let (category_bonus, kind_bonus) = match category {
                c if c == Category::Vehicle as i64 => (2, 0),
                c if c == Category::Infantry as i64 => (1, 0),
                c if c == Category::Aircraft as i64 => (4, 0),
                c if c == Category::Building as i64 => (0, building_kind_bonus(enemy)),
                _ => continue,
            };
            let hp = get(enemy, Prop::HealthPercent).unwrap_or(100);
            let utility = decision::focus_utility(category_bonus, kind_bonus, hp, dist2);
            if utility > focus_utility {
                focus_utility = utility;
                focus = Some((enemy, cell));
                focus_is_building = category == Category::Building as i64;
                focus_hp = hp;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    // Focus fire: reissue only on target change or slow refresh, so
    // units are not re-pathed every visit.
    let mut acted = broke_off;
    // Focus only pays when it finishes a wounded shooter or burns a
    // building no defender is covering; otherwise attack-move's own
    // target acquisition trades better than chasing.
    let focus_worth = !focus_is_building && focus_hp < 60;
    if let Some((target, target_cell)) = focus.filter(|_| focus_worth) {
        if target.0 != ld(&FOCUS) || frame - ld(&FOCUS_FRAME) >= 450 {
            let mut shooters = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
            let mut shooters_len = 0usize;
            for &unit in &healthy[..healthy_len] {
                let near = get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|cell| distance2(cell, target_cell) <= 18 * 18);
                if near {
                    shooters[shooters_len] = unit;
                    shooters_len += 1;
                }
            }
            if shooters_len >= 3 {
                if me()
                    .order(&Order::attack(&shooters[..shooters_len], target))
                    .is_ok()
                {
                    st(&FOCUS, target.0);
                    st(&FOCUS_FRAME, frame);
                    acted = true;
                }
            }
        } else {
            acted = true;
        }
    }
    acted
}

// ------------------------------------------------------- Playbook (M5e-1)

fn in_squad<const N: usize>(squad: &[AtomicI64; N], unit: Techno) -> bool {
    unit.0 != 0 && squad.iter().any(|h| ld(h) == unit.0)
}

fn squad_alive<const N: usize>(squad: &[AtomicI64; N]) -> i64 {
    squad
        .iter()
        .filter(|h| {
            ld(h) != 0
                && !Techno(ld(h)).is_none()
                && get(Techno(ld(h)), Prop::HealthPercent).unwrap_or(0) > 0
        })
        .count() as i64
}

/// Superweapon firing: query own granted supers (Ready prop),
/// pick a target by kind, launch through order kind 19.
/// Offensive supers go to the freshest enemy intel / far influence
/// peak, never within 30 cells of the own yard (Visible-derived
/// intel only). Iron Curtain covers the yard under threat.
/// Chronosphere is two-stage: sphere on the own yard/army cell,
/// warp to enemy intel on a later visit.
fn superweapon(yard_cell: Cell, frame: i64) {
    // Throttle the granted-supers scan to every 900 frames: run
    // every strategy visit it eats the ops budget playbook jobs
    // gate on and shifts amazon outcomes (seed1 spent 76820 ->
    // 57946 with an unthrottled scan, no launches involved).
    if frame - ld(&SW_CHECK_FRAME) < 900 || frame - ld(&SW_LAST_FRAME) < 900 {
        return;
    }
    st(&SW_CHECK_FRAME, frame);
    let side = ld(&SIDE).max(0) as usize;
    let intel = Cell(ld(&INTEL_CELL));
    let intel_fresh = ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) < 12000;
    let offensive = if intel_fresh {
        intel
    } else if ld(&ENEMY_PEAK_FAR_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_FAR_CELL))
    } else {
        Cell(0)
    };
    // Chrono stage 2 first: a pending warp outranks a fresh launch.
    if frame - ld(&SW_CHRONO_SINCE) < 2700 && offensive.0 != 0 {
        let warp = TypeRef(ld(&SW_TYPES[side][2]));
        if !warp.is_none()
            && me()
                .order(&Order::launch_super_weapon(warp, offensive))
                .is_ok()
        {
            st(&SW_CHRONO_SINCE, -100000);
            st(&SW_LAST_FRAME, frame);
            st(&SW_LAUNCHES, ld(&SW_LAUNCHES) + 1);
            Line::new()
                .text("ironmarshal: superweapon chrono warp to ")
                .num(i64::from(offensive.x()))
                .text(",")
                .num(i64::from(offensive.y()))
                .log();
            return;
        }
    }
    let mut find = Find::super_weapons().owned_by(me());
    let mut page = [NO_HANDLE; 16];
    let Ok((count, _)) = find.page(&mut page, 0) else {
        return;
    };
    for &raw in &page[..count] {
        let sw = Techno(raw);
        if get(sw, Prop::Ready).unwrap_or(0) == 0 {
            continue;
        }
        let ty_ref = TypeRef(get(sw, Prop::Type).unwrap_or(0));
        let slot = (0..2).find(|&i| ld(&SW_TYPES[side][i]) == ty_ref.0);
        let Some(slot) = slot else { continue };
        st(&SW_READY_SEEN, ld(&SW_READY_SEEN) + 1);
        // slot 1 of Soviet/Allied is the support super (iron
        // curtain / chronosphere); Yuri slot 1 is offensive.
        let support = slot == 1 && side != 2;
        let target = if support {
            if ld(&THREAT_NEAR) < 3 && side == 0 {
                continue; // iron curtain: hold until threatened
            }
            yard_cell
        } else {
            if offensive.0 == 0 || distance2(offensive, yard_cell) <= 900 {
                continue; // no safe offensive target yet
            }
            offensive
        };
        if me()
            .order(&Order::launch_super_weapon(ty_ref, target))
            .is_ok()
        {
            st(&SW_LAST_FRAME, frame);
            st(&SW_LAUNCHES, ld(&SW_LAUNCHES) + 1);
            if support && side == 1 {
                st(&SW_CHRONO_SINCE, frame);
            }
            Line::new()
                .text("ironmarshal: superweapon launch slot ")
                .num(slot as i64)
                .text(" charge ")
                .num(get(sw, Prop::ChargePercent).unwrap_or(-1))
                .text(" target ")
                .num(i64::from(target.x()))
                .text(",")
                .num(i64::from(target.y()))
                .log();
            return;
        }
    }
}

/// Map span from public start waypoints (diameter), cached.
fn map_span() -> i64 {
    let cached = ld(&MAP_SPAN);
    if cached > 0 {
        return cached;
    }
    let mut cells = [0i64; 8];
    let mut n = 0usize;
    for i in 0..8 {
        if let Ok(cell) = get(Waypoint::number(i), Prop::Cell).map(Cell) {
            cells[n] = cell.0;
            n += 1;
        }
    }
    let mut span = 0i64;
    for i in 0..n {
        for j in i + 1..n {
            span = span.max(isqrt(distance2(Cell(cells[i]), Cell(cells[j]))));
        }
    }
    if span <= 0 {
        span = 120;
    }
    st(&MAP_SPAN, span);
    span
}

fn sectors_now(army: i64) -> i64 {
    let sectors = decision::sector_count(map_span(), army, count_standing(REFINERY));
    st(&MF_SECTORS, sectors);
    sectors
}

/// Simultaneous offensive lines: main wave (recent), harass, dual
/// flank, air strike. Updates the peak counter for bench evidence.
fn active_fronts(frame: i64) -> i64 {
    let mut fronts = 0i64;
    if ld(&WAVES) > 0 && frame - ld(&WAVE_FRAME) < 2700 {
        fronts += 1;
    }
    if ld(&HARASS_START) > 0 {
        fronts += 1;
    }
    if ld(&DUAL_START) > 0 {
        fronts += 1;
    }
    if ld(&AIR_SINCE) > 0 {
        fronts += 1;
    }
    if fronts > ld(&MF_PEAK) {
        st(&MF_PEAK, fronts);
    }
    fronts
}

fn front_slot_open(frame: i64, army: i64) -> bool {
    st(&MF_EVALS, ld(&MF_EVALS) + 1);
    active_fronts(frame) < decision::front_cap(army, sectors_now(army))
}

fn playbook(yard_cell: Cell, frame: i64, current: Mode) {
    if !tier().playbook {
        return;
    }
    let _ = active_fronts(frame);
    // Ops throttle: playbook groups rotate over three strategy
    // visits (90 frames); every squad exit/trigger check still
    // runs at least that often, and no visit pays for all eight
    // playbook scans at once.
    match (frame / 30) % 3 {
        0 => {
            if HARASS_ON {
                harass(yard_cell, frame, current);
            }
            if AIR_ON {
                air_strike(yard_cell, frame, current);
            }
        }
        1 => {
            if AMBUSH_ON {
                ambush(yard_cell, frame, current);
            }
            if DUAL_ON {
                dual_exit_check(yard_cell, frame);
            }
            if WEIJIU_ON {
                weijiu(yard_cell, frame, current);
            }
        }
        _ => {
            if HERO_ON {
                hero(yard_cell, frame, current);
            }
            if KITE_ON {
                kite(yard_cell, frame, current);
            }
            if LURE_ON {
                lure(yard_cell, frame, current);
            }
        }
    }
}

/// M5e-2 defensive ambush: a squad waits on the flank of the enemy
/// approach (IM peak cell), triggers when the enemy enters range.
/// Defend-period play; never splits an attack wave.
fn ambush(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&AMBUSH_START) > 0 {
        let alive = squad_alive(&AMBUSH);
        let cell = Cell(ld(&AMBUSH_CELL));
        let peak = Cell(ld(&ENEMY_PEAK_CELL));
        let enemy_near_squad =
            ld(&ENEMY_PEAK_CELL) != 0 && ld(&ENEMY_POWER_NEAR) > 0 && distance2(peak, cell) <= 144;
        let bypassed = ld(&ENEMY_POWER_NEAR) > 0
            && distance2(peak, yard_cell) <= 225
            && distance2(peak, cell) > 225;
        let triggered = enemy_near_squad
            || AMBUSH
                .iter()
                .any(|h| ld(h) != 0 && get(Techno(ld(h)), Prop::NearbyEnemyCount).unwrap_or(0) > 0);
        if triggered && !bypassed {
            let mut squad = [Techno(NO_HANDLE); 12];
            let mut n = 0usize;
            for h in AMBUSH.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let target = if ld(&ENEMY_PEAK_CELL) != 0 {
                    peak
                } else {
                    cell
                };
                let _ = me().order(&Order::attack_move(&squad[..n], target));
            }
            st(&AMBUSH_START, 0);
            st(&AMBUSH_UNTIL, frame + decision::AMBUSH_COOLDOWN);
            st(&AMBUSH_TRIGGERS, ld(&AMBUSH_TRIGGERS) + 1);
            Line::new()
                .text("ironmarshal: ambush trigger alive ")
                .num(alive)
                .text(" triggers ")
                .num(ld(&AMBUSH_TRIGGERS))
                .log();
            return;
        }
        if current == Mode::Attack
            || decision::ambush_should_exit(
                frame - ld(&AMBUSH_SINCE),
                ld(&AMBUSH_START),
                alive,
                bypassed,
            )
        {
            let mut squad = [Techno(NO_HANDLE); 12];
            let mut n = 0usize;
            for h in AMBUSH.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let _ = me().order(&Order::move_to(&squad[..n], yard_cell));
            }
            st(&AMBUSH_START, 0);
            st(&AMBUSH_UNTIL, frame + decision::AMBUSH_COOLDOWN);
            st(&AMBUSH_EXITS, ld(&AMBUSH_EXITS) + 1);
            Line::new()
                .text("ironmarshal: ambush exit alive ")
                .num(alive)
                .text(" bypassed ")
                .num(i64::from(bypassed))
                .text(" exits ")
                .num(ld(&AMBUSH_EXITS))
                .log();
        }
        return;
    }
    // Start gate: enemy approaching (visible power near, peak known)
    // but not yet a full defend emergency handled by micro alone.
    if current == Mode::Attack
        || frame < ld(&AMBUSH_UNTIL)
        || ld(&AMBUSH_COUNT) >= decision::AMBUSH_MAX_PER_MATCH
        || ld(&ENEMY_PEAK_CELL) == 0
        || ld(&ENEMY_POWER_NEAR) <= 0
    {
        return;
    }
    let army = army_size();
    let occupied = harass_alive() + squad_alive(&ESCORT) + i64::from(ld(&LURE_UNIT) != 0);
    let squad_size = (army * 30 / 100).min(decision::AMBUSH_MAX_UNITS);
    let squad_power = decision::unit_power(900, 100, 100) * squad_size;
    if !decision::ambush_eligible(
        army,
        squad_size,
        occupied,
        0,
        squad_power,
        ld(&ENEMY_POWER_NEAR),
    ) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect(VEHICLE, &mut units, 0);
    let mut squad = [Techno(NO_HANDLE); 12];
    let mut n = 0usize;
    for &unit in &units[..len] {
        if n >= squad_size as usize {
            break;
        }
        if !in_squad(&HARASS, unit) {
            squad[n] = unit;
            n += 1;
        }
    }
    if (n as i64) < squad_size {
        return;
    }
    // Ambush cell: two thirds from yard to enemy peak, offset flank.
    let peak = Cell(ld(&ENEMY_PEAK_CELL));
    let ax = (i64::from(yard_cell.x()) * 1 + i64::from(peak.x()) * 2) / 3;
    let ay = (i64::from(yard_cell.y()) * 1 + i64::from(peak.y()) * 2) / 3;
    let cell = Cell::at((ax + 4).clamp(1, 250) as u16, (ay - 4).clamp(1, 250) as u16);
    if me().order(&Order::move_to(&squad[..n], cell)).is_ok() {
        for (i, h) in AMBUSH.iter().enumerate() {
            st(h, if i < n { squad[i].0 } else { 0 });
        }
        st(&AMBUSH_START, squad_size);
        st(&AMBUSH_SINCE, frame);
        st(&AMBUSH_CELL, cell.0);
        st(&AMBUSH_COUNT, ld(&AMBUSH_COUNT) + 1);
        Line::new()
            .text("ironmarshal: ambush start count ")
            .num(ld(&AMBUSH_COUNT))
            .text(" units ")
            .num(squad_size)
            .text(" enemy_power ")
            .num(ld(&ENEMY_POWER_NEAR))
            .log();
    }
}

/// M5e-2 dual-route flank exit check (launch is in attack_wave).
fn dual_exit_check(yard_cell: Cell, frame: i64) {
    if ld(&DUAL_START) <= 0 {
        return;
    }
    let alive = squad_alive(&DUAL);
    let flank_power = decision::unit_power(900, 100, 100) * alive;
    // Enemy power near flank approximated by intel influence when the
    // flank target is the intel cell.
    let enemy_near = decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME));
    if decision::dual_should_exit(
        frame - ld(&DUAL_SINCE),
        ld(&DUAL_START),
        alive,
        flank_power,
        enemy_near,
    ) {
        let mut squad = [Techno(NO_HANDLE); 16];
        let mut n = 0usize;
        for h in DUAL.iter() {
            if ld(h) != 0 {
                squad[n] = Techno(ld(h));
                n += 1;
                st(h, 0);
            }
        }
        if n > 0 {
            // Intact flank converges on the main target (second
            // prong closes); mauled flank retreats home.
            if alive * 2 > ld(&DUAL_START) && ld(&DUAL_MAIN_CELL) != 0 {
                let _ = me().order(&Order::attack_move(&squad[..n], Cell(ld(&DUAL_MAIN_CELL))));
            } else {
                let _ = me().order(&Order::move_to(&squad[..n], yard_cell));
            }
        }
        st(&DUAL_START, 0);
        st(&DUAL_UNTIL, frame + decision::DUAL_COOLDOWN);
        st(&DUAL_EXITS, ld(&DUAL_EXITS) + 1);
        Line::new()
            .text("ironmarshal: dual exit alive ")
            .num(alive)
            .text(" exits ")
            .num(ld(&DUAL_EXITS))
            .log();
    }
}

/// M5e-2 besiege-to-rescue: while a wave is out and the base is
/// pressed, keep the wave on the enemy base when exchange utility
/// beats recall by 1.3x and the yard is not at risk. Active state
/// makes defend() order only near-yard units (reserve), so the wave
/// is not recalled.
fn weijiu(yard_cell: Cell, frame: i64, current: Mode) {
    let yard = owned(me(), ty(YARD));
    let yard_hp = get(yard, Prop::HealthPercent).unwrap_or(100);
    if ld(&WEIJIU_SINCE) > 0 {
        let threat_cleared = ld(&ENEMY_POWER_NEAR) <= 0;
        if decision::weijiu_should_exit(frame - ld(&WEIJIU_SINCE), yard_hp, threat_cleared) {
            if threat_cleared && yard_hp >= 40 {
                st(&WEIJIU_SUCCESS, ld(&WEIJIU_SUCCESS) + 1);
            }
            st(&WEIJIU_SINCE, 0);
            st(&WEIJIU_UNTIL, frame + decision::WEIJIU_COOLDOWN);
            st(&WEIJIU_EXITS, ld(&WEIJIU_EXITS) + 1);
            Line::new()
                .text("ironmarshal: weijiu exit success ")
                .num(ld(&WEIJIU_SUCCESS))
                .text(" exits ")
                .num(ld(&WEIJIU_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&WEIJIU_UNTIL)
        || ld(&WEIJIU_COUNT) >= decision::WEIJIU_MAX_PER_MATCH
        || frame - ld(&WAVE_FRAME) > 2700
        || ld(&WAVES) == 0
    {
        return;
    }
    // Wave units far from yard = exchange force; near units = reserve.
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut units);
    let mut far = 0i64;
    for &unit in &units[..len] {
        if get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) > 900)
        {
            far += 1;
        }
    }
    if far < 8 {
        return;
    }
    let exchange = decision::unit_power(900, 100, 100) * far;
    let defend_benefit = ld(&ENEMY_POWER_NEAR).max(1);
    let mcv_at_risk = yard_hp < 60 || ld(&ENEMY_POWER_NEAR) > exchange;
    if !decision::weijiu_eligible(
        exchange,
        defend_benefit,
        mcv_at_risk,
        frame - ld(&INTEL_FRAME),
    ) {
        return;
    }
    st(&WEIJIU_SINCE, frame);
    st(&WEIJIU_COUNT, ld(&WEIJIU_COUNT) + 1);
    Line::new()
        .text("ironmarshal: weijiu start count ")
        .num(ld(&WEIJIU_COUNT))
        .text(" far ")
        .num(far)
        .text(" enemy_power ")
        .num(ld(&ENEMY_POWER_NEAR))
        .log();
}

fn harass_alive() -> i64 {
    HARASS
        .iter()
        .filter(|h| {
            ld(h) != 0
                && !Techno(ld(h)).is_none()
                && get(Techno(ld(h)), Prop::HealthPercent).unwrap_or(0) > 0
        })
        .count() as i64
}

fn harass(yard_cell: Cell, frame: i64, current: Mode) {
    let active = ld(&HARASS_START) > 0;
    if active {
        let alive = harass_alive();
        // Visible guard strength near the intel cell.
        let target = Cell(ld(&INTEL_CELL));
        let mut guard = 0i64;
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
        let mut page = [NO_HANDLE; 32];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                let unit = Techno(raw);
                let cat = get(unit, Prop::Category).unwrap_or(-1);
                if (cat == Category::Vehicle as i64 || cat == Category::Infantry as i64)
                    && get(unit, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, target) <= 144)
                {
                    guard += 1;
                }
            }
        }
        let near_target = HARASS.iter().any(|h| {
            ld(h) != 0
                && get(Techno(ld(h)), Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, target) <= 400)
        });
        let effective_guard = if near_target || frame - ld(&HARASS_SINCE) > 300 {
            guard
        } else {
            0
        };
        if (current == Mode::Defend && ld(&THREAT_NEAR) >= 12)
            || decision::harass_should_exit(
                frame - ld(&HARASS_SINCE),
                ld(&HARASS_START),
                alive,
                effective_guard,
            )
        {
            let mut squad = [Techno(NO_HANDLE); 6];
            let mut n = 0usize;
            for h in HARASS.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let _ = me().order(&Order::move_to(&squad[..n], yard_cell));
            }
            st(&HARASS_START, 0);
            st(&HARASS_UNTIL, frame + decision::HARASS_COOLDOWN);
            st(&HARASS_EXITS, ld(&HARASS_EXITS) + 1);
            Line::new()
                .text("ironmarshal: harass exit alive ")
                .num(alive)
                .text(" guard ")
                .num(guard)
                .text(" exits ")
                .num(ld(&HARASS_EXITS))
                .log();
        }
        return;
    }
    if current == Mode::Defend
        || (frame - ld(&WAVE_FRAME) > 2700 && ld(&DUAL_START) <= 0 && ld(&AIR_SINCE) <= 0)
        || frame < ld(&HARASS_UNTIL)
        || ld(&HARASS_COUNT) >= decision::HARASS_MAX_PER_MATCH
        || ld(&INTEL_CELL) == 0
    {
        return;
    }
    let army = army_size();
    let squad_size = (army / 5).min(decision::HARASS_MAX_UNITS);
    // Expected values in credits: harvester ~1400 + mining pause;
    // squad loss priced at main-vehicle cost with guard discount.
    let kill_value = ld(&INTEL_HARVESTERS).max(2) * 1800;
    let loss_value = squad_size * 900 / 2;
    if !decision::harass_eligible(
        tier(),
        army,
        squad_size,
        frame - ld(&INTEL_FRAME),
        ld(&INTEL_HARVESTERS),
        ld(&INTEL_REFINERY) != 0,
        kill_value,
        loss_value,
    ) {
        return;
    }
    if !front_slot_open(frame, army)
        || !decision::occupation_ok(
            army,
            squad_alive(&DUAL) + squad_alive(&AMBUSH) + squad_alive(&ESCORT),
            squad_size,
            tier().reserve_percent,
        )
    {
        return;
    }
    if IM_HARASS_ON {
        let squad_power = decision::unit_power(900, 100, 100) * squad_size;
        let influence = decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME));
        if !tier().harass_im_ok(squad_power, influence) {
            return;
        }
    }
    let mut army_units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect(VEHICLE, &mut army_units, 0);
    // Pick the vehicles nearest the yard (reserve side), never the
    // wave front: stealing deathball units was a hidden cost of the
    // old first-collected pick.
    let mut picked = [Techno(NO_HANDLE); 6];
    let mut picked_len = 0usize;
    let mut used = [false; vera20k_sdk::ORDER_UNITS];
    while (picked_len as i64) < squad_size {
        let mut best: Option<usize> = None;
        let mut best_d = i64::MAX;
        for i in 0..len {
            if used[i]
                || in_squad(&DUAL, army_units[i])
                || in_squad(&AMBUSH, army_units[i])
                || is_hero_squad(army_units[i])
            {
                continue;
            }
            let d = get(army_units[i], Prop::Cell)
                .map(Cell)
                .map(|c| distance2(c, yard_cell))
                .unwrap_or(i64::MAX);
            if d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
        let Some(i) = best else { break };
        used[i] = true;
        picked[picked_len] = army_units[i];
        picked_len += 1;
    }
    if (picked_len as i64) < squad_size {
        return;
    }
    let n = squad_size as usize;
    for (i, h) in HARASS.iter().enumerate() {
        st(h, if i < n { picked[i].0 } else { 0 });
    }
    let target = Cell(ld(&INTEL_CELL));
    if me()
        .order(&Order::attack_move(&picked[..n], target))
        .is_ok()
    {
        st(&HARASS_START, squad_size);
        st(&HARASS_SINCE, frame);
        st(&HARASS_COUNT, ld(&HARASS_COUNT) + 1);
        Line::new()
            .text("ironmarshal: harass start count ")
            .num(ld(&HARASS_COUNT))
            .text(" units ")
            .num(squad_size)
            .text(" target ")
            .num(i64::from(target.x()))
            .text(",")
            .num(i64::from(target.y()))
            .text(" sector ")
            .num(decision::sector_of(
                i64::from(target.x()) - i64::from(yard_cell.x()),
                i64::from(target.y()) - i64::from(yard_cell.y()),
                ld(&MF_SECTORS),
            ))
            .text(" fronts ")
            .num(active_fronts(frame))
            .log();
    } else {
        for h in HARASS.iter() {
            st(h, 0);
        }
    }
}

fn air_strike(yard_cell: Cell, frame: i64, current: Mode) {
    let fast_air = SIDES[ld(&SIDE).max(0) as usize].fast_air;
    let mut wing = [Techno(NO_HANDLE); 8];
    let len = collect(AIRCRAFT, &mut wing, 0);
    if len == 0 {
        return;
    }
    let active = ld(&AIR_SINCE) > 0;
    if active {
        // Slow air (Kirov) carries unlimited bombs: Ammo reads 0
        // forever (v1 probe ammo_max 0 with 8 Kirovs standing),
        // which would abort every sortie on the first check.
        let ammo: i64 = if fast_air {
            wing[..len]
                .iter()
                .map(|u| get(*u, Prop::Ammo).unwrap_or(0))
                .sum()
        } else {
            1
        };
        let hp: i64 = wing[..len]
            .iter()
            .map(|u| get(*u, Prop::HealthPercent).unwrap_or(0))
            .sum();
        let start_hp = ld(&AIR_START_HP).max(1);
        let hp_loss = (start_hp - hp).max(0) * 100 / start_hp;
        let target_alive = ld(&AIR_TARGET) == 0
            || get(Techno(ld(&AIR_TARGET)), Prop::HealthPercent).unwrap_or(0) > 0;
        // Slow air needs a longer sortie window to reach the
        // target at all; fast air keeps hit-and-run 900.
        let sortie_limit = if fast_air { 900 } else { 2700 };
        if frame - ld(&AIR_SINCE) >= sortie_limit
            || decision::air_should_return(ammo, hp_loss, target_alive)
        {
            let _ = me().order(&Order::move_to(&wing[..len], yard_cell));
            st(&AIR_SINCE, 0);
            st(&AIR_UNTIL, frame + decision::AIR_COOLDOWN);
            Line::new()
                .text("ironmarshal: air return wing ")
                .num(len as i64)
                .text(" hp_loss ")
                .num(hp_loss)
                .log();
        }
        return;
    }
    // Probe counters: which gate actually blocks the strike.
    let ammo_now: i64 = wing[..len]
        .iter()
        .map(|u| get(*u, Prop::Ammo).unwrap_or(0))
        .sum();
    if ammo_now > ld(&AIR_AMMO_MAX) {
        st(&AIR_AMMO_MAX, ammo_now);
    }
    if (len as i64) < 2 {
        st(&AIR_BLOCK_WING, ld(&AIR_BLOCK_WING) + 1);
        return;
    }
    // Air targets a refinery cell (static), so intel twice the
    // harass validity still points at a real building. Stale
    // intel falls back to the current wave target: striking the
    // same base the ground front pins is the combined-arms
    // timing, and it keeps the launch from waiting on a fresh
    // harvester sighting that may not come inside the window.
    let intel_ok =
        ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2;
    let wave_ok = ld(&WAVE_TARGET_CELL) != 0 && frame - ld(&WAVE_FRAME) <= 2700;
    if !intel_ok && !wave_ok {
        st(&AIR_BLOCK_INTEL, ld(&AIR_BLOCK_INTEL) + 1);
        return;
    }
    if current == Mode::Defend
        || frame < ld(&AIR_UNTIL)
        || ld(&AIR_COUNT) >= decision::AIR_MAX_PER_MATCH
        // Slow air (Kirov) only as a simultaneous line while the
        // ground front pins the enemy AA -- alone it is a donation.
        || (!fast_air
            && frame - ld(&WAVE_FRAME) > 2700
            && ld(&DUAL_START) <= 0
            && ld(&HARASS_START) <= 0)
    {
        st(&AIR_BLOCK_OTHER, ld(&AIR_BLOCK_OTHER) + 1);
        return;
    }
    if !front_slot_open(frame, army_size()) {
        st(&AIR_BLOCK_FRONT, ld(&AIR_BLOCK_FRONT) + 1);
        return;
    }
    // Only launch with ammo aboard (reloaded at the airfield).
    let ammo = ammo_now;
    if fast_air && ammo <= 0 {
        st(&AIR_BLOCK_AMMO, ld(&AIR_BLOCK_AMMO) + 1);
        return;
    }
    let wing_cost = len as i64 * 1200;
    let target_value = ld(&INTEL_HARVESTERS).max(1) * 1400 + 1000;
    if !decision::air_eligible(
        len as i64,
        (frame - ld(&INTEL_FRAME)).min(decision::INTEL_VALID_FRAMES),
        target_value,
        wing_cost,
        10,
    ) {
        return;
    }
    let target = if intel_ok {
        Cell(ld(&INTEL_CELL))
    } else {
        Cell(ld(&WAVE_TARGET_CELL))
    };
    if me()
        .order(&Order::attack_move(&wing[..len], target))
        .is_ok()
    {
        st(&AIR_SINCE, frame);
        st(&AIR_COUNT, ld(&AIR_COUNT) + 1);
        st(&AIR_TARGET, 0);
        st(
            &AIR_START_HP,
            wing[..len]
                .iter()
                .map(|u| get(*u, Prop::HealthPercent).unwrap_or(100))
                .sum(),
        );
        Line::new()
            .text("ironmarshal: air strike count ")
            .num(ld(&AIR_COUNT))
            .text(" wing ")
            .num(len as i64)
            .text(" sector ")
            .num(decision::sector_of(
                i64::from(target.x()) - i64::from(yard_cell.x()),
                i64::from(target.y()) - i64::from(yard_cell.y()),
                ld(&MF_SECTORS),
            ))
            .text(" fronts ")
            .num(active_fronts(frame))
            .log();
    }
}

/// Crisis destination: seen ore 35+ cells from the yard and 45+
/// from the enemy peak, scored by peak distance first (safety),
/// then yard distance (head start), capped so the MCV does not
/// cross the whole map. The old nearest-ore pick landed 20 cells
/// out, still inside the Kirov group's next leg.
fn crisis_dest(yard_cell: Cell, peak: Cell) -> Option<(Cell, bool)> {
    // Team-play: relocate toward the ally building cluster when
    // one is visible -- the ally's standing defense covers the
    // rebuild, and the team keeps a contiguous front instead of
    // four isolated yards picked off one by one.
    let ally_anchor = {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        // Densest ally building as anchor (centroid of three
        // separate bases is empty ground between them).
        let mut cells = [0i64; 96];
        let mut n = 0usize;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if n < cells.len() {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        cells[n] = cell.0;
                        n += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if n >= 4 {
            let mut best = cells[0];
            let mut best_n = 0i64;
            for i in 0..n {
                let near = cells[..n]
                    .iter()
                    .filter(|&&c| distance2(Cell(cells[i]), Cell(c)) <= 625)
                    .count() as i64;
                if near > best_n {
                    best_n = near;
                    best = cells[i];
                }
            }
            Some(Cell(best))
        } else {
            None
        }
    };
    let mut find = Find::cells()
        .near(yard_cell, 80 * 256)
        .seen_by(me())
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    // Collect the sampled ore cells first so each candidate can
    // be scored by local ore density (pure arithmetic on the
    // already-fetched sample, no extra host calls): a lone ore
    // cell at maximum peak distance used to beat a rich field
    // slightly closer in, and the rebuilt base starved.
    let mut ore_cells = [0i64; 128];
    let mut ore_n = 0usize;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            if ore_n < ore_cells.len() {
                ore_cells[ore_n] = raw;
                ore_n += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    // Two-pass scoring (ops throttle): ore density is a wasm-
    // fuel loop over the whole sample, so it is only computed
    // for the eight best base-score candidates, not all 128
    // (full-sample density spiked ops_max to 484946 on Death7).
    let mut top = [(i64::MIN, 0i64, false); 8];
    {
        for &raw in &ore_cells[..ore_n] {
            let cell = Cell(raw);
            let dest = Cell::at(
                (i64::from(cell.x()) + 5).clamp(2, 249) as u16,
                (i64::from(cell.y()) + 5).clamp(2, 249) as u16,
            );
            let yard_d2 = distance2(dest, yard_cell);
            if yard_d2 < 1225 || yard_d2 > 3600 {
                continue;
            }
            let peak_d2 = if peak.0 != 0 {
                distance2(dest, peak)
            } else {
                10000
            };
            if peak_d2 < 2025 {
                continue;
            }
            let ally_bonus = match ally_anchor {
                Some(anchor) => {
                    let ad2 = distance2(dest, anchor);
                    if (225..=2025).contains(&ad2) {
                        9000
                    } else if ad2 <= 3600 {
                        2000
                    } else {
                        0
                    }
                }
                None => 0,
            };
            let score = peak_d2.min(6400) * 2 + yard_d2 + ally_bonus;
            if score > top[7].0 {
                top[7] = (score, dest.0, ally_bonus > 0);
                let mut i = 7;
                while i > 0 && top[i].0 > top[i - 1].0 {
                    top.swap(i, i - 1);
                    i -= 1;
                }
            }
        }
    }
    let mut best: Option<(Cell, bool)> = None;
    let mut best_score = i64::MIN;
    for &(base, dest_raw, ally) in &top {
        if base == i64::MIN {
            continue;
        }
        let dest = Cell(dest_raw);
        let mut density = 0i64;
        for &c in &ore_cells[..ore_n] {
            if distance2(dest, Cell(c)) <= 144 {
                density += 1;
                if density >= 20 {
                    break;
                }
            }
        }
        let score = base + density.min(20) * 30;
        if score > best_score {
            best_score = score;
            best = Some((dest, ally));
        }
    }
    best
}

/// Standing count of a slot within 25 cells of a cell (post-move
/// rebuild checks: old-site buildings must not satisfy the new
/// site's power/refinery/AA needs).
fn count_near(slot: usize, cell: Cell) -> i64 {
    let mut found = [Techno(NO_HANDLE); 16];
    let n = collect(slot, &mut found, 0);
    found[..n]
        .iter()
        .filter(|&&b| {
            get(b, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, cell) <= 625)
        })
        .count() as i64
}

/// M5d crisis evaluation: influence-map threat vs local defense.
/// Returns true when relocation was ordered (strategy stops here).
fn crisis(yard_cell: Cell, frame: i64, army: i64) -> bool {
    if ld(&RELOCATE_CELL) != 0 {
        // Already relocating (two-phase pack delay): do not
        // re-trigger, reset the destination, or scatter again.
        return true;
    }
    st(&CRISIS_EVALS, ld(&CRISIS_EVALS) + 1);
    // Engine bottleneck read (read-only named props; -1 = absent).
    if let Ok(prop) = Prop::named("IronMarshalContested") {
        st(&BOTTLENECK_CONTESTED, get(me(), prop).unwrap_or(-1));
    }
    if let Ok(prop) = Prop::named("IronMarshalBottleneckWait") {
        st(&BOTTLENECK_WAIT, get(me(), prop).unwrap_or(0));
    }
    // Early warning rings: ground power within 45 cells, air power
    // within 70. The near rings (30/45) fired too late for the MCV
    // to pack, travel 20+ cells and redeploy before the group
    // arrived (seed13 air crisis: triggered, deployed, still wiped).
    let enemy_power = ld(&ENEMY_POWER_FAR).max(ld(&ENEMY_POWER_NEAR));
    let air_power = ld(&ENEMY_AIR_POWER_FAR).max(ld(&ENEMY_AIR_POWER_NEAR));
    let air_near = ld(&ENEMY_AIR_FAR).max(ld(&ENEMY_AIR_NEAR));
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis eval frame ")
            .num(frame)
            .text(" enemy_power ")
            .num(enemy_power)
            .text(" contested ")
            .num(ld(&BOTTLENECK_CONTESTED))
            .text(" wait ")
            .num(ld(&BOTTLENECK_WAIT))
            .text(" air_power ")
            .num(air_power)
            .text(" air_near ")
            .num(air_near)
            .text(" relocations ")
            .num(ld(&RELOCATIONS))
            .log();
    }
    if enemy_power < 32 && air_power < 32 {
        return false;
    }
    if air_power >= 32 {
        st(&CRISIS_AIR_EVALS, ld(&CRISIS_AIR_EVALS) + 1);
    }
    if enemy_power >= 32 {
        st(&CRISIS_GROUND_EVALS, ld(&CRISIS_GROUND_EVALS) + 1);
    }
    // Own defense: army power near yard + standing defenses.
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut units);
    let mut defense_power = count_standing(DEFENSE) * 8;
    let mut reserve_dist = 0i64;
    for &unit in &units[..len] {
        if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
            let d2 = distance2(cell, yard_cell);
            if d2 <= 900 {
                // Cost-based like the enemy scan: the old flat
                // 9/unit counted 11 conscripts as a tank company
                // (1v3 hard: defense read 153 vs enemy 34 at frame
                // 9015, then collapsed to 27 by the 10606 trigger).
                let unit_type = get(unit, Prop::Type).unwrap_or(0);
                // -1 type refs are invalid calls that stop the bot
                // (seed13 stop_tick 31291); guard before deref.
                let cost = if unit_type > 0 {
                    get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                } else {
                    700
                };
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                defense_power += decision::unit_power(cost, hp, 100);
            } else {
                reserve_dist = reserve_dist.max(isqrt(d2));
            }
        }
    }
    let peak = if ld(&ENEMY_PEAK_FAR_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_FAR_CELL))
    } else {
        Cell(ld(&ENEMY_PEAK_CELL))
    };
    let enemy_dist = if peak.0 != 0 {
        isqrt(distance2(peak, yard_cell))
    } else {
        20
    };
    let enemy_eta = decision::eta_frames(enemy_dist, 100);
    let reserve_eta = decision::eta_frames(reserve_dist, 100) + ld(&BOTTLENECK_WAIT).max(0) * 15;
    // Destination scoring is deferred until the verdict below
    // actually orders a relocation (ops throttle, destination-
    // ops round): crisis_dest costs eight find pages and used
    // to run on every crisis eval with enemy power >= 32, most
    // of which end in "hold". The verdict only needs to know a
    // destination can exist; the opposite-peak fallback makes
    // one exist whenever the peak is known, and when it is not
    // the deferred scan still runs before packing. Outcome is
    // unchanged, the scan just stops being paid per eval.
    let yard_hp = {
        let yard = owned(me(), ty(YARD));
        get(yard, Prop::HealthPercent).unwrap_or(100)
    };
    let expected_loss = 30 + count_standing(REFINERY) * 20 + count_standing(WAR_FACTORY) * 20;
    // Combined-arms crisis: tanks cannot shoot Kirovs. Against an
    // air group the relevant defense is AA vehicles + defense
    // structures only; if that cannot hold, relocate early with the
    // AA arm as escort instead of watching the yard burn.
    // AA arm near the yard only: AA riding with a distant wave
    // does not defend the yard against Kirovs.
    let mut aa_near = 0i64;
    for &unit in &units[..len] {
        let unit_type = get(unit, Prop::Type).unwrap_or(0);
        if (unit_type == ty(ANTI_AIR).0 || unit_type == ty(INFANTRY2).0)
            && get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, yard_cell) <= 900)
        {
            aa_near += if unit_type == ty(ANTI_AIR).0 { 6 } else { 2 };
        }
    }
    let aa_defense = aa_near + count_standing(AA_DEFENSE) * 10 + count_standing(DEFENSE) * 4;
    let air_crisis =
        decision::air_crisis_relocate(air_near, air_power, aa_defense, frame, ld(&RELOCATIONS));
    // Army home and overwhelmed, either enemy on the yard (peak
    // within 25, yard taking fire) or two-plus enemy houses
    // converging within 55: recall cannot save the yard, so pack
    // while the escort is intact and the repack cell is still
    // clear (1v3 hard: baseline trigger at 10606 with defense
    // already 27 and enemy on the footprint, MCV never unlimboed).
    // One staging army farther out must not trigger this
    // (bot-hardening2 ablation above).
    let overwhelmed_home = reserve_dist <= 35
        && ((enemy_dist <= 25 && yard_hp < 90)
            || (ld(&ENEMY_HOUSES_NEAR) >= 2 && enemy_dist <= 55));
    let doomed = decision::doomed_yard_relocate(
        enemy_power,
        defense_power,
        yard_hp,
        enemy_dist,
        frame,
        ld(&RELOCATIONS),
    );
    let relocate = air_crisis
        || doomed
        || decision::crisis_relocate(
            enemy_power,
            defense_power,
            enemy_eta,
            reserve_eta,
            expected_loss,
            30,
            true,
            frame,
            ld(&RELOCATIONS),
            overwhelmed_home,
            ld(&ENEMY_HOUSES_NEAR) >= 3 && enemy_dist <= 25,
        );
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis eval enemy_power ")
            .num(enemy_power)
            .text(" defense ")
            .num(defense_power)
            .text(" yard_hp ")
            .num(yard_hp)
            .text(" contested ")
            .num(ld(&BOTTLENECK_CONTESTED))
            .text(" wait ")
            .num(ld(&BOTTLENECK_WAIT))
            .text(" sectors ")
            .num(decision::sector_count(120, army, count_standing(REFINERY)))
            .log();
    }
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis verdict relocate ")
            .num(i64::from(relocate))
            .text(" air_crisis ")
            .num(i64::from(air_crisis))
            .text(" doomed ")
            .num(i64::from(doomed))
            .text(" defense ")
            .num(defense_power)
            .text(" yard_hp ")
            .num(yard_hp)
            .text(" aa_defense ")
            .num(aa_defense)
            .text(" dest ")
            .num(i64::from(peak.0 != 0))
            .text(" air_evals ")
            .num(ld(&CRISIS_AIR_EVALS))
            .text(" ground_evals ")
            .num(ld(&CRISIS_GROUND_EVALS))
            .text(" enemy_dist ")
            .num(enemy_dist)
            .text(" reserve_dist ")
            .num(reserve_dist)
            .text(" enemy_houses ")
            .num(ld(&ENEMY_HOUSES_NEAR))
            .log();
    }
    // Relocation-quality cooldown: a second pack-up within 9000
    // frames of arriving at the new site churns the economy
    // before it recovers (4v4 Death1: every seat re-relocated
    // 4500-6000 frames after the first, cap exhausted by ~20k).
    // A truly doomed yard (doomed gate / yard under half HP)
    // still escapes immediately.
    if ld(&RELOCATIONS) >= 1
        && frame - ld(&RELOCATE_ARRIVED_FRAME) < 9000
        && !doomed
        && yard_hp >= 50
    {
        return false;
    }
    if !relocate || ld(&RELOCATIONS) >= 2 {
        return false;
    }
    // Safe destination: seen ore away from the enemy peak,
    // scored by safety, ally cover and ore density; fall back
    // to a cell opposite the peak so an air crisis still packs.
    let dest = crisis_dest(yard_cell, peak).or_else(|| {
        if peak.0 == 0 {
            return None;
        }
        let dx = i64::from(yard_cell.x()) - i64::from(peak.x());
        let dy = i64::from(yard_cell.y()) - i64::from(peak.y());
        let len = isqrt(dx * dx + dy * dy).max(1);
        Some((
            Cell::at(
                (i64::from(yard_cell.x()) + dx * 40 / len).clamp(2, 249) as u16,
                (i64::from(yard_cell.y()) + dy * 40 / len).clamp(2, 249) as u16,
            ),
            false,
        ))
    });
    if dest.is_none() {
        st(&CRISIS_DEST_NONE, ld(&CRISIS_DEST_NONE) + 1);
        return false;
    }
    let (dest, ally_dest) = dest.unwrap();
    if ally_dest {
        st(&ALLY_RELOC, ld(&ALLY_RELOC) + 1);
    }
    // Sell stop-loss: economy/production buildings around the doomed
    // yard are sold for rebuild funds (and so their standing counts
    // stop satisfying the build order at the new site); AA/defense
    // structures stay to cover the MCV's exit. Then pack the yard.
    // Ground crisis keeps its buildings: they absorb fire and keep
    // producing while the MCV leaves (1v3 expert: selling everything
    // removed the buffer and the house died 54 frames later). Only
    // an air group makes the old site unsalvageable on a timer.
    let mut sell_list = [Techno(NO_HANDLE); 24];
    let mut sell_len = 0usize;
    // Ground crisis keeps its buildings as the fire buffer
    // (selling the economy shell ablated bot-hardening2: defeated
    // 10825 vs 11882, MCV still never unlimboed).
    for slot in if air_crisis {
        [POWER, BARRACKS, REFINERY, WAR_FACTORY, RADAR, LAB, DEPOT].as_slice()
    } else {
        [].as_slice()
    } {
        let slot = *slot;
        let mut found = [Techno(NO_HANDLE); 8];
        let n = collect(slot, &mut found, 0);
        for &building in &found[..n] {
            if sell_len < sell_list.len()
                && get(building, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 900)
            {
                sell_list[sell_len] = building;
                sell_len += 1;
            }
        }
    }
    if sell_len > 0 && me().order(&Order::sell(&sell_list[..sell_len])).is_ok() {
        st(&CRISIS_SOLD, ld(&CRISIS_SOLD) + sell_len as i64);
        Line::new()
            .text("ironmarshal: crisis stop-loss sold buildings ")
            .num(sell_len as i64)
            .text(" total ")
            .num(ld(&CRISIS_SOLD))
            .log();
    }
    // Two-phase pack: scatter the escort off the yard footprint
    // first, undeploy the yard 450 frames later (tick). Packing
    // with units standing on the repack cell (yard +1,+1) can
    // refuse the MCV unlimbo (refused unit stays in limbo and
    // the refund is paid instead).
    for (i, &unit) in units[..len].iter().enumerate() {
        let offsets = [(16i64, 0i64), (-16, 0), (0, 16), (0, -16)];
        let (dx, dy) = offsets[i % 4];
        let ring = Cell::at(
            (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
            (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
        );
        let _ = me().order(&Order::move_to(&[unit], ring));
    }
    st(&RELOCATE_CELL, dest.0);
    st(&RELOCATE_YARD_SOLD, 0);
    st(&RELOCATE_SINCE, frame);
    st(&RELOCATIONS, ld(&RELOCATIONS) + 1);
    // Escort re-forms on the MCV in relocate_move once it exists.
    Line::new()
        .text("ironmarshal: crisis relocate count ")
        .num(ld(&RELOCATIONS))
        .text(" enemy_power ")
        .num(enemy_power)
        .text(" air_power ")
        .num(air_power)
        .text(" defense ")
        .num(defense_power)
        .text(" aa_defense ")
        .num(aa_defense)
        .text(" dest ")
        .num(i64::from(dest.x()))
        .text(",")
        .num(i64::from(dest.y()))
        .log();
    true
}

/// Move the packed MCV to the relocation cell; true while travelling.
fn relocate_move() -> bool {
    let frame = i64::from(frame());
    let dest = Cell(ld(&RELOCATE_CELL));
    let mcv = owned(me(), ty(MCV));
    if mcv.is_none() {
        // MCV not out yet (pack-up in progress) or lost: wait for
        // the selling mission to convert, then deploy. The pack
        // order goes out 450 frames after the trigger and the
        // reverse buildup takes several hundred more.
        if frame - ld(&RELOCATE_SINCE) > 1800 {
            st(&RELOCATE_CELL, 0);
            Line::new()
                .text("ironmarshal: crisis mcv missing, relocation aborted yards ")
                .num(count_standing(YARD))
                .text(" mcvs ")
                .num(count_standing(MCV))
                .log();
            return false;
        }
        return true;
    }
    // Escort stays with the MCV (guard), reissued periodically; the
    // old whole-army attack-move to the destination left the MCV
    // alone on the road.
    if frame - ld(&RELOCATE_ESCORT_FRAME) >= 300 {
        st(&RELOCATE_ESCORT_FRAME, frame);
        let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
        let len = collect_army(&mut units);
        if len > 0 {
            // Pursuit intercept: enemies already on the MCV get an
            // attack-move onto its cell (AA arm included, so Kirovs
            // chasing the MCV fly into the escort); otherwise the
            // whole army guards the MCV and travels with it.
            if get(mcv, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
                if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                    let _ = me().order(&Order::attack_move(&units[..len], cell));
                }
            } else {
                // Escort leads to the destination instead of
                // guarding the MCV: guard clusters the whole army
                // on the MCV cell and blocks its exit (1v3: MCV
                // out at 47,97 hp100, never moved, died in place).
                let _ = me().order(&Order::attack_move(&units[..len], dest));
            }
        }
    }
    let arrived = get(mcv, Prop::Cell)
        .map(Cell)
        .is_ok_and(|cell| distance2(cell, dest) <= 36);
    if arrived || frame - ld(&RELOCATE_SINCE) > 4500 {
        st(&RELOCATE_CELL, 0);
        st(&RELOCATE_ARRIVED_FRAME, frame);
        st(&DEPLOY_TRIES, 0);
        Line::new()
            .text("ironmarshal: crisis mcv arrived, deploying")
            .log();
        return false;
    }
    let _ = me().order(&Order::move_to(&[mcv], dest));
    true
}

fn isqrt(value: i64) -> i64 {
    let mut root = 0i64;
    while (root + 1) * (root + 1) <= value {
        root += 1;
    }
    root
}

fn scout_target(army: &[Techno], own: Cell, frame: i64) -> Option<Cell> {
    let current = ld(&SCOUT_TARGET);
    if current != 0 {
        let cell = Cell(current);
        let reached = army.iter().any(|&unit| {
            get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|at| distance2(at, cell) <= ARRIVED * ARRIVED)
        });
        if !reached && frame - ld(&SCOUT_SINCE) < SCOUT_TIMEOUT {
            return Some(cell);
        }
    }
    let next = next_start(own)?;
    st(&SCOUT_TARGET, next.0);
    st(&SCOUT_SINCE, frame);
    Some(next)
}

/// Start positions are public map knowledge (waypoints 0..7).
fn next_start(own: Cell) -> Option<Cell> {
    for _ in 0..8 {
        let n = ld(&SCOUT) % 8;
        st(&SCOUT, n + 1);
        let Ok(cell) = get(Waypoint::number(n as u32), Prop::Cell).map(Cell) else {
            continue;
        };
        if distance2(cell, own) > 20 * 20 {
            return Some(cell);
        }
    }
    None
}

// ------------------------------------------------------- Playbook (M5e-3)

fn hero_unit() -> Techno {
    let mut units = [Techno(NO_HANDLE); 4];
    let len = collect(HERO, &mut units, 0);
    if len > 0 { units[0] } else { Techno(NO_HANDLE) }
}

fn is_hero_squad(unit: Techno) -> bool {
    in_squad(&ESCORT, unit) || ld(&LURE_UNIT) == unit.0 && unit.0 != 0
}

/// Type range/speed reads (adapter values; 0 = unreadable).
fn type_range(unit: Techno) -> i64 {
    let ty = get(unit, Prop::Type).unwrap_or(0);
    if ty <= 0 {
        return 0;
    }
    let direct = get(Techno(ty), Prop::Range).unwrap_or(0);
    if direct > 0 {
        return direct;
    }
    let weapon = get(unit, Prop::PrimaryWeapon).unwrap_or(0);
    if weapon > 0 {
        return get(Techno(weapon), Prop::Range).unwrap_or(0);
    }
    0
}

fn type_speed(unit: Techno) -> i64 {
    let ty = get(unit, Prop::Type).unwrap_or(0);
    if ty <= 0 {
        return 0;
    }
    get(Techno(ty), Prop::Speed).unwrap_or(0)
}

/// M5e-3 hero squad: hero never joins the deathball; escort (<=15%
/// of army) follows, HP<40% or escort wiped means immediate retreat.
/// Sortie only at a visible building worth at least the hero cost.
/// Skill orders (C4/mind-control) have no dedicated SDK order here;
/// attack-move/attack is the skill trigger the engine applies.
fn hero(yard_cell: Cell, frame: i64, current: Mode) {
    let hero = hero_unit();
    if hero.is_none() {
        if ld(&HERO_SEEN) != 0 {
            st(&HERO_SEEN, 0);
            for h in ESCORT.iter() {
                st(h, 0);
            }
            st(&HERO_SINCE, 0);
            Line::new().text("ironmarshal: hero lost").log();
        }
        return;
    }
    if ld(&HERO_SEEN) == 0 {
        st(&HERO_SEEN, 1);
        Line::new()
            .text("ironmarshal: hero fielded hp ")
            .num(get(hero, Prop::HealthPercent).unwrap_or(0))
            .log();
    }
    let hp = get(hero, Prop::HealthPercent).unwrap_or(100);
    let escort_alive = squad_alive(&ESCORT);
    if ld(&HERO_SINCE) > 0 && decision::hero_should_retreat(hp, escort_alive) {
        let mut squad = [Techno(NO_HANDLE); 7];
        squad[0] = hero;
        let mut n = 1usize;
        for h in ESCORT.iter() {
            if ld(h) != 0 {
                squad[n] = Techno(ld(h));
                n += 1;
                st(h, 0);
            }
        }
        let _ = me().order(&Order::move_to(&squad[..n], yard_cell));
        st(&HERO_SINCE, 0);
        st(&HERO_UNTIL, frame + decision::HERO_COOLDOWN);
        st(&HERO_RETREATS, ld(&HERO_RETREATS) + 1);
        Line::new()
            .text("ironmarshal: hero retreat hp ")
            .num(hp)
            .text(" retreats ")
            .num(ld(&HERO_RETREATS))
            .log();
        return;
    }
    if ld(&HERO_SINCE) > 0 {
        if frame - ld(&HERO_SINCE) >= 2700 {
            st(&HERO_SINCE, 0);
            st(&HERO_UNTIL, frame + decision::HERO_COOLDOWN);
            for h in ESCORT.iter() {
                st(h, 0);
            }
        }
        return;
    }
    if current == Mode::Defend
        || frame < ld(&HERO_UNTIL)
        || ld(&HERO_SORTIES) >= decision::HERO_MAX_SORTIES
        || hp < decision::HERO_RETREAT_HP
    {
        return;
    }
    let Some((building, cell)) = visible_enemy_building(yard_cell) else {
        return;
    };
    let hero_cost = get(Techno(get(hero, Prop::Type).unwrap_or(0)), Prop::Cost).unwrap_or(1500);
    let target_value = get(Techno(get(building, Prop::Type).unwrap_or(0)), Prop::Cost)
        .unwrap_or(0)
        .max(1000);
    let army = army_size();
    let escort_n = (army * decision::HERO_ESCORT_PERCENT / 100).clamp(2, 6);
    let occupied = harass_alive() + squad_alive(&AMBUSH);
    let escort_power = decision::unit_power(900, 100, 100) * escort_n;
    if !decision::hero_eligible(
        army,
        escort_n,
        occupied,
        hp,
        hero_cost,
        escort_power,
        target_value,
    ) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect(VEHICLE, &mut units, 0);
    let mut squad = [Techno(NO_HANDLE); 7];
    squad[0] = hero;
    let mut n = 1usize;
    for &unit in &units[..len] {
        if n > escort_n as usize {
            break;
        }
        if !in_squad(&HARASS, unit) && !in_squad(&AMBUSH, unit) && !in_squad(&DUAL, unit) {
            squad[n] = unit;
            n += 1;
        }
    }
    if (n as i64) < escort_n + 1 {
        return;
    }
    if me().order(&Order::attack_move(&squad[..n], cell)).is_ok() {
        for (i, h) in ESCORT.iter().enumerate() {
            st(h, if i + 1 < n { squad[i + 1].0 } else { 0 });
        }
        st(&HERO_SINCE, frame);
        st(&HERO_SORTIES, ld(&HERO_SORTIES) + 1);
        Line::new()
            .text("ironmarshal: hero sortie count ")
            .num(ld(&HERO_SORTIES))
            .text(" escort ")
            .num(escort_n)
            .text(" target_value ")
            .num(target_value)
            .log();
    }
}

/// M5e-3 limited kite: defend-period only, long-range fast units
/// (advanced/anti-air vehicles) step back toward the yard while the
/// enemy closes, re-evaluated every 450 frames. Never in the wave.
fn kite(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&KITE_SINCE) > 0 {
        let unit = Techno(ld(&KITE_UNIT));
        let hp = get(unit, Prop::HealthPercent).unwrap_or(0);
        let hp_loss = (ld(&KITE_START_HP) - hp).max(0);
        let dist = get(unit, Prop::Cell)
            .map(Cell)
            .map(|c| isqrt(distance2(c, yard_cell)))
            .unwrap_or(0);
        if hp <= 0
            || frame - ld(&KITE_SINCE) >= decision::KITE_EVAL_FRAMES
            || decision::kite_should_stop(dist, type_range(unit).max(6), hp_loss)
        {
            st(&KITE_SINCE, 0);
            st(&KITE_UNIT, 0);
            st(&KITE_UNTIL, frame + 900);
            st(&KITE_EXITS, ld(&KITE_EXITS) + 1);
            Line::new()
                .text("ironmarshal: kite exit hp_loss ")
                .num(hp_loss)
                .text(" exits ")
                .num(ld(&KITE_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&KITE_UNTIL)
        || ld(&KITE_COUNT) >= decision::KITE_MAX_PER_MATCH
        || ld(&ENEMY_PEAK_CELL) == 0
    {
        return;
    }
    // Nearest visible enemy combat unit to the yard (range/speed ref).
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut enemy = Techno(NO_HANDLE);
    let mut enemy_d2 = i64::MAX;
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let cat = get(unit, Prop::Category).unwrap_or(-1);
            if cat != Category::Vehicle as i64 && cat != Category::Infantry as i64 {
                continue;
            }
            if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 < enemy_d2 {
                    enemy_d2 = d2;
                    enemy = unit;
                }
            }
        }
    }
    if enemy.is_none() || enemy_d2 > 20 * 20 {
        return;
    }
    let (er, es) = (type_range(enemy), type_speed(enemy));
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect(VEHICLE2, &mut units, 0);
    let len = collect(ANTI_AIR, &mut units, len);
    let adv_len = len;
    let len = collect(VEHICLE, &mut units, len);
    for (idx, &unit) in units[..len].iter().enumerate() {
        if in_squad(&AMBUSH, unit) || is_hero_squad(unit) || is_retreating(unit, frame) {
            continue;
        }
        let (or, os) = (type_range(unit), type_speed(unit));
        if ld(&KITE_PROBED) == 0 {
            st(&KITE_PROBED, 1);
            Line::new()
                .text("ironmarshal: kite probe own_range ")
                .num(or)
                .text(" enemy_range ")
                .num(er)
                .text(" own_speed ")
                .num(os)
                .text(" enemy_speed ")
                .num(es)
                .log();
        }
        // Fallback table when type reads are unavailable: advanced /
        // anti-air vehicles outrange main armor by >=2 cells.
        let (or, er, os, es) = if or == 0 || er == 0 || os == 0 || es == 0 {
            if idx < adv_len {
                (8, 5, 7, 6)
            } else {
                continue;
            }
        } else {
            (or, er, os, es)
        };
        if !decision::kite_eligible(or, er, os, es) {
            continue;
        }
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        if hp < 50 {
            continue;
        }
        // Step back: halfway to the yard, keep shooting on the way
        // via attack-move so the unit does not just flee.
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let back = Cell::at(
            ((i64::from(cell.x()) + i64::from(yard_cell.x())) / 2).clamp(1, 250) as u16,
            ((i64::from(cell.y()) + i64::from(yard_cell.y())) / 2).clamp(1, 250) as u16,
        );
        if me().order(&Order::attack_move(&[unit], back)).is_ok() {
            st(&KITE_UNIT, unit.0);
            st(&KITE_SINCE, frame);
            st(&KITE_START_HP, hp);
            st(&KITE_COUNT, ld(&KITE_COUNT) + 1);
            Line::new()
                .text("ironmarshal: kite start count ")
                .num(ld(&KITE_COUNT))
                .text(" own_range ")
                .num(or)
                .text(" enemy_range ")
                .num(er)
                .log();
        }
        return;
    }
}

/// M5e-3 defensive lure: a wounded-but-mobile vehicle feigns retreat
/// into the defense pocket (merged with M5c break-off, wider HP
/// band); success when the chaser enters defense radius.
fn lure(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&LURE_UNIT) != 0 {
        let unit = Techno(ld(&LURE_UNIT));
        let hp = get(unit, Prop::HealthPercent).unwrap_or(0);
        let enemy_in_pocket = ld(&ENEMY_POWER_NEAR) > 0
            && ld(&ENEMY_PEAK_CELL) != 0
            && distance2(Cell(ld(&ENEMY_PEAK_CELL)), yard_cell) <= 225;
        if hp <= 0 || decision::lure_should_exit(frame - ld(&LURE_SINCE), hp, enemy_in_pocket) {
            if enemy_in_pocket && hp > 0 {
                st(&LURE_SUCCESS, ld(&LURE_SUCCESS) + 1);
            }
            st(&LURE_UNIT, 0);
            st(&LURE_UNTIL, frame + decision::LURE_COOLDOWN);
            st(&LURE_EXITS, ld(&LURE_EXITS) + 1);
            Line::new()
                .text("ironmarshal: lure exit success ")
                .num(ld(&LURE_SUCCESS))
                .text(" exits ")
                .num(ld(&LURE_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&LURE_UNTIL)
        || ld(&LURE_COUNT) >= decision::LURE_MAX_PER_MATCH
        || count_standing(DEFENSE) < decision::LURE_MIN_DEFENSES
    {
        return;
    }
    let mut units = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect(VEHICLE, &mut units, 0);
    let len = collect(VEHICLE2, &mut units, len);
    for &unit in &units[..len] {
        if in_squad(&AMBUSH, unit) || is_hero_squad(unit) || is_retreating(unit, frame) {
            continue;
        }
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        let far = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) > 100);
        let enemy_near = get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0;
        let bait_speed = type_speed(unit);
        // Enemy speed reference: nominal main armor; fallback keeps
        // the gate meaningful when type reads are unavailable.
        let enemy_speed = if bait_speed == 0 { 0 } else { bait_speed - 1 };
        let (bait_speed, enemy_speed) = if bait_speed == 0 {
            (7, 6)
        } else {
            (bait_speed, enemy_speed)
        };
        if !far
            || !decision::lure_eligible(
                count_standing(DEFENSE),
                hp,
                bait_speed,
                enemy_speed,
                enemy_near,
            )
        {
            continue;
        }
        if me().order(&Order::move_to(&[unit], yard_cell)).is_ok() {
            mark_retreating(unit, frame);
            st(&LURE_UNIT, unit.0);
            st(&LURE_SINCE, frame);
            st(&LURE_COUNT, ld(&LURE_COUNT) + 1);
            Line::new()
                .text("ironmarshal: lure start count ")
                .num(ld(&LURE_COUNT))
                .text(" bait_hp ")
                .num(hp)
                .log();
        }
        return;
    }
}

// ------------------------------------------------------------------ Text

struct Line {
    buf: [u8; 160],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            buf: [0; 160],
            len: 0,
        }
    }

    fn text(mut self, text: &str) -> Self {
        let mut end = text.len().min(self.buf.len() - self.len);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[self.len..self.len + end].copy_from_slice(&text.as_bytes()[..end]);
        self.len += end;
        self
    }

    fn num(self, value: i64) -> Self {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut rest = value.unsigned_abs();
        loop {
            at -= 1;
            digits[at] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        let line = if value < 0 { self.text("-") } else { self };
        line.text(core::str::from_utf8(&digits[at..]).unwrap_or("?"))
    }

    fn log(&self) {
        if let Ok(text) = core::str::from_utf8(&self.buf[..self.len]) {
            log(text);
        }
    }
}

vera20k_sdk::on_scenario_start!(start);
vera20k_sdk::on_frame!(every = 15, tick);
vera20k_sdk::on_events!(ON_REFUSED => on_refused);
