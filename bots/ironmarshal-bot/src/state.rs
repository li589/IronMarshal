//! Shared state: constants, module memory (statics), faction side
//! tables, searches, scenario start, frame tick dispatch, MCV deploy,
//! and the log line builder.

use crate::*;

// ------------------------------------------------------------ Constants

/// `RefuseReason` "cannot place".
pub(crate) const REASON_CANNOT_PLACE: i64 = 7;
/// `Factory.<Kind>` indices `TakeProduct` takes.
pub(crate) const KIND_INFANTRY: i64 = 2;
pub(crate) const KIND_VEHICLE: i64 = 3;
pub(crate) const KIND_AIRCRAFT: i64 = 5;
/// M5e-1 ablation switches (bench variants flip these).
pub(crate) const HARASS_ON: bool = true;
pub(crate) const AIR_ON: bool = true;
/// M5d ablation switches.
pub(crate) const IM_HARASS_ON: bool = true;
pub(crate) const CRISIS_ON: bool = true;
/// M5e-2 ablation switches.
pub(crate) const AMBUSH_ON: bool = true;
pub(crate) const DUAL_ON: bool = true;
pub(crate) const WEIJIU_ON: bool = true;
/// M5e-3 ablation switches.
pub(crate) const HERO_ON: bool = true;
pub(crate) const KITE_ON: bool = true;
/// Opening ablation switches.
pub(crate) const OPEN_SCOUT_ON: bool = true;
pub(crate) const OPEN_CRATE_ON: bool = true;
pub(crate) const OPEN_NEUTRAL_ON: bool = true;
pub(crate) const OPEN_CLOSE_ON: bool = true;
pub(crate) const LURE_ON: bool = true;
/// Base-region / defense-tier / AA-floor ablation switches
/// (2026-12-28 one-base-per-area round; flip one off per ablation).
pub(crate) const REGION_ON: bool = true;
pub(crate) const DEF_TIER_ON: bool = true;
pub(crate) const AA_FLOOR_ON: bool = true;
/// AA pipeline accounting ablated harmful (Allied IFV overshoot
/// was load-bearing; stuck pipeline blocked the floor) -- off.
pub(crate) const AA_PIPELINE_ON: bool = false;
/// AA floor hoard-cap bypass ablation switch.
pub(crate) const AA_BYPASS_ON: bool = true;
/// Lab-survival / playtest package switches (2026-12-28).
/// Kept on: bridge-hut memory, neutral extension, MCV fast
/// unstick. Ablated harmful in the Allied brutal cell and left
/// off: lab-first rebuild (22176/28414 vs 37217), scout
/// extension (21741/28634), allied wave gate (26074), idle
/// engage (27275). See BENCH lab-survival round.
pub(crate) const LAB_FIRST_ON: bool = false;
pub(crate) const SCOUT_EXT_ON: bool = false;
pub(crate) const NEUTRAL_EXT_ON: bool = true;
pub(crate) const BRIDGE_MEM_ON: bool = true;
pub(crate) const WAVE_GATE_ON: bool = false;
pub(crate) const MCV_FAST_ON: bool = true;
pub(crate) const IDLE_ENGAGE_ON: bool = false;
/// Relocation-timing switches (2026-12-28): lab-in-queue pack
/// delay, allied third relocation, destination anti-pingpong.
pub(crate) const LAB_PACK_DELAY_ON: bool = true;
pub(crate) const RELOC_CAP3_ON: bool = true;
pub(crate) const DEST_ANTI_PINGPONG_ON: bool = true;
/// Zombie-recovery switches (2026-12-28): yard lost but production
/// buildings standing -- keep training/strategizing from the
/// survivors and queue a replacement MCV first. Allied depot
/// before lab is a separate ablation (depot unlocks MCV).
pub(crate) const ZOMBIE_ON: bool = true;
#[allow(dead_code)] // ablation switch, depot-before-lab harmful
pub(crate) const ALLIED_DEPOT_FIRST_ON: bool = false;
/// Rules-table switches (2026-12-28, feature/rules-depot):
/// prerequisite graph in decision.rs + docs/ironmarshal/RULES.md.
/// RULES_REDIRECT: build() queues the deepest missing prerequisite
/// instead of an unreachable build-order slot. DEPOT_INSURANCE:
/// queue depot from surplus before yard loss (MCV reachability).
/// REBUILD_DEPOT: crisis rebuild restores depot after lab.
pub(crate) const RULES_REDIRECT_ON: bool = true;
pub(crate) const DEPOT_INSURANCE_ON: bool = true;
pub(crate) const REBUILD_DEPOT_ON: bool = true;
pub(crate) const POSTLAB_COMP_ON: bool = false;
/// Stage-2 switches (2026-12-29, AI/PLAN.md): rebuild prereq
/// coverage, MCV factory validation, depot insurance relax,
/// lab-queue factory validation + expansion-saving timeout.
pub(crate) const STAGE2_REBUILD_PREREQ_ON: bool = true;
pub(crate) const STAGE2_MCV_VALIDATE_ON: bool = true;
pub(crate) const STAGE2_DEPOT_RELAX_ON: bool = true;
pub(crate) const STAGE2_LAB_VALIDATE_ON: bool = true;
pub(crate) const STAGE2_EXPAND_TIMEOUT_ON: bool = false; // ablated Death1 42973 vs 55516
/// MCV-completion switches (2026-12-28, feature/mcv-complete):
/// zombie replacement MCV queued behind a deep vehicle queue and
/// the war factory died before it completed (Allied brutal limbo).
/// MCV_PRIORITY: cancel queued vehicles ahead of the replacement
/// MCV and freeze infantry/vehicle queueing while it is pending.
pub(crate) const MCV_PRIORITY_ON: bool = true;
/// MCV_INSURANCE: Allied seat after 2+ relocations with depot
/// standing and a weak army queues the replacement MCV before
/// the yard falls (zombie queue at 27931 was ~2000f too late:
/// war factory died before completion even with queue priority).
pub(crate) const MCV_INSURANCE_ON: bool = true;
/// MCV_FUND: when the insurance/zombie MCV queues with credits
/// pinned near zero, cancel the infantry queue and sell lab+radar
/// so pay-as-you-build production is not money-starved.
pub(crate) const MCV_FUND_ON: bool = false; // ablated: defeated 31933
/// DEPOT_PREEMPT: after 2+ relocations, depot insurance cancels
/// the building queue ahead of it instead of waiting for a free
/// queue (depot queued 25801, MCV 26956, war died ~28500).
pub(crate) const DEPOT_PREEMPT_ON: bool = false; // ablated: defeated 32454
/// MCV_GUARD: while the insurance/zombie MCV is pending, army
/// guards the war factory and repair is toggled on it.
pub(crate) const MCV_GUARD_ON: bool = true;
/// FORCED_PACK: Allied after 2 relocations, depot standing, army
/// weak -- pack the existing yard and flee instead of queueing a
/// replacement MCV that cannot complete before the war factory
/// dies (yard hp100 at 27015, wiped by 27916).
pub(crate) const FORCED_PACK_ON: bool = false; // third-site: on = defeated 35735 vs limbo 40000
/// Stage-3 switches: gate-blocked audit counters + enemy memory
/// table (AI/PLAN.md phase 3, trigger audit first).
pub(crate) const STAGE3_GATE_ON: bool = true;
pub(crate) const STAGE3_MEM_ON: bool = true;
/// Engineer availability chain (stage-3 audit root: bridge repair
/// and neutral capture both blocked mainly by no on-map engineer).
/// Ablation switches, one mechanism each.
pub(crate) const ENG_RESERVE2_ON: bool = true;
pub(crate) const ENG_GATE_LOW_ON: bool = false;
pub(crate) const ENG_QUEUE_FIRST_ON: bool = true;
pub(crate) const ENG_COOLDOWN_FAST_ON: bool = true;
pub(crate) const ENG_TASK_RESERVE_ON: bool = false;
/// Team-seat engineer variants (feature/team-engineer): the solo
/// chain in team seats ablated Death1 55516 -> 40865 (queued
/// 4/seat, bridge dispatch spam, infantry starved), and even the
/// retained want-1/no-priority team path queues 5-6/seat with
/// task_b 9-15 while bridge_no_eng stays 37-52 -- engineers die
/// or walk far, availability does not follow queue count.
/// One switch per mechanism, ablated on Death1/7.
pub(crate) const ENG_TEAM_CAP3_ON: bool = true;
pub(crate) const ENG_TEAM_WANT2_ON: bool = false;
pub(crate) const ENG_TEAM_DISPATCH_ON: bool = false;
pub(crate) const ENG_TEAM_PRIORITY_ON: bool = false;
/// Stage-5 switches (2026-12-29, AI/PLAN.md phase 5; rendering
/// last, not this round): naval use, GI/GGI deploy, support
/// standoff. One switch per mechanism, ablated separately.
pub(crate) const NAVY_USE_ON: bool = true;
pub(crate) const GI_DEPLOY_ON: bool = false; // v1 E1+GGI churn: Allied defeated 32470; v2 GGI-only/threat/900f: limbo b0, deployed peak 0/37 orders, Death1 33089
pub(crate) const SUPPORT_STANDOFF_ON: bool = true;
/// 4v4 Brutal switches (2026-12-29, feature/4v4-brutal):
/// Death1/7 + PowdrKeg/Roulette diagnosis -- seats go zombie
/// (yard wiped, depot 0, no MCV route), superweapons never
/// queue (normal-tier 33000 frame gate + refinery>=3, seats
/// crushed before either aligns; enemy buildings_lost ~0),
/// expansion MCV never queues (depot prerequisite late).
/// One switch per mechanism, team-seat gated, ablated singly.
pub(crate) const SW_TEAM_EARLY_ON: bool = false;
pub(crate) const DEPOT_TEAM_EARLY_ON: bool = false;
pub(crate) const EXPAND_TEAM_EARLY_ON: bool = false;
pub(crate) const TEAM_HARD_PARAMS_ON: bool = false;
pub(crate) const AID_BIG_ON: bool = false;
pub(crate) const WAVE_TEAM_HOLD_ON: bool = false;
/// Rush-economy switches (2026-12-29, feature/rush-economy;
/// Logan guidance: no excess refineries/harvesters, max 4 per
/// refinery, count by claimed territory/ore/refineries; Yuri
/// slave miner IS the harvester, no extras; balance income vs
/// fast troops/buildings, leaner static defense, troops grow
/// dynamically; Floating Disc drains economy, thief steals).
/// One switch per mechanism, ablated singly on Death1/7.
pub(crate) const YURI_SLAVE_ON: bool = false; // solo Yuri b4/65934 but team Death1 44413-46046, gate inseparable
pub(crate) const HARV_BALANCE_ON: bool = true;
pub(crate) const DEF_LEAN_ON: bool = true;
pub(crate) const ECON_STEAL_ON: bool = true;
/// Kirov Doctrine: oil-well economy + Kirov air swarm (VERA AI recipe).
pub(crate) const KIROV_DOC_ON: bool = true;
/// The dispatch key of the bot's one trigger.
pub(crate) const ON_REFUSED: i32 = 1;
/// A scouted start counts as reached within this many cells.
pub(crate) const ARRIVED: i64 = 6;
pub(crate) const SCOUT_TIMEOUT: i64 = 3000;

// --------------------------------------------------------------- Memory
// Module memory is saved with the match and hashed, so plain statics are
// safe state.

pub(crate) fn ld(a: &AtomicI64) -> i64 {
    a.load(Relaxed)
}

pub(crate) fn st(a: &AtomicI64, value: i64) {
    a.store(value, Relaxed)
}

pub(crate) static ME: AtomicI64 = AtomicI64::new(0);
/// Seat difficulty tier code (0 easy / 1 normal / 2 hard), read once
/// in start() from the house Difficulty property; -1 until read.
pub(crate) static TIER: AtomicI64 = AtomicI64::new(-1);
pub(crate) static TICK_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static SIDE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static ON_MAP: AtomicI64 = AtomicI64::new(-1);
pub(crate) static VISITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEPLOY_FRAME: AtomicI64 = AtomicI64::new(0);
pub(crate) static PLACE_FAILS: AtomicI64 = AtomicI64::new(0);
pub(crate) static PLACE_NOCAND: AtomicI64 = AtomicI64::new(0);
pub(crate) static PLACE_OK: AtomicI64 = AtomicI64::new(0);
pub(crate) static PLACE_LOG_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static MODE: AtomicI64 = AtomicI64::new(0);
pub(crate) static WAVE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static WAVES: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCOUT: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCOUT_TARGET: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCOUT_SINCE: AtomicI64 = AtomicI64::new(0);
/// Build-order entry currently being skipped after repeated queue
/// refusals (prerequisite not met yet), and until when.
pub(crate) static SKIP_ENTRY: AtomicI64 = AtomicI64::new(-1);
pub(crate) static SKIP_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static QUEUE_TRIES: AtomicI64 = AtomicI64::new(0);
pub(crate) static QUEUE_ENTRY: AtomicI64 = AtomicI64::new(-1);
pub(crate) static QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static QUEUE_REFUSED: AtomicI64 = AtomicI64::new(0);
/// Visible enemy composition (updated in strategy, read in train).
pub(crate) static ENEMY_AIR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_INF: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_VEH: AtomicI64 = AtomicI64::new(0);
pub(crate) static GUARD_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// M5c tactical state: current focus target, wave size at launch, and
/// the low-health retreat list (handles + per-unit timeout frame).
pub(crate) static FOCUS: AtomicI64 = AtomicI64::new(0);
pub(crate) static FOCUS_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static RETREATING: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
pub(crate) static RETREAT_UNTIL: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
/// M5e-1 enemy intel memory (visible harvesters/refinery, timestamped)
/// and playbook squad state.
pub(crate) static INTEL_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static INTEL_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static INTEL_HARVESTERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static INTEL_REFINERY: AtomicI64 = AtomicI64::new(0);
pub(crate) static HARASS: [AtomicI64; 6] = [const { AtomicI64::new(0) }; 6];
pub(crate) static HARASS_START: AtomicI64 = AtomicI64::new(0);
pub(crate) static HARASS_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static HARASS_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static HARASS_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static HARASS_EXITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_TARGET: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_START_HP: AtomicI64 = AtomicI64::new(0);
/// M5d influence map / crisis state.
pub(crate) static ENEMY_POWER_NEAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_POWER_INTEL: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_PEAK_CELL: AtomicI64 = AtomicI64::new(0);
/// When ENEMY_PEAK_CELL was last seen (intel decay; the peak cell
/// itself is never cleared, so age is the only expiry signal).
pub(crate) static ENEMY_PEAK_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static CRISIS_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATIONS: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATE_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATE_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATE_ESCORT_FRAME: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_TRIES: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_DEPLOY_TRIES: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_DEPLOY_FRAME: AtomicI64 = AtomicI64::new(0);
pub(crate) static BOTTLENECK_CONTESTED: AtomicI64 = AtomicI64::new(-1);
pub(crate) static BOTTLENECK_WAIT: AtomicI64 = AtomicI64::new(0);
/// M5e-2 playbook state: ambush / dual-route flank / besiege-to-rescue.
pub(crate) static ENEMY_POWER_TOTAL: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH: [AtomicI64; 12] = [const { AtomicI64::new(0) }; 12];
pub(crate) static AMBUSH_START: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_TRIGGERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_EXITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static AMBUSH_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
pub(crate) static DUAL_START: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL_EXITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static DUAL_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static WEIJIU_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static WEIJIU_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static WEIJIU_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static WEIJIU_EXITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static WEIJIU_SUCCESS: AtomicI64 = AtomicI64::new(0);
/// M5e-3 playbook state: hero + escort, kite, defensive lure.
pub(crate) static HERO_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static ESCORT: [AtomicI64; 6] = [const { AtomicI64::new(0) }; 6];
pub(crate) static HERO_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static HERO_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static HERO_SORTIES: AtomicI64 = AtomicI64::new(0);
pub(crate) static HERO_RETREATS: AtomicI64 = AtomicI64::new(0);
pub(crate) static HERO_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_EXITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_UNIT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_START_HP: AtomicI64 = AtomicI64::new(0);
pub(crate) static KITE_PROBED: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_UNIT: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_UNTIL: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_SUCCESS: AtomicI64 = AtomicI64::new(0);
pub(crate) static LURE_EXITS: AtomicI64 = AtomicI64::new(0);
/// Playtest-fix state (2026-12-26 feedback).
pub(crate) static HARV_HANDLE: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
pub(crate) static HARV_CELL: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
pub(crate) static HARV_SINCE: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
pub(crate) static HARV_RECOVERED: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static EXPANSIONS: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_YARDS_BEFORE: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENGINEER_QUEUED_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Engineer chain counters: queued total, standing max, dispatch
/// by task (bridge/neutral/steal), reserve blocks, production
/// gate blocks (money/army), cooldown blocks.
pub(crate) static ENG_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TASK_BRIDGE: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TASK_NEUTRAL: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TASK_STEAL: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_RESERVE_BLOCK: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_GATE_BLOCK: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_COOLDOWN_BLOCK: AtomicI64 = AtomicI64::new(0);
/// Team-seat detection for the solo gate: ALLY_SEEN_MAX only
/// updates when ally buildings are visible, so early team seats
/// looked solo. House relation is exact from frame 0.
pub(crate) static ENG_TEAM_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TEAM_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static ENG_HOUSES: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TEAM_CAP_BLOCK: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_TEAM_DISP_BLOCK: AtomicI64 = AtomicI64::new(0);
/// Engineer task reservation: handle + kind (1 bridge, 2 neutral,
/// 3 steal) + frame. One engineer, one job: bridge doctrine and
/// opening capture used to re-task the same engineer mid-route.
pub(crate) static ENG_RESERVED: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_RESERVED_KIND: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENG_RESERVED_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) fn eng_reserve(handle: i64, kind: i64) {
    if ENG_TASK_RESERVE_ON {
        st(&ENG_RESERVED, handle);
        st(&ENG_RESERVED_KIND, kind);
        st(&ENG_RESERVED_FRAME, i64::from(frame()));
    }
}
/// True when `handle` is free for `kind` (unreserved, reserved
/// for this kind, or reservation expired after 2700 frames).
pub(crate) fn eng_free_for(handle: i64, kind: i64) -> bool {
    // Bridge repair outranks neutral capture: a waiting army on a
    // broken bridge steals the engineer back (reserve-alone
    // ablated Allied 38501 -> 25555 with bridge blocked twice).
    kind == 1
        || !ENG_TASK_RESERVE_ON
        || ld(&ENG_RESERVED) != handle
        || ld(&ENG_RESERVED_KIND) == kind
        || i64::from(frame()) - ld(&ENG_RESERVED_FRAME) >= 2700
}
pub(crate) static VEH_READY_SINCE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static EXIT_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXIT_BLOCKED: AtomicI64 = AtomicI64::new(0);
pub(crate) static SOLD_BLOCKERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static SELL_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static BRIDGE_BLOWS: AtomicI64 = AtomicI64::new(0);
pub(crate) static BRIDGE_BLOW_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static BRIDGE_REPAIRS: AtomicI64 = AtomicI64::new(0);
pub(crate) static BRIDGE_REPAIR_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Congestion-negotiation counters (2026-12-28 playtest package).
/// Ally-negotiation state (shared intent interface): publish /
/// seen / yield / join counters and the freshest ally intent.
pub(crate) static INTENT_PUB: AtomicI64 = AtomicI64::new(0);
pub(crate) static INTENT_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static INTENT_YIELD: AtomicI64 = AtomicI64::new(0);
pub(crate) static INTENT_JOIN: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_INTENT_KIND: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_INTENT_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_INTENT_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static BRIDGE_HUT_SKIPS: AtomicI64 = AtomicI64::new(0);
/// Stage-3 gate-blocked audit: "wanted to act, which gate stopped
/// it", by gate. 0 bridge_no_eng 1 bridge_risky 2 bridge_cool_mem
/// 3 neutral_army 4 neutral_no_eng 5 neutral_other 6 scout_blocked
/// 7 crate_blocked 8 idle_mission_enemy 9 idle_far_enemy
/// 10 wave_gate 11 wave_core 12 wave_no_target 13 wave_hold
/// 14 mcv_wait 15 budget_block.
pub(crate) static GATE_BLOCK: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
pub(crate) fn gate_inc(idx: usize) {
    if STAGE3_GATE_ON {
        st(&GATE_BLOCK[idx], ld(&GATE_BLOCK[idx]) + 1);
    }
}
/// Enemy memory table: 24 slots of seen enemy building cells +
/// defense power, 5400f validity (PLAN phase 3).
pub(crate) static MEM_CELL: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
pub(crate) static MEM_FRAME: [AtomicI64; 24] = [const { AtomicI64::new(-100000) }; 24];
pub(crate) static MEM_POWER: [AtomicI64; 24] = [const { AtomicI64::new(0) }; 24];
pub(crate) static MEM_RECORDED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MEM_USED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MEM_CLEARED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MEM_HOLD: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCOUT_REISSUE: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCOUT_ORDER_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static NEUTRAL_CLOSE: AtomicI64 = AtomicI64::new(0);
pub(crate) static BRIDGE_URGENT: AtomicI64 = AtomicI64::new(0);
pub(crate) static BRIDGE_TARGET: AtomicI64 = AtomicI64::new(0);
pub(crate) static BRIDGE_TARGET_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static BRIDGE_CAPTURED: AtomicI64 = AtomicI64::new(0);
pub(crate) static IDLE_ENGAGED: AtomicI64 = AtomicI64::new(0);
pub(crate) static LAB_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static LAB_QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static PACK_DELAYS: AtomicI64 = AtomicI64::new(0);
pub(crate) static PREV_YARD_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_UNSTICK: AtomicI64 = AtomicI64::new(0);
pub(crate) static ZOMBIE_VISITS: AtomicI64 = AtomicI64::new(0);
pub(crate) static ZOMBIE_MCV_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static ZOMBIE_ENG_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static ZOMBIE_ANCHOR: AtomicI64 = AtomicI64::new(0);
pub(crate) static RULE_REDIRECTS: AtomicI64 = AtomicI64::new(0);
/// Comprehensive-plan phase 1 counters: advanced/support units
/// actually queued, and how many of those queued while the main
/// core was under 12 (the old pick_vehicle short-circuit zone).
pub(crate) static VEH2_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static SUPPORT_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static VEH2_BLOCK_MAINCORE: AtomicI64 = AtomicI64::new(0);
/// Queued-not-delivered advanced/support pipeline (same lesson
/// as AA pipeline: standing-only counts re-queue the ratio every
/// visit while units sit in the factory queue -- v1 queued 7 V3
/// before frame 15016 in every Soviet cell).
pub(crate) static VEH2_PIPELINE: AtomicI64 = AtomicI64::new(0);
pub(crate) static VEH2_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
pub(crate) static VEH2_PIPELINE_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static SUPPORT_PIPELINE: AtomicI64 = AtomicI64::new(0);
pub(crate) static SUPPORT_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
pub(crate) static SUPPORT_PIPELINE_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static DEPOT_INSURANCE_QUEUED: AtomicI64 = AtomicI64::new(0);
/// Stage-2 counters (AI/PLAN.md).
pub(crate) static REBUILD_PREREQ_SKIPS: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_QUEUE_CONFIRMED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_QUEUE_FAILED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_QUEUE_COMPLETED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_CONFIRMED_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static DEPOT_INSURANCE_BUILT: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEPOT_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPAND_SAVING_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static EXPAND_SAVING_TIMEOUT: AtomicI64 = AtomicI64::new(0);
pub(crate) static PACK_DELAY_VALID: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_QUEUE_CANCELS: AtomicI64 = AtomicI64::new(0);
pub(crate) static INSURANCE_MCV_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_FUND_SELLS: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_GUARD_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static MCV_GUARDS: AtomicI64 = AtomicI64::new(0);
pub(crate) static FORCED_PACKS: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_STUCK_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static MCV_STUCK_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_AIDS: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_AID_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static ALLY_COORD: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_SEEN_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_THREAT_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static ALLY_RELOC: AtomicI64 = AtomicI64::new(0);
/// Own-congestion self-adjustment (Logan screenshot: own army +
/// harvesters jammed on a bridge -- single-side jam is fixable by
/// strategy alone).
pub(crate) static CONG_HANDLE: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
pub(crate) static CONG_CELL: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
pub(crate) static CONG_SINCE: [AtomicI64; 32] = [const { AtomicI64::new(0) }; 32];
pub(crate) static CONGESTION_DETECT: AtomicI64 = AtomicI64::new(0);
pub(crate) static CONGESTION_ADJUST: AtomicI64 = AtomicI64::new(0);
pub(crate) static CONGESTION_RECOVERED: AtomicI64 = AtomicI64::new(0);
pub(crate) static CONGESTION_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static REGROUP_FRAME: AtomicI64 = AtomicI64::new(-1);
pub(crate) static REGROUP_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_INTEL_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static AIR_INTEL_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static NAVAL_SORTIES: AtomicI64 = AtomicI64::new(0);
pub(crate) static NAVAL_SORTIE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static WATER_CHECK_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static WATER_NEAR: AtomicI64 = AtomicI64::new(0);
/// Combined-arms state: visible enemy air power/count near the yard
/// (Kirov-group crisis input) and lifetime production counters.
pub(crate) static ENEMY_AIR_POWER_NEAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_AIR_NEAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static QUEUED_VEHICLES: AtomicI64 = AtomicI64::new(0);
pub(crate) static QUEUED_AA: AtomicI64 = AtomicI64::new(0);
/// Bot-hardening state: threat merged into the composition scan
/// (one enemy scan per strategy visit, not two), crisis trigger
/// accounting, per-frame standing-count cache (ops throttle), and
/// the expansion MCV escort frame.
pub(crate) static THREAT_NEAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_AIR_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_GROUND_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_DEST_NONE: AtomicI64 = AtomicI64::new(0);
pub(crate) static COUNT_CACHE: [AtomicI64; SLOTS] = [const { AtomicI64::new(-1) }; SLOTS];
pub(crate) static COUNT_FRAME: AtomicI64 = AtomicI64::new(-1);
pub(crate) static EXPAND_ESCORT_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static DEPLOY_TRIES: AtomicI64 = AtomicI64::new(0);
/// Crisis-survival state: far-radius threat (early warning before the
/// group enters the 30/45-cell near rings), relocation arrival stamp
/// for the post-move rebuild priority, and stop-loss sell accounting.
pub(crate) static ENEMY_POWER_FAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_AIR_POWER_FAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_AIR_FAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_PEAK_FAR_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATE_ARRIVED_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static CRISIS_SOLD: AtomicI64 = AtomicI64::new(0);
/// Distinct enemy houses with combat units within 45 cells
/// (bot-hardening2: multi-house convergence is the 1v3 signature
/// that separates a doomed yard from one staging army).
pub(crate) static ENEMY_HOUSES_NEAR: AtomicI64 = AtomicI64::new(0);
pub(crate) static RELOCATE_YARD_SOLD: AtomicI64 = AtomicI64::new(0);
/// Superweapon state: launches fired, ready sightings, last launch
/// frame (double-fire guard), chrono two-stage stamp.
pub(crate) static SW_LAUNCHES: AtomicI64 = AtomicI64::new(0);
pub(crate) static SW_READY_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static SW_LAST_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static SW_CHRONO_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static SW_QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Multi-front state: cached map span (start-waypoint diameter),
/// current sector count, peak simultaneous offensive lines.
pub(crate) static MAP_SPAN: AtomicI64 = AtomicI64::new(0);
pub(crate) static MF_SECTORS: AtomicI64 = AtomicI64::new(1);
pub(crate) static MF_PEAK: AtomicI64 = AtomicI64::new(0);
pub(crate) static MF_EVALS: AtomicI64 = AtomicI64::new(0);
/// Air-line probe counters (air-line round): production gate
/// blocks, money peak once other gates pass, queue attempts,
/// strike blocks, wing ammo peak. Diagnosis before tuning.
pub(crate) static AIR_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_MONEY: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_MONEY_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_ORDER_ERR: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_QUEUE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static AIR_AMMO_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_WING: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_AMMO: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_INTEL: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_FRONT: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_BLOCK_OTHER: AtomicI64 = AtomicI64::new(0);
/// Own pipeline accounting: Factory_Aircraft_Queued reads 0 while
/// an airframe is in production (same quirk as superweapon
/// buildings), so standing+queued kept re-queueing every 900
/// frames and eight Kirovs came down the pipe, starving armor
/// (v1 probe seed7: air 8, main vehicles 3, waves stopped).
pub(crate) static AIR_PIPELINE: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
pub(crate) static AIR_PIPELINE_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static DUAL_MAIN_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static WAVE_TARGET_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static SW_REFUSED: AtomicI64 = AtomicI64::new(0);
pub(crate) static SW_CHECK_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static REBUILD_SLOT: AtomicI64 = AtomicI64::new(-1);
pub(crate) static REBUILD_FRAME: AtomicI64 = AtomicI64::new(-100000);
/// Opening playbook state (2026-12-27 Logan): scout dog/brute +
/// starting-infantry fog probe, crate pickup, neutral tech capture
/// (oil/hospital/machine shop/airport/bridge hut), garrison via
/// Command::Enter, close-start branch (bunker/rush). Counters are
/// the acceptance evidence; every dispatch is counted.
pub(crate) static OPEN_SCOUT: [AtomicI64; 2] = [const { AtomicI64::new(0) }; 2];
pub(crate) static OPEN_SCOUT_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_SCOUT_SINCE: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_SCOUT_LEG: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_SCOUT_ORDERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_SCOUT_REACHED: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_SCOUT_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_DISPATCH: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_TAKEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_UNIT: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CRATE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static OPEN_CRATE_SEEN_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_OVERLAY_PROBE: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_NEUTRAL_SEEN: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_NEUTRAL_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CAPTURE_DISPATCH: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CAPTURED: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CAPTURE_TARGET: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CAPTURE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static OPEN_ENG_EARLY: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_CLOSE: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_NEAREST_START: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_GARRISON_DISPATCH: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_GARRISONED: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_GARRISON_TARGET: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_GARRISON_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static OPEN_STEAL_DISPATCH: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static OPEN_BUNKER_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static OPEN_BUNKER_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static OPEN_NEUTRAL_PROBE: AtomicI64 = AtomicI64::new(0);
/// Neutral tech building type refs (oil, machine shop, hospital,
/// airport, bridge hut) resolved in start().
pub(crate) static TECH_TYPES: [AtomicI64; 5] = [const { AtomicI64::new(0) }; 5];
/// Crisis perception probe (allied-crisis round): scan truncation,
/// nearest visible enemy combat distance, own-building HP sum and
/// its loss since the previous probe sample.
pub(crate) static SCAN_OBJECTS: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCAN_TRUNCATED: AtomicI64 = AtomicI64::new(0);
pub(crate) static SCAN_TRUNC_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static ENEMY_MIN_DIST: AtomicI64 = AtomicI64::new(-1);
pub(crate) static ENEMY_NEAR_COUNT: AtomicI64 = AtomicI64::new(0);
pub(crate) static BLDG_COUNT_PREV: AtomicI64 = AtomicI64::new(-1);
/// Building-damage crisis channel: cumulative building HP-percent
/// damage (missing-HP growth + 100 per building lost), sampled
/// every 150 frames into an 8-slot ring for a 900-frame loss rate.
/// Cost-based enemy/defense power misreads both ways (19
/// conscripts read power 19 while killing a building; a 35-unit
/// infantry-heavy army reads defense 144 against 3 Apocs), but
/// buildings actually losing HP is ground truth the ratio gates
/// cannot argue with.
pub(crate) static DAMAGE_CUM: AtomicI64 = AtomicI64::new(0);
pub(crate) static DAMAGE_PREV_MISSING: AtomicI64 = AtomicI64::new(-1);
pub(crate) static DAMAGE_RING: [AtomicI64; 8] = [const { AtomicI64::new(-1) }; 8];
pub(crate) static DAMAGE_SAMPLE_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static DAMAGE_LOSS_900: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_DAMAGE_EVALS: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_DAMAGE_TRIGGERS: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEST_PLACEABLE: AtomicI64 = AtomicI64::new(0);
/// One-base-per-area / defense safety tier / AA floor counters
/// (2026-12-28): region rejects+abandons prove the yard-spacing
/// rule fired, def_cap/skips/frontier prove safety grading, and
/// aa_floor/pipeline/bypass/gun-skips prove the AA floor and cap.
pub(crate) static REGION_REJECT: AtomicI64 = AtomicI64::new(0);
pub(crate) static REGION_ABANDON: AtomicI64 = AtomicI64::new(0);
pub(crate) static REGION_MIN_D2: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEF_CAP: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEF_CAP_SKIPS: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEF_FRONTIER_ANCHOR: AtomicI64 = AtomicI64::new(0);
pub(crate) static LAST_THREAT_FRAME: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static AA_FLOOR: AtomicI64 = AtomicI64::new(0);
pub(crate) static AA_PIPELINE: AtomicI64 = AtomicI64::new(0);
pub(crate) static AA_STANDING_PREV: AtomicI64 = AtomicI64::new(0);
pub(crate) static AA_PIPELINE_SINCE: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static AA_FLOOR_BYPASS: AtomicI64 = AtomicI64::new(0);
pub(crate) static AA_GUN_SKIPS: AtomicI64 = AtomicI64::new(0);
/// Diagnostic overlay marker publishes (IronMarshalDiag).
pub(crate) static DIAG_PUB: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEST_UNVALIDATED: AtomicI64 = AtomicI64::new(0);
// Stage-4 rules audit counters.
pub(crate) static TYPE_UNRESOLVED: AtomicI64 = AtomicI64::new(0);
pub(crate) static WAVE_BLOCK_CORE: AtomicI64 = AtomicI64::new(0);
pub(crate) static WAVE_HELD: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_NOPACK: AtomicI64 = AtomicI64::new(0);
pub(crate) static CRISIS_COOLDOWN_BLOCK: AtomicI64 = AtomicI64::new(0);
pub(crate) static SHIPYARD_WATER_REJECTS: AtomicI64 = AtomicI64::new(0);
pub(crate) static NAVAL_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static SW_BUILDING_QUEUED: AtomicI64 = AtomicI64::new(0);
pub(crate) static REFUSED_OTHER: AtomicI64 = AtomicI64::new(0);
/// Stage-5 counters: shipyard gate blocks, naval capital/retreat,
/// GI deploy orders + deployed peak, support standoff orders.
pub(crate) static S5_SHIP_BLK_FRAME: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_SHIP_BLK_REF: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_SHIP_BLK_MONEY: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_NAVAL_CAPITAL: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_NAVAL_RETREAT: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_GI_DEPLOY: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_GI_UNDEPLOY: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_GI_DEPLOYED_MAX: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_STANDOFF: AtomicI64 = AtomicI64::new(0);
pub(crate) static S5_SUPPORT_SEEN: AtomicI64 = AtomicI64::new(0);
/// Rush-economy counters (s6 status line): harvester want/peak,
/// Yuri extra-harvester queues blocked, defense queues skipped
/// by lean cap, disc drain sorties, thief queues/dispatches.
pub(crate) static S6_HARV_WANT: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_HARV_PEAK: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_YURI_EXTRA_BLK: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_DEF_LEAN_SKIP: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_DISC_DRAIN: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_THIEF_Q: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_THIEF_DISP: AtomicI64 = AtomicI64::new(0);
pub(crate) static S6_THIEF_FRAME: AtomicI64 = AtomicI64::new(-99999);
pub(crate) static S5_GI_FRAME: AtomicI64 = AtomicI64::new(-100000);

pub(crate) fn me() -> House {
    House(ld(&ME))
}

pub(crate) fn on_map() -> Prop {
    Prop(ld(&ON_MAP) as i32)
}

pub(crate) fn tier() -> decision::Tier {
    // 4v4 variant: team seats use the hard parameter row
    // (cooldown 1500, hoard 48, reserve 30) at normal seat
    // difficulty -- parameters only, no economy/info advantage.
    if TEAM_HARD_PARAMS_ON && ld(&TIER) == 1 && ld(&ALLY_SEEN_MAX) > 0 {
        decision::tier_params(2)
    } else if WAVE_TEAM_HOLD_ON && ld(&TIER) == 1 && ld(&ALLY_SEEN_MAX) > 0 {
        // 4v4 waves feed: 7-11 waves/seat, enemy buildings_lost
        // ~0. Hold longer, launch bigger, keep more reserve.
        let mut t = decision::tier_params(1);
        t.wave_cooldown = 3900;
        t.attack_base = 24;
        t.reserve_percent = 40;
        t
    } else {
        decision::tier_params(ld(&TIER))
    }
}

pub(crate) fn mode() -> Mode {
    Mode::from_code(ld(&MODE))
}

// ---------------------------------------------------------------- Sides

pub(crate) struct Side {
    pub(crate) mcv: &'static str,
    pub(crate) yard: &'static str,
    pub(crate) power: &'static str,
    pub(crate) barracks: &'static str,
    pub(crate) refinery: &'static str,
    pub(crate) war_factory: &'static str,
    pub(crate) radar: &'static str,
    pub(crate) lab: &'static str,
    pub(crate) harvester: &'static str,
    pub(crate) infantry: &'static str,
    pub(crate) vehicle: &'static str,
    pub(crate) vehicle2: &'static str,
    pub(crate) anti_air: &'static str,
    pub(crate) defense: &'static str,
    pub(crate) aircraft: &'static str,
    pub(crate) hero: &'static str,
    pub(crate) engineer: &'static str,
    pub(crate) shipyard: &'static str,
    pub(crate) naval: &'static str,
    pub(crate) support: &'static str,
    pub(crate) infantry2: &'static str,
    pub(crate) naval2: &'static str,
    pub(crate) aa_defense: &'static str,
    pub(crate) depot: &'static str,
    /// Superweapon buildings + their [SuperWeaponTypes] section names.
    /// The engine/SDK surface already exists end to end (host
    /// `find` scope 8 `SuperWeapons` with Ready/ChargePercent props,
    /// order kind 19, SDK `Find::super_weapons` /
    /// `TypeRef::super_weapon` / `Order::launch_super_weapon`); the
    /// bot simply never built or fired one.
    pub(crate) super1: &'static str,
    pub(crate) super1_sw: &'static str,
    pub(crate) super2: &'static str,
    pub(crate) super2_sw: &'static str,
    pub(crate) fast_air: bool,
    /// Opening scout: attack dog (Soviet/Allied), brute (Yuri).
    pub(crate) scout: &'static str,
}

pub(crate) const SIDES: [Side; 3] = [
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
        hero: "TANY",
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
        // Yuri: YTNK is the Gatling Tank (AA-capable main
        // vehicle; LTNK Lasher as main + YTNK as AA ablated
        // harmful, Yuri Brutal alive -> defeated 39798). YGAT
        // does not resolve in this ruleset; the gatling main
        // mass is Yuri's AA arm.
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
        // Empty = no dedicated AA vehicle slot: YGAT does not
        // resolve in this ruleset (stage-4 probe logs it), and
        // aliasing YTNK would double-collect the gatling main
        // in collect_army (no dedup). Gatling mass is the AA arm.
        anti_air: "",
        defense: "YAPSYT",
        aircraft: "DISK",
        hero: "YURIPR",
        engineer: "YENGINEER",
        shipyard: "YAYARD",
        naval: "BSUB",
        support: "TELE",
        infantry2: "BRUTE",
        naval2: "BSUB",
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

pub(crate) const MCV: usize = 0;
pub(crate) const YARD: usize = 1;
pub(crate) const POWER: usize = 2;
pub(crate) const BARRACKS: usize = 3;
pub(crate) const REFINERY: usize = 4;
pub(crate) const WAR_FACTORY: usize = 5;
pub(crate) const RADAR: usize = 6;
pub(crate) const LAB: usize = 7;
pub(crate) const HARVESTER: usize = 8;
pub(crate) const INFANTRY: usize = 9;
pub(crate) const VEHICLE: usize = 10;
pub(crate) const VEHICLE2: usize = 11;
pub(crate) const DEFENSE: usize = 12;
pub(crate) const ANTI_AIR: usize = 13;
pub(crate) const AIRCRAFT: usize = 14;
pub(crate) const HERO: usize = 15;
pub(crate) const ENGINEER: usize = 16;
pub(crate) const SHIPYARD: usize = 17;
pub(crate) const NAVAL: usize = 18;
pub(crate) const SUPPORT: usize = 19;
pub(crate) const INFANTRY2: usize = 20;
pub(crate) const NAVAL2: usize = 21;
pub(crate) const AA_DEFENSE: usize = 22;
pub(crate) const DEPOT: usize = 23;
pub(crate) const SUPER1: usize = 24;
pub(crate) const SUPER2: usize = 25;
pub(crate) const SCOUT_UNIT: usize = 26;
pub(crate) const SLOTS: usize = 27;
// Rules table slot indices must mirror these constants.
const _: () = assert!(decision::SLOT_MCV == MCV && decision::SLOT_YARD == YARD);
const _: () = assert!(decision::SLOT_DEPOT == DEPOT && decision::SLOT_LAB == LAB);
const _: () = assert!(decision::RULE_SLOTS == SLOTS);
/// Resolved [SuperWeaponTypes] refs per side (super1, super2, chrono warp).
pub(crate) static SW_TYPES: [[AtomicI64; 3]; 3] = [const { [const { AtomicI64::new(0) }; 3] }; 3];

/// Build order: (slot, standing target). The second refinery is the
/// M5a expansion step; deeper expansion is M5b.
pub(crate) const BUILD_ORDER: [(usize, i64); 19] = [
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
pub(crate) const BUILD_ORDER_ALLIED: [(usize, i64); 19] = [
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

pub(crate) fn build_order() -> &'static [(usize, i64); 19] {
    if ld(&SIDE) == 1 {
        &BUILD_ORDER_ALLIED
    } else {
        &BUILD_ORDER
    }
}

pub(crate) static TYPES: [[AtomicI64; SLOTS]; 3] =
    [const { [const { AtomicI64::new(0) }; SLOTS] }; 3];

pub(crate) fn ty(slot: usize) -> TypeRef {
    let side = ld(&SIDE).max(0) as usize;
    TypeRef(ld(&TYPES[side][slot]))
}

// -------------------------------------------------------------- Searches

pub(crate) fn owned(house: House, ty: TypeRef) -> Techno {
    if ty.is_none() {
        return Techno(NO_HANDLE);
    }
    Techno(Find::objects().owned_by(house).of_type(ty).first())
}

pub(crate) fn side_of(house: House) -> Option<usize> {
    (0..SIDES.len()).find(|&side| {
        [MCV, YARD, INFANTRY, VEHICLE]
            .iter()
            .any(|&slot| !owned(house, TypeRef(ld(&TYPES[side][slot]))).is_none())
    })
}

/// Standing (on-map) count of one of the bot's types. The factory-held
/// off-map building is excluded by the OnMap filter.
pub(crate) fn count_standing(slot: usize) -> i64 {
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

pub(crate) fn collect(slot: usize, army: &mut [Techno], mut len: usize) -> usize {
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

/// Attack-move in 32-unit chunks: a single order caps at 64
/// units (SDK ORDER_UNITS) and collect_army now gathers up to
/// 128, so one big order silently left the tail idle (playtest:
/// only part of the army executed the move, the rest stood).
pub(crate) fn order_attack_move(units: &[Techno], cell: Cell) -> bool {
    let mut ok = false;
    for chunk in units.chunks(32) {
        if me().order(&Order::attack_move(chunk, cell)).is_ok() {
            ok = true;
        }
    }
    ok
}

pub(crate) fn army_size() -> i64 {
    count_standing(INFANTRY)
        + count_standing(INFANTRY2)
        + count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(ANTI_AIR)
        + count_standing(SUPPORT)
}

pub(crate) fn distance2(a: Cell, b: Cell) -> i64 {
    let dx = i64::from(a.x()) - i64::from(b.x());
    let dy = i64::from(a.y()) - i64::from(b.y());
    dx * dx + dy * dy
}

// ----------------------------------------------------------------- Start

pub(crate) fn start() {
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
            if name.is_empty() {
                continue;
            }
            if let Ok(found) = TypeRef::techno_type(name) {
                st(&TYPES[side][slot], found.0);
            } else {
                // Stage-4 rules audit probe: a side-table name the
                // engine rules do not resolve is a dead slot
                // (YGAT lesson). Log side/slot/name once at start.
                st(&TYPE_UNRESOLVED, ld(&TYPE_UNRESOLVED) + 1);
                Line::new()
                    .text("ironmarshal: type unresolved side ")
                    .num(side as i64)
                    .text(" slot ")
                    .num(slot as i64)
                    .text(" name ")
                    .text(name)
                    .log();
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

pub(crate) fn on_refused(r: &EventRecord) {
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
    if r.house == ld(&ME)
        && r.value != 9
        && r.value != Command::LaunchSuperWeapon as i64
        && r.value != Command::PlaceReadyBuilding as i64
    {
        st(&REFUSED_OTHER, ld(&REFUSED_OTHER) + 1);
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
pub(crate) fn tick() {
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
        if count_standing(MCV) > 0 {
            deploy();
            return;
        }
        // Zombie seat (Allied brutal 27015: yard wiped 27-30k,
        // war/barracks/refinery/lab/radar still standing, army 12,
        // credits piling to 11752 -- tick() only called deploy(),
        // which has no MCV to deploy, so every surviving factory
        // idled and the seat died as buildings 0 / objects 0
        // limbo). Without a yard no new buildings can queue, but
        // existing factories still produce: train (replacement
        // MCV first when war+depot survive), defend with strategy
        // anchored on a surviving building, place any ready
        // building. Only when nothing productive stands is the
        // seat truly dead.
        if ZOMBIE_ON {
            let mut anchor = Cell(0);
            for slot in [WAR_FACTORY, BARRACKS, REFINERY, LAB, RADAR, DEPOT, POWER] {
                let b = owned(house, ty(slot));
                if !b.is_none() {
                    if let Ok(cell) = get(b, Prop::Cell).map(Cell) {
                        anchor = cell;
                        break;
                    }
                }
            }
            if anchor.0 != 0 {
                st(&ZOMBIE_VISITS, ld(&ZOMBIE_VISITS) + 1);
                st(&ZOMBIE_ANCHOR, anchor.0);
                if ld(&ZOMBIE_VISITS) == 1 {
                    Line::new()
                        .text("ironmarshal: zombie recovery anchor ")
                        .num(i64::from(anchor.x()))
                        .text(",")
                        .num(i64::from(anchor.y()))
                        .text(" war/bar/ref/lab/depot ")
                        .num(count_standing(WAR_FACTORY))
                        .text("/")
                        .num(count_standing(BARRACKS))
                        .text("/")
                        .num(count_standing(REFINERY))
                        .text("/")
                        .num(count_standing(LAB))
                        .text("/")
                        .num(count_standing(DEPOT))
                        .log();
                }
                train();
                if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0
                    || get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0
                {
                    build(anchor);
                }
                let visit = ld(&VISITS);
                st(&VISITS, visit + 1);
                // Ops throttle: zombie strategy every 4th visit
                // (Death1 seat stopped on ops budget at 53716
                // with every-2nd-visit strategy stacked on train).
                if visit % 4 == 3 && budget_left() > 200_000 {
                    strategy(anchor);
                }
                return;
            }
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
            let mut units = [Techno(NO_HANDLE); 96];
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
            let mut army = [Techno(NO_HANDLE); 96];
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
    if KIROV_DOC_ON {
        kirov_doc_tick(yard_cell);
        return;
    }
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

pub(crate) fn deploy() {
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
        // Deploy deadline: past a dozen tries the escort scatter
        // runs twice as often -- a packed MCV that cannot deploy
        // is the disadvantage loop's dead economy, so clearing
        // the footprint outranks keeping the escort formed.
        if tries % 6 == 4 || (tries >= 12 && tries % 3 == 1) {
            if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                let mut army = [Techno(NO_HANDLE); 96];
                let mut len = collect_army(&mut army);
                len = collect(HARVESTER, &mut army, len);
                len = collect(ENGINEER, &mut army, len);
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
                let radius = (6 + (tries / 9) * 6).min(42);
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
                st(&DEPLOY_FRAME, frame + radius * 30);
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

// ------------------------------------------------------------------ Text

pub(crate) struct Line {
    pub(crate) buf: [u8; 160],
    pub(crate) len: usize,
}

impl Line {
    pub(crate) fn new() -> Self {
        Self {
            buf: [0; 160],
            len: 0,
        }
    }

    pub(crate) fn text(mut self, text: &str) -> Self {
        let mut end = text.len().min(self.buf.len() - self.len);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[self.len..self.len + end].copy_from_slice(&text.as_bytes()[..end]);
        self.len += end;
        self
    }

    pub(crate) fn num(self, value: i64) -> Self {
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

    pub(crate) fn log(&self) {
        if let Ok(text) = core::str::from_utf8(&self.buf[..self.len]) {
            log(text);
        }
    }
}
