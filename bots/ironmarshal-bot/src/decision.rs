//! IronMarshal decision core: pure, deterministic, SDK-free.
//!
//! Everything in this module is integer arithmetic over plain counts and
//! distances, so the same core can later be ported to another adapter
//! (e.g. ra-arena) by replacing only the observation/order layer in
//! `lib.rs`. Weights live here, in one place, and are meant to be tuned
//! against bench results rather than scattered through the adapter.
//!
//! Design: docs/ironmarshal/AI-DESIGN.md (strategic / tactical / economy
//! layers, HFSM mode + utility scoring). M5a implements the strategic
//! mode machine and the economy rules; tactical micro (M5c) adds defend focus-fire utility and retreat rules; attack micro was ablated and rejected (see BENCH).

// ---------------------------------------------------------------- Weights

/// Base combat units that trigger an attack wave. The effective
/// threshold grows with the economy (see `attack_threshold`) so a rich
/// bot sends bigger waves instead of dribbling units out.
pub const ATTACK_THRESHOLD: i64 = 18;
/// Hard anti-hoard cap: at this many combat units the bot stops queueing
/// more combat units and must spend the army on an attack instead.
pub const HOARD_CAP: i64 = 36;
/// Minimum frames between attack waves (15 frames = 1 game second).
pub const WAVE_COOLDOWN: i64 = 1200;
/// Share of the army kept home as reserve during an attack wave, in
/// percent. The reserve is released when defending.
pub const RESERVE_PERCENT: i64 = 25;
/// Visible enemy combat units near the base that force Defend mode.
pub const THREAT_UNITS: i64 = 4;
/// Harvesters wanted per refinery, and the absolute cap.
pub const HARVESTERS_PER_REFINERY: i64 = 3;
pub const HARVESTER_CAP: i64 = 12;
/// Infantry kept in stock; beyond this the barracks idles so money goes
/// to vehicles and buildings.
pub const INFANTRY_CAP: i64 = 10;

// ------------------------------------------------------------------- HFSM

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Build up: economy first, army below the attack threshold.
    Develop,
    /// A wave is out (or due): spend the army, keep only the reserve.
    Attack,
    /// Visible enemy force near the base: everything fights at home.
    Defend,
}

impl Mode {
    pub const fn code(self) -> i64 {
        match self {
            Mode::Develop => 0,
            Mode::Attack => 1,
            Mode::Defend => 2,
        }
    }

    pub const fn from_code(code: i64) -> Mode {
        match code {
            1 => Mode::Attack,
            2 => Mode::Defend,
            _ => Mode::Develop,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Mode::Develop => "develop",
            Mode::Attack => "attack",
            Mode::Defend => "defend",
        }
    }
}

/// One strategic evaluation. `threat` is the count of visible enemy
/// combat units near the base; `wave_due` says the cooldown has elapsed.
/// Effective attack threshold: richer economy, bigger waves, capped so
/// the anti-hoard rule still bites.
pub fn attack_threshold(money: i64, refineries: i64) -> i64 {
    let rich = (money / 4000).clamp(0, 6);
    let grown = ((refineries - 1).max(0) * 2).min(6);
    (ATTACK_THRESHOLD + rich + grown).min(HOARD_CAP - 4)
}

pub fn next_mode(current: Mode, army: i64, threat: i64, wave_due: bool, threshold: i64) -> Mode {
    if threat >= THREAT_UNITS {
        return Mode::Defend;
    }
    match current {
        Mode::Defend => {
            // Threat cleared: fall back to whichever fits the army size.
            if army >= threshold && wave_due {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
        Mode::Develop => {
            if army >= threshold && wave_due {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
        Mode::Attack => {
            // Stay in Attack until the wave has actually been spent
            // (army back below the threshold); the adapter leaves Attack
            // by reporting the smaller army on the next evaluation.
            if army >= threshold {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
    }
}

/// Whether an attack wave should be ordered now.
pub fn should_attack(mode: Mode, army: i64, frames_since_wave: i64, threshold: i64) -> bool {
    mode == Mode::Attack && army >= threshold && frames_since_wave >= WAVE_COOLDOWN
}

/// Units to keep home out of `army` in the given mode.
pub fn reserve_count(mode: Mode, army: i64) -> i64 {
    match mode {
        Mode::Defend => 0,
        _ => army * RESERVE_PERCENT / 100,
    }
}

// ---------------------------------------------------------------- Economy

/// Harvesters wanted for the current refinery count.
pub fn harvester_target(refineries: i64) -> i64 {
    (refineries * HARVESTERS_PER_REFINERY).min(HARVESTER_CAP)
}

/// Anti-hoard rule for combat production: never queue combat units past
/// the cap; the money and the exit space are worth more than a bigger
/// parked army.
pub fn may_train_combat(army: i64) -> bool {
    army < HOARD_CAP
}

/// Next build-order step: the first entry whose standing count is below
/// its target. (Low power is handled by the adapter queueing a power
/// plant ahead of the order.)
pub fn next_build(counts: &[i64], targets: &[i64]) -> Option<usize> {
    counts
        .iter()
        .zip(targets.iter())
        .position(|(have, want)| have < want)
}

// ---------------------------------------------------------------- Utility

/// Utility of attacking a visible enemy building: nearer and weaker is
/// better. `kind_bonus` lets the adapter value refineries/power/production
/// above generic buildings when it can tell them apart.
pub fn target_utility(dist2: i64, health_percent: i64, kind_bonus: i64) -> i64 {
    kind_bonus * 10_000 - dist2 - health_percent * 10
}

// ------------------------------------------------------------- Composition

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VehiclePick {
    Main,
    Advanced,
    AntiAir,
}

/// Counter-composition from *visible* enemy counts: enemy aircraft pull
/// anti-air vehicles into the queue, a vehicle-heavy enemy pulls
/// advanced armor once the lab stands, otherwise main armor. Ratios are
/// utility-style: keep anti-air near one per three visible aircraft
/// (minimum two once any aircraft is seen), advanced near half of main.
pub fn pick_vehicle(
    enemy_air: i64,
    enemy_vehicles: i64,
    own_anti_air: i64,
    own_main: i64,
    own_advanced: i64,
    lab: bool,
    money: i64,
) -> VehiclePick {
    let want_aa = if enemy_air > 0 {
        (enemy_air / 3 + 2).min(8)
    } else {
        0
    };
    if own_anti_air < want_aa {
        return VehiclePick::AntiAir;
    }
    if lab && money >= 2000 && own_advanced * 2 < own_main.max(4) {
        return VehiclePick::Advanced;
    }
    if enemy_vehicles >= 8 && lab && money >= 2000 && own_advanced < own_main {
        return VehiclePick::Advanced;
    }
    VehiclePick::Main
}

/// Infantry cap grows when visible enemy infantry is numerous (cheap
/// bodies to trade) and shrinks against vehicle-heavy enemies.
pub fn infantry_cap(enemy_infantry: i64, enemy_vehicles: i64) -> i64 {
    if enemy_infantry >= 10 {
        INFANTRY_CAP + 8
    } else if enemy_vehicles >= 10 {
        INFANTRY_CAP / 2
    } else {
        INFANTRY_CAP
    }
}

// --------------------------------------------------------------- Expansion

/// Utility of a refinery/expansion anchor: ore density around it is
/// worth most, distance from the yard and visible threat subtract.
pub fn expansion_utility(ore_cells: i64, dist2_to_yard: i64, threat: i64) -> i64 {
    ore_cells * 400 - dist2_to_yard - threat * 2000
}

/// Surplus spending: when money piles up past what unit queues can
/// absorb, convert it into production/economy buildings. Returns a
/// build-order slot kind code the adapter maps to a type:
/// 0 none, 1 refinery, 2 war factory, 3 barracks, 4 defense, 5 power.
pub fn surplus_build(money: i64, refineries: i64, war_factories: i64, defenses: i64) -> i64 {
    if money < 6000 {
        return 0;
    }
    if refineries < 4 {
        1
    } else if war_factories < 4 {
        2
    } else if defenses < 8 {
        4
    } else {
        5
    }
}

// ---------------------------------------------------------- Tactical (M5c)

/// Health percent below which a combat vehicle breaks off to the rally
/// point instead of trading to death; it rejoins once repaired/healed
/// past `RECOVER_HP` or after the retreat timeout in the adapter.
pub const RETREAT_HP: i64 = 25;
pub const RECOVER_HP: i64 = 70;
/// Focus-fire utility: value and threat first, then finishing wounded
/// targets, then distance from the wave centroid. `kind_bonus` is the
/// adapter's building valuation (production/power/defense above generic);
/// `category_bonus` values combat units above buildings when both are in
/// range, because killing shooters first cuts incoming damage.
pub fn focus_utility(
    category_bonus: i64,
    kind_bonus: i64,
    health_percent: i64,
    dist2_to_centroid: i64,
) -> i64 {
    category_bonus * 10_000 + kind_bonus * 10_000 - health_percent * 40 - dist2_to_centroid
}

// ------------------------------------------------------- Playbook (M5e-1)
// Spec: docs/ironmarshal/TACTICS-RESEARCH.md 2.1/2.2 + guardrails.
// Playbook squads are independent of the main wave: they never split
// the attack-move deathball (M5c ablation lesson).

/// Harass squad size cap, share of army cap (percent), time limit,
/// cooldown and per-match cap (guardrails 3/4/5).
pub const HARASS_MAX_UNITS: i64 = 6;
pub const HARASS_ARMY_PERCENT: i64 = 20;
pub const HARASS_TIME_LIMIT: i64 = 900;
pub const HARASS_COOLDOWN: i64 = 2700;
pub const HARASS_MAX_PER_MATCH: i64 = 6;
/// Enemy intel memory validity (frames); older intel is unknown.
pub const INTEL_VALID_FRAMES: i64 = 2700;
/// Air strike: wing cap, cooldown, per-match cap, HP-loss abort.
pub const AIR_MAX_UNITS: i64 = 4;
pub const AIR_COOLDOWN: i64 = 1800;
pub const AIR_MAX_PER_MATCH: i64 = 8;
pub const AIR_ABORT_HP_LOSS_PERCENT: i64 = 25;

/// Harass utility gate: squad is at most 20% of the army, the reserve
/// (>=25% of army) stays home, intel is fresh, at least two enemy
/// harvesters were seen (or a naked refinery), and expected kill value
/// (harvester cost + mining pause, adapter-estimated) beats expected
/// loss by the 1.5 conservative factor. Unknown intel = no play.
pub fn harass_eligible(
    army: i64,
    squad: i64,
    intel_age_frames: i64,
    enemy_harvesters_seen: i64,
    naked_refinery: bool,
    expected_kill_value: i64,
    expected_loss_value: i64,
) -> bool {
    army >= 32
        && squad >= 3
        && squad <= HARASS_MAX_UNITS
        && squad * 100 <= army * HARASS_ARMY_PERCENT
        && army - squad >= army * RESERVE_PERCENT / 100
        && intel_age_frames <= INTEL_VALID_FRAMES
        && (enemy_harvesters_seen >= 2 || naked_refinery)
        && expected_kill_value * 2 > expected_loss_value * 3
}

/// Harass exit: time limit, half the squad lost, or visible guard
/// strength above 1.2x the squad.
pub fn harass_should_exit(
    elapsed: i64,
    squad_start: i64,
    squad_alive: i64,
    guard_units: i64,
) -> bool {
    elapsed >= HARASS_TIME_LIMIT
        || squad_alive * 2 <= squad_start
        || guard_units * 10 > squad_alive * 12
}

/// Air-strike utility gate: target value at least half the wing cost,
/// expected AA damage under 30% of wing HP, intel fresh.
pub fn air_eligible(
    wing: i64,
    intel_age_frames: i64,
    target_value: i64,
    wing_cost: i64,
    expected_aa_damage_percent: i64,
) -> bool {
    wing >= 2
        && wing <= AIR_MAX_UNITS
        && intel_age_frames <= INTEL_VALID_FRAMES
        && target_value * 2 >= wing_cost
        && expected_aa_damage_percent < 30
}

/// Air return: ammo spent, HP loss past abort threshold, or target gone.
pub fn air_should_return(ammo_left: i64, hp_loss_percent: i64, target_alive: bool) -> bool {
    ammo_left <= 0 || hp_loss_percent > AIR_ABORT_HP_LOSS_PERCENT || !target_alive
}

// ------------------------------------------------- Influence map (M5d)
// Spec: docs/ironmarshal/AI-DESIGN.md M5d + squad/theater section;
// TACTICS-RESEARCH influence-map section. Integer only.

/// Combat power of one unit: cost scaled by remaining health and a
/// counter percent (100 = neutral). Returned in hundreds of credits.
pub fn unit_power(cost: i64, health_percent: i64, counter_percent: i64) -> i64 {
    cost.max(0) / 100 * health_percent.clamp(0, 100) / 100 * counter_percent.max(0) / 100
}

/// Intel influence decays linearly to zero at the validity horizon.
pub fn decayed_power(power: i64, age_frames: i64) -> i64 {
    if age_frames >= INTEL_VALID_FRAMES {
        0
    } else {
        power * (INTEL_VALID_FRAMES - age_frames.max(0)) / INTEL_VALID_FRAMES
    }
}

/// Theater (sector) count by utility: small maps / small armies stay
/// one sector (M5c piecemeal lesson); large maps with a real army
/// split, and the count merges back when the army shrinks.
pub fn sector_count(map_span_cells: i64, army: i64, ore_points: i64) -> i64 {
    if map_span_cells < 90 || army < 24 {
        1
    } else if map_span_cells >= 140 && army >= 36 && ore_points >= 3 {
        4
    } else {
        2
    }
}

/// ETA estimate in frames from distance and a speed percent
/// (type Speed, 100 = nominal). Congestion wait from the engine
/// bottleneck read is added by the caller.
pub fn eta_frames(dist_cells: i64, speed_percent: i64) -> i64 {
    dist_cells.max(0) * 45 * 100 / speed_percent.max(25)
}

/// Harass target selection by influence: the squad must locally
/// out-power the decayed enemy influence at the intel cell.
pub fn harass_im_ok(squad_power: i64, enemy_influence: i64) -> bool {
    squad_power > enemy_influence * 5 / 4
}

// ------------------------------------------------------- Crisis (M5d)

/// Relocate gate: visible enemy power near the yard overwhelms local
/// defense by 1.5x, the enemy arrives before our reserve can, the
/// yard is still worth saving (not already nearly dead is NOT
/// required -- relocate early, before low HP), and a safe
/// destination exists. Expected loss (yard + nearby buildings)
/// must beat relocation cost by the conservative factor.
pub fn crisis_relocate(
    enemy_power_near: i64,
    own_defense_power: i64,
    enemy_eta: i64,
    reserve_eta: i64,
    expected_loss: i64,
    relocate_cost: i64,
    safe_destination: bool,
    frame: i64,
    already_relocated: i64,
) -> bool {
    frame > 6000
        && already_relocated < 2
        && safe_destination
        && enemy_power_near >= 60
        && enemy_power_near * 2 > own_defense_power * 3
        && enemy_eta < reserve_eta
        && expected_loss * 2 > relocate_cost * 3
}
