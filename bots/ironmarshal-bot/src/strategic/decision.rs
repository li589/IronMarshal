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
pub const HOARD_CAP: i64 = 46;
/// Minimum frames between attack waves (15 frames = 1 game second).
/// Bot-hardening: 1200 let a second wave commit the reserve before the
/// first wave's outcome was known (amazon seed7: waves at 8955/10155,
/// home empty for the counterattack); 2100 forces a rebuild interval.
pub const WAVE_COOLDOWN: i64 = 1950;
/// Share of the army kept home as reserve during an attack wave, in
/// percent. The reserve is released when defending. Bot-hardening
/// 25 -> 35: a 5-unit reserve could not hold the counterattack that
/// follows a lost wave.
pub const RESERVE_PERCENT: i64 = 32;
/// Visible enemy combat units near the base that force Defend mode.
pub const THREAT_UNITS: i64 = 4;
/// Harvesters wanted per refinery, and the absolute cap.
pub const HARVESTERS_PER_REFINERY: i64 = 3;
pub const HARVESTER_CAP: i64 = 18;
/// Infantry kept in stock; beyond this the barracks idles so money goes
/// to vehicles and buildings.
pub const INFANTRY_CAP: i64 = 10;

// ------------------------------------------------------------ Bot tiers
// Difficulty tiers (AI-DESIGN "Bot 分级"): the seat house Difficulty
// (0 easy / 1 normal / 2 hard) selects one parameter row. Tiers only
// tune decision parameters -- no money, no fog cheat, no production
// rule changes; bot_audit stays all zero on every tier. Normal is
// exactly the pre-tier parameter set, so normal matches reproduce the
// M5f baseline item for item. Hard doubles as the "Marshal" tier
// (plan A in AI-DESIGN: single file, room difficulty is the input).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tier {
    /// Engine difficulty code this row was selected by (0/1/2).
    pub code: i64,
    pub attack_base: i64,
    pub hoard_cap: i64,
    pub wave_cooldown: i64,
    pub reserve_percent: i64,
    pub harvesters_per_refinery: i64,
    pub harvester_cap: i64,
    pub infantry_cap: i64,
    /// Playbook squads (harass/air/ambush/dual/wei-jiu/hero/kite/lure).
    pub playbook: bool,
    /// Minimum army before a harass squad may launch.
    pub harass_min_army: i64,
    /// Influence factor for harass: squad power must beat decayed
    /// enemy influence by num/den.
    pub harass_im_num: i64,
    pub harass_im_den: i64,
    /// Money gate for advanced-armor composition picks.
    pub advanced_money_gate: i64,
    /// Surplus-money building conversion threshold.
    pub surplus_money: i64,
    /// Production queue depth kept per factory. Stage5 ablated
    /// 3 and 4: amazon1 spent 78671->104200 / waves 1->3 at 3, but
    /// Death1 49757->42431 (3) / 40271 (4) -- crisis seats need
    /// the deep queue. Keep 5.
    pub queue_cap: i64,
    /// Air production gates (money / army).
    pub air_money: i64,
    pub air_army: i64,
    /// Hero queue gates (money / army).
    pub hero_money: i64,
    pub hero_army: i64,
    /// Adapter cadence: act only every Nth visit (easy reacts slower).
    pub visit_divisor: i64,
    /// Adapter cadence: build and strategy both run every visit
    /// instead of alternating (hard reacts faster).
    pub both_jobs: bool,
}

pub fn tier_params(difficulty: i64) -> Tier {
    match difficulty {
        // Easy: later, smaller waves; slower economy and reaction;
        // no playbook. A sparring partner a new player can beat.
        0 => Tier {
            code: 0,
            attack_base: 24,
            hoard_cap: 36,
            wave_cooldown: 2400,
            reserve_percent: 35,
            harvesters_per_refinery: 2,
            harvester_cap: 8,
            infantry_cap: 6,
            playbook: false,
            harass_min_army: 40,
            harass_im_num: 3,
            harass_im_den: 2,
            advanced_money_gate: 3000,
            surplus_money: 9000,
            queue_cap: 4,
            air_money: 4000,
            air_army: 24,
            hero_money: 3500,
            hero_army: 20,
            visit_divisor: 2,
            both_jobs: false,
        },
        // Hard (= Marshal, plan A): earlier waves, faster tempo,
        // playbook all on with relaxed harass gates, aggressive
        // composition. Guardrails (reserve/occupation/caps) unchanged.
        2 => Tier {
            code: 2,
            attack_base: 18,
            hoard_cap: 48,
            wave_cooldown: 1500,
            reserve_percent: 30,
            harvesters_per_refinery: 3,
            harvester_cap: 18,
            infantry_cap: 10,
            playbook: true,
            harass_min_army: 22,
            harass_im_num: 1,
            harass_im_den: 1,
            advanced_money_gate: 2000,
            surplus_money: 3500,
            queue_cap: 5,
            air_money: 2000,
            air_army: 14,
            hero_money: 2000,
            hero_army: 14,
            visit_divisor: 1,
            both_jobs: false,
        },
        // Normal: the pre-tier parameter set, unchanged.
        _ => Tier {
            code: 1,
            attack_base: ATTACK_THRESHOLD,
            hoard_cap: HOARD_CAP,
            wave_cooldown: WAVE_COOLDOWN,
            reserve_percent: RESERVE_PERCENT,
            harvesters_per_refinery: HARVESTERS_PER_REFINERY,
            harvester_cap: HARVESTER_CAP,
            infantry_cap: INFANTRY_CAP,
            playbook: true,
            harass_min_army: 26,
            harass_im_num: 1,
            harass_im_den: 1,
            advanced_money_gate: 2000,
            surplus_money: 3500,
            queue_cap: 5,
            air_money: 2000,
            air_army: 14,
            hero_money: 2500,
            hero_army: 16,
            visit_divisor: 1,
            both_jobs: false,
        },
    }
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self.code {
            0 => "easy",
            2 => "hard",
            _ => "normal",
        }
    }

    pub fn attack_threshold(self, money: i64, refineries: i64) -> i64 {
        let rich = (money / 4000).clamp(0, 6);
        let grown = ((refineries - 1).max(0) * 2).min(6);
        (self.attack_base + rich + grown).min(self.hoard_cap - 4)
    }

    pub fn should_attack(
        self,
        mode: Mode,
        army: i64,
        frames_since_wave: i64,
        threshold: i64,
    ) -> bool {
        mode == Mode::Attack && army >= threshold && frames_since_wave >= self.wave_cooldown
    }

    pub fn reserve_count(self, mode: Mode, army: i64) -> i64 {
        match mode {
            Mode::Defend => 0,
            _ => army * self.reserve_percent / 100,
        }
    }

    pub fn harvester_target(self, refineries: i64) -> i64 {
        (refineries * self.harvesters_per_refinery).min(self.harvester_cap)
    }

    /// Side-aware harvester target. Ablated bot-hardening: Allied
    /// 2 chrono miners/refinery starved income (harvesters 3 for 2
    /// refineries, money 0, waves unreplaceable) -- teleport saves
    /// the return trip, not mining time. All sides keep 3/refinery;
    /// the Allied fix that mattered was the AMRADR radar type.
    pub fn harvester_target_side(self, _side: i64, refineries: i64) -> i64 {
        self.harvester_target(refineries)
    }

    /// Rush-economy balance (Logan 2026-12-29): harvesters are
    /// not free income -- each one is a tank not built. Base 2
    /// per refinery while the army is still forming, 3 once the
    /// ore network is claimed (refineries >= 3 or a second yard
    /// holds territory), 4 only with surplus cash to convert.
    /// Hard cap 4 per refinery and 14 total (was flat 3/refinery
    /// cap 18: refinery target 5 wanted 15 harvesters).
    pub fn harvester_target_balanced(
        self,
        refineries: i64,
        yards: i64,
        money: i64,
        army: i64,
    ) -> i64 {
        if refineries <= 0 {
            return 0;
        }
        // v2: 2/refinery starved every brutal cell (sov 20329,
        // Death1 35467); base stays 3, balance is the caps.
        let mut per = 3;
        if yards >= 2 && money >= 2500 && army >= 18 {
            per = 4;
        }
        (refineries * per).min(4 * refineries).min(14)
    }

    pub fn may_train_combat(self, army: i64) -> bool {
        army < self.hoard_cap
    }

    pub fn infantry_cap(self, enemy_infantry: i64, enemy_vehicles: i64) -> i64 {
        if enemy_infantry >= 10 {
            self.infantry_cap + 8
        } else if enemy_vehicles >= 10 {
            self.infantry_cap / 2
        } else {
            self.infantry_cap
        }
    }

    /// Surplus spending: convert piled-up money into buildings.
    /// Slot kind code: 0 none, 1 refinery, 2 war factory,
    /// 3 barracks, 4 defense, 5 power.
    pub fn surplus_build(
        self,
        money: i64,
        refineries: i64,
        war_factories: i64,
        defenses: i64,
        defense_cap: i64,
    ) -> i64 {
        if money < self.surplus_money {
            return 0;
        }
        if refineries < 6 {
            1
        } else if war_factories < 6 {
            2
        } else if defenses < defense_cap.min(10) {
            4
        } else if defense_cap < 10 && war_factories < 8 {
            // Interior/safe seat: surplus goes to vehicle
            // production speed (troops), not more static defense.
            2
        } else {
            5
        }
    }

    pub fn harass_im_ok(self, squad_power: i64, enemy_influence: i64) -> bool {
        squad_power * self.harass_im_den > enemy_influence * self.harass_im_num
    }
}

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

// ---------------------------------------------------------------- Economy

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

/// AA troop floor/cap: once any air is expected (adapter passes
/// eff_air >= 1 after radar) keep at least 2 AA-capable units
/// standing+queued. Remembered/visible air scales two-thirds of a
/// unit per aircraft up to a hard cap of 12, so a real Kirov group
/// (8+ air) pulls a proportional AA arm instead of stopping at 4.
/// (Yuri note: YTNK is the Gatling Tank and LTNK the Lasher; the
/// side table had YTNK as main vehicle and a non-existent YGAT as
/// anti-air, so Yuri queued zero AA all match.) AA guns are capped
/// separately in the adapter -- troops move with the army, guns do
/// not.
pub fn aa_want(enemy_air: i64, side: i64) -> i64 {
    if enemy_air <= 0 {
        return 0;
    }
    let _ = side;
    (enemy_air * 2 / 3 + 2).clamp(2, 12)
}

/// Defense safety grading (2026-12-28): static-defense target
/// cap by how exposed the seat is. Frontline (contact, multi-
/// house convergence, or remembered enemy base within 45 cells)
/// keeps the full 8; a safe/interior seat (no threat for 9000
/// frames, enemy intel far or unknown, nearest other start
/// beyond 40) caps at 2 and spends on troops/economy instead;
/// everything else is contested at 4. Nearest-start alone cannot
/// grade amazon (33 to an empty start, enemy ~74 away), so it
/// only gates the safe tier, never forces frontline.
pub fn defense_cap(
    nearest_start: i64,
    intel_dist: i64,
    threat: i64,
    power_near: i64,
    houses_near: i64,
    frames_since_threat: i64,
) -> i64 {
    if threat >= 6 || power_near >= 32 || houses_near >= 2 || (0..=45).contains(&intel_dist) {
        8
    } else if threat == 0
        && power_near == 0
        && houses_near < 2
        && frames_since_threat >= 9000
        && (intel_dist < 0 || intel_dist > 60)
        && nearest_start > 40
    {
        2
    } else {
        4
    }
}

/// One base per area (2026-12-28): an expansion yard must land
/// at least 24 cells from every standing own yard, so a second
/// MCV claims a new area instead of annexing the first
/// expansion (amazon seed7: yards at 95,70 and 105,60, ~14
/// cells apart). Crisis relocation is exempt -- survival first.
pub const YARD_REGION_MIN_DIST2: i64 = 24 * 24;

pub fn yard_region_ok(min_dist2_to_yards: i64) -> bool {
    min_dist2_to_yards >= YARD_REGION_MIN_DIST2
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VehiclePick {
    Main,
    Advanced,
    AntiAir,
    Support,
}

/// Counter-composition from *visible* enemy counts: enemy aircraft pull
/// anti-air vehicles into the queue, a vehicle-heavy enemy pulls
/// advanced armor once the lab stands, otherwise main armor. Ratios are
/// utility-style: keep anti-air near one per three visible aircraft
/// (minimum two once any aircraft is seen), advanced near half of main.
pub fn pick_vehicle(
    tier: Tier,
    side: i64,
    enemy_air: i64,
    enemy_vehicles: i64,
    enemy_infantry: i64,
    own_anti_air: i64,
    own_main: i64,
    own_advanced: i64,
    own_support: i64,
    lab: bool,
    money: i64,
    aa_floor_on: bool,
) -> VehiclePick {
    // Bot-hardening AA discipline: the combined-arms ratio fielded
    // AA as 13-27 of 32-60 queued vehicles across amazon seeds --
    // AA died in waves and its replacement priority starved main
    // armor (veh 0-6 standing, infantry-heavy waves). Standing
    // floor is now 2 (adapter passes eff_air >= 1 after radar);
    // remembered air scales AA at 1 per 4 aircraft, cap 6, and
    // the main core (12) is rebuilt before AA beyond the floor
    // unless a real air group (>= 6) is remembered.
    let mut want_aa = if aa_floor_on {
        aa_want(enemy_air, side)
    } else if enemy_air > 0 {
        (enemy_air / 4 + 2).min(4)
    } else {
        0
    };
    // Comprehensive-plan phase 1 (SIMPLE_SUGGEST A1): the old
    // `own_main < 12 && own_anti_air >= 2 && enemy_air < 6` early
    // return of Main made Support/Advanced unreachable whenever
    // the main core stayed under 12 -- Allied main peaked at 10
    // vs Brutal, so Prism/Mirage stayed 0 for whole matches even
    // after the lab stood. Cap AA at the floor of 2 until the
    // core exists (or a real air group >= 6 is remembered) and
    // fall through to the support/advanced ratios, which carry
    // their own main floors (support >= 6, advanced 1-per-3/2).
    if own_main < 12 && enemy_air < 6 {
        if lab {
            want_aa = want_aa.min(2);
        } else if own_anti_air >= 2 {
            // Pre-lab keep the old core-first discipline: v1
            // fallthrough queued 7 V3 before frame 15016 in
            // every Soviet cell (standing-only support count
            // re-queued the ratio each visit) and regressed
            // amazon/Death1. Allied Prism/Mirage and Yuri
            // advanced are lab-gated anyway.
            return VehiclePick::Main;
        }
    }
    if own_anti_air < want_aa {
        return VehiclePick::AntiAir;
    }
    // Support arm (V3 / Mirage / Magnetron): ~1 per 6 main-line
    // vehicles once radar stands, so sieges and mind-control screens
    // are not answered by main tanks alone.
    // Allied Mirage screen denser (1 per 4): Grizzly loses the open
    // trade to Rhino, Mirage/GGI/Prism are the equalizers.
    // Gap-filling (War of Doctrines lesson): an infantry-heavy enemy
    // pulls the support arm (splash / screen) forward instead of
    // more main armor into the same counter.
    if enemy_infantry >= 10 && own_main >= 8 && own_support * 4 < own_main {
        return VehiclePick::Support;
    }
    let support_div = if side == 1 { 4 } else { 6 };
    // Soviet V3 money gate removed (stage5 diagnosis): credits pin
    // near zero once production runs, so money >= 1200 and main >= 8
    // never aligned and support stayed 0 all match (amazon1/7,
    // Death1 combined lines). Same lesson as air/naval gates: the
    // ratio + main-core floor is the discipline, not a money pile.
    let support_money = if side == 2 { 1200 } else { 0 };
    // Main floor 8 also never held (veh peaked 7 on amazon): Soviet
    // floor 6 so one V3 joins before the first wave core dies.
    let support_main = if side == 2 { 8 } else { 6 };
    if money >= support_money && own_main >= support_main && own_support * support_div < own_main {
        return VehiclePick::Support;
    }
    // Allied advanced (Prism) is fragile and dear: 1 per 3 main
    // instead of 1 per 2, money stays in Grizzly mass. But the
    // 2000 money gate meant Prism never queued at all (ally seed13:
    // money pinned under 1100, veh2 0 all match after the lab) --
    // Allied gate is 0 (allied-lab round) so the lab changes the army.
    let adv_div = if side == 1 { 3 } else { 2 };
    // Soviet Apoc same diagnosis (stage5): veh2 0 all match on
    // amazon1/7 and Death1 -- money >= 2000 never aligns with a
    // standing lab. Gate 0; lab + 1-per-2-main ratio is discipline.
    let adv_gate = if side == 1 {
        0
    } else if side == 0 {
        0
    } else {
        tier.advanced_money_gate
    };
    if lab && money >= adv_gate && own_advanced * adv_div < own_main.max(4) {
        return VehiclePick::Advanced;
    }
    if enemy_vehicles >= 8 && lab && money >= adv_gate && own_advanced < own_main {
        return VehiclePick::Advanced;
    }
    VehiclePick::Main
}

// --------------------------------------------------------------- Expansion

/// Utility of a refinery/expansion anchor: ore density around it is
/// worth most, distance from the yard and visible threat subtract.
pub fn expansion_utility(ore_cells: i64, dist2_to_yard: i64, threat: i64) -> i64 {
    ore_cells * 400 - dist2_to_yard - threat * 2000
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
pub const HARASS_TIME_LIMIT: i64 = 1200;
pub const HARASS_COOLDOWN: i64 = 1800;
pub const HARASS_MAX_PER_MATCH: i64 = 8;
/// Enemy intel memory validity (frames); older intel is unknown.
pub const INTEL_VALID_FRAMES: i64 = 2700;
/// Air strike: wing cap, cooldown, per-match cap, HP-loss abort.
pub const AIR_MAX_UNITS: i64 = 6;
pub const AIR_COOLDOWN: i64 = 1800;
pub const AIR_MAX_PER_MATCH: i64 = 8;
pub const AIR_ABORT_HP_LOSS_PERCENT: i64 = 25;

/// Harass utility gate: squad is at most 20% of the army, the reserve
/// (>=25% of army) stays home, intel is fresh, at least two enemy
/// harvesters were seen (or a naked refinery), and expected kill value
/// (harvester cost + mining pause, adapter-estimated) beats expected
/// loss by the 1.5 conservative factor. Unknown intel = no play.
pub fn harass_eligible(
    tier: Tier,
    army: i64,
    squad: i64,
    intel_age_frames: i64,
    enemy_harvesters_seen: i64,
    naked_refinery: bool,
    expected_kill_value: i64,
    expected_loss_value: i64,
) -> bool {
    army >= tier.harass_min_army
        && squad >= 3
        && squad <= HARASS_MAX_UNITS
        && squad * 100 <= army * HARASS_ARMY_PERCENT
        && army - squad >= army * tier.reserve_percent / 100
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
    if map_span_cells < 70 || army < 20 {
        1
    } else if map_span_cells >= 110 && army >= 32 && ore_points >= 2 {
        4
    } else {
        2
    }
}

/// Multi-front scheduling (RA3-style simultaneous pressure): how many
/// offensive lines may be active at once. One sector / small army =
/// main wave + one side line (piecemeal lesson); two sectors = three
/// lines; a large army on a split map may run four. The reserve and
/// the 40% playbook occupation cap still bind every launch, so lines
/// cannot thin the army into separately-defeated packets.
pub fn front_cap(army: i64, sectors: i64) -> i64 {
    if army < 20 || sectors <= 1 {
        2
    } else if army >= 36 && sectors >= 4 {
        4
    } else {
        3
    }
}

/// Combined side-line occupation gate: side squads together stay
/// within PLAYBOOK_OCCUPY_PERCENT and the reserve stays home.
pub fn occupation_ok(army: i64, occupied: i64, adding: i64, reserve_percent: i64) -> bool {
    army > 0
        && (occupied + adding) * 100 <= army * PLAYBOOK_OCCUPY_PERCENT
        && army - occupied - adding >= army * reserve_percent.max(25) / 100
}

/// Sector index of a target relative to the yard (quadrant split;
/// merges to sector 0 when the theater is one sector).
pub fn sector_of(dx: i64, dy: i64, sectors: i64) -> i64 {
    if sectors <= 1 {
        0
    } else if sectors == 2 {
        i64::from(dx + dy >= 0)
    } else {
        i64::from(dx >= 0) + 2 * i64::from(dy >= 0)
    }
}

/// ETA estimate in frames from distance and a speed percent
/// (type Speed, 100 = nominal). Congestion wait from the engine
/// bottleneck read is added by the caller.
pub fn eta_frames(dist_cells: i64, speed_percent: i64) -> i64 {
    dist_cells.max(0) * 45 * 100 / speed_percent.max(25)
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
    overwhelmed_home: bool,
    doomed_convergence: bool,
) -> bool {
    frame > 4500
        && already_relocated < 2
        && safe_destination
        && enemy_power_near >= 32
        // Three-plus enemy houses already on the yard is a doomed
        // convergence whatever the current ratio reads (1v3 hard
        // frame 9015: enemy 34 vs defense 59, three houses, peak
        // 8 cells out -- defense collapsed to 21 within 1200
        // frames and the repack cell was occupied by then).
        && (doomed_convergence || enemy_power_near * 5 > own_defense_power * 6)
        // No reserve en route (reserve_eta == 0, whole army home but
        // overwhelmed) must not veto relocation; a 2x overmatch
        // relocates regardless of ETA arithmetic. Army home and
        // 1.5x overwhelmed relocates while the escort is intact
        // (1v3 hard: waiting for 2x meant triggering at defense 27
        // with the enemy already on the yard, MCV caught leaving).
        && (doomed_convergence
            || enemy_eta < reserve_eta
            || enemy_power_near > own_defense_power * 2
            || (overwhelmed_home && enemy_power_near * 2 > own_defense_power * 3))
        && expected_loss > relocate_cost
}

/// Doomed-yard bypass (4v4 audit 2026-12-27): defense 1 vs enemy
/// 39 with the yard at 33% still refused relocation -- the ETA /
/// expected-loss gates veto a yard that is already being killed.
/// When the enemy is on the yard, overwhelming, and the yard is
/// taking real damage (or defense is a quarter of the attack),
/// pack unconditionally; arithmetic about saving it is over.
pub fn doomed_yard_relocate(
    enemy_power_near: i64,
    own_defense_power: i64,
    yard_hp: i64,
    enemy_dist: i64,
    frame: i64,
    already_relocated: i64,
) -> bool {
    frame > 3000
        && already_relocated < 2
        && enemy_power_near >= 24
        && enemy_dist <= 30
        && ((yard_hp < 50 && enemy_power_near > own_defense_power * 2)
            || own_defense_power * 4 < enemy_power_near)
}

/// Building-damage crisis gate (allied-crisis round): sustained
/// building HP loss over the last 900 frames with an enemy
/// actually present near the yard relocates regardless of the
/// cost-power ratio. Diagnosis (amazon seed1 Allied vs Brutal):
/// 19 conscripts read enemy_power 19 (< the 32 eval gate) while
/// removing 104 building HP-percent and a building in 600
/// frames; later 3 Apocs read 44-59 against a cost-inflated
/// defense of 133-147 (infantry/AA counted at full cost against
/// armor), so every ratio gate held while the yard died at
/// ~17000 with credits unspent. Visible-enemy power also gives
/// no early warning: contact appears at 6-17 cells (sight
/// radius), so the 45-cell ring reads 0 until the base is
/// already under fire. Damage rate is the perception channel
/// that cannot be fooled by composition pricing. The enemy-
/// presence term keeps bot-initiated sells / far-expansion
/// damage from packing the yard on their own.
pub fn damage_crisis_relocate(
    loss_900: i64,
    enemy_power: i64,
    threat: i64,
    frame: i64,
    already_relocated: i64,
    side: i64,
) -> bool {
    // Allied only: the same gate ablated harmful on Soviet
    // (alive 40000 -> defeated 22254, packed at 9315 under a
    // holdable attack) and Yuri (alive -> 30580, deploy-stalled
    // at the destination) -- their armor/mind-control defense
    // pricing is honest enough that damage alone is not a
    // relocate signal; Allied Grizzly/IFV/GI cost-power is the
    // inflated read this channel exists to override.
    side == 1
        && frame > 4500
        && already_relocated < 2
        && loss_900 >= 80
        && (enemy_power >= 12 || threat >= 4)
}

/// Air-group crisis (Kirov rush): tanks cannot answer aircraft, so
/// the comparison is air power vs the AA arm only. Extracted as a
/// pure gate so the trigger is unit-testable without a live air
/// group; the adapter logs eval/trigger counters around it.
/// Playtest retune: only a real air group relocates the yard.
/// Three Kirovs (air_power 60) used to pass the old 52 gate and
/// pack a healthy base during an amazon all-brutal match; the MCV
/// then relocated twice and died. Require 4+ aircraft (air_power
/// 80+) and keep the 1.5x AA overmatch test so a defended base
/// fights instead of running. Second-relocation cooldown lives in
/// the adapter.
pub fn air_crisis_relocate(
    air_near: i64,
    air_power: i64,
    aa_defense: i64,
    frame: i64,
    already_relocated: i64,
) -> bool {
    frame > 3000
        && already_relocated < 2
        && air_near >= 4
        && air_power >= 80
        && air_power * 2 > aa_defense * 3
}

/// Wave composition gate: a wave whose striking arm is mostly
/// infantry/AA dies to armor and leaves nothing home (amazon seed7
/// wave 1: veh 7 / aa 1 / inf 12). Require a real tank core before
/// the army count alone may launch a wave.
pub fn wave_composition_ready(main_vehicles: i64, army: i64) -> bool {
    main_vehicles >= 14 && main_vehicles * 3 >= army
}

/// Combined-arms wave: a ready air wing (>= 2) substitutes for
/// part of the armor core -- the wave pins enemy AA while the
/// wing strikes, which is the multi-front timing the air line
/// exists for. Without this the Kirov drain delays armor
/// recovery, wave 3 slips past the bench horizon, and the slow
/// air front gate (ground front must be active) never opens:
/// a circular block (air-line v2 probe, amazon seed7).
pub fn wave_ready_with_air(main_vehicles: i64, army: i64, wing: i64) -> bool {
    wave_composition_ready(main_vehicles, army)
        || (wing >= 2 && main_vehicles >= 10 && main_vehicles * 3 >= army - 6)
}

/// Wave local-odds verdict (stage4): compare the send force
/// against visible enemy power + defense buildings near the
/// target. 0 = go, 1 = retarget to the outer ore/intel cell,
/// 2 = hold and keep gathering. A hoard-sized send (>= 36)
/// always goes -- holding forever loses to the production cap.
pub fn wave_local_verdict(own_power: i64, enemy_local: i64, send: i64) -> i64 {
    // Ablated tighter bands: 1.1x go / retarget band Death1
    // 49757 -> 47839 (held 1x). Only a near-2x local overmatch
    // holds; the wave otherwise trades as before.
    if enemy_local <= 0 || send >= 36 || enemy_local * 5 <= own_power * 9 {
        0
    } else {
        2
    }
}

// ---------------------------------------------------- Playbook (M5e-2)
// Spec: TACTICS-RESEARCH 2.4/2.5/2.7 + guardrails. Squad-level task
// scheduling only; squads keep attack-move cohesion, the deathball
// is never split into formation groups (M5c lesson).

/// Defensive ambush: wait limit, cooldown, per-match cap.
pub const AMBUSH_TIME_LIMIT: i64 = 1800;
pub const AMBUSH_COOLDOWN: i64 = 1800;
pub const AMBUSH_MAX_PER_MATCH: i64 = 4;
pub const AMBUSH_MAX_UNITS: i64 = 12;
/// Dual-route attack: time limit, cooldown, per-match cap, flank cap.
pub const DUAL_TIME_LIMIT: i64 = 1800;
pub const DUAL_COOLDOWN: i64 = 1800;
pub const DUAL_MAX_PER_MATCH: i64 = 5;
pub const DUAL_FLANK_PERCENT: i64 = 35;
/// Besiege-to-rescue (wei-jiu): time limit, cooldown, per-match cap.
pub const WEIJIU_TIME_LIMIT: i64 = 2700;
pub const WEIJIU_COOLDOWN: i64 = 2700;
pub const WEIJIU_MAX_PER_MATCH: i64 = 2;
/// Combined playbook occupation cap (percent of army); reserve >= 25%.
pub const PLAYBOOK_OCCUPY_PERCENT: i64 = 40;

/// Ambush gate: fresh intel on an approaching enemy, squad power at
/// least 1.2x the expected enemy vanguard, reserve stays home and
/// combined playbook occupation stays within the cap.
pub fn ambush_eligible(
    army: i64,
    squad: i64,
    occupied: i64,
    intel_age_frames: i64,
    squad_power: i64,
    enemy_vanguard_power: i64,
) -> bool {
    army >= 20
        && squad >= 4
        && squad <= AMBUSH_MAX_UNITS
        && (occupied + squad) * 100 <= army * PLAYBOOK_OCCUPY_PERCENT
        && army - occupied - squad >= army * RESERVE_PERCENT / 100
        && intel_age_frames <= INTEL_VALID_FRAMES
        && enemy_vanguard_power > 0
        && squad_power * 10 >= enemy_vanguard_power * 12
}

/// Ambush exit: wait timeout, half the squad lost, or the enemy
/// bypassed the ambush point (near the yard, far from the squad).
pub fn ambush_should_exit(
    elapsed: i64,
    squad_start: i64,
    squad_alive: i64,
    bypassed: bool,
) -> bool {
    elapsed >= AMBUSH_TIME_LIMIT || squad_alive * 2 <= squad_start || bypassed
}

/// Dual-route gate: total power ratio >= 1.4, flank <= 35% of the
/// army, main body alone at least 0.9 of enemy power, both routes
/// ETA-aligned within 450 frames, flank target intel fresh.
pub fn dual_eligible(
    army: i64,
    flank: i64,
    own_power: i64,
    flank_power: i64,
    enemy_power: i64,
    eta_main: i64,
    eta_flank: i64,
    intel_age_frames: i64,
) -> bool {
    army >= 20
        && flank >= 4
        && flank * 100 <= army * DUAL_FLANK_PERCENT
        // enemy_power is the LOCAL (intel-cell) influence, not the
        // whole visible enemy army: in 4v4 the total across four
        // houses made the old 1.4x gate unreachable, so dual never
        // fired in team games. An undefended flank (0) is the best
        // case, not a veto.
        && enemy_power >= 0
        && own_power >= enemy_power
        && (own_power - flank_power) * 10 >= enemy_power * 7
        && (eta_main - eta_flank).abs() <= 900
        && intel_age_frames <= INTEL_VALID_FRAMES * 2
}

/// Dual exit: time limit, half the flank lost, or flank meets a
/// stronger enemy (local ratio < 0.7).
pub fn dual_should_exit(
    elapsed: i64,
    flank_start: i64,
    flank_alive: i64,
    flank_power: i64,
    enemy_near_flank_power: i64,
) -> bool {
    elapsed >= DUAL_TIME_LIMIT
        || flank_alive * 2 <= flank_start
        || (enemy_near_flank_power > 0 && flank_power * 10 < enemy_near_flank_power * 7)
}

/// Besiege-to-rescue gate: exchange expected benefit beats defend
/// benefit by the 1.3 conservative factor; never gamble the MCV/yard.
pub fn weijiu_eligible(
    exchange_benefit: i64,
    defend_benefit: i64,
    mcv_at_risk: bool,
    intel_age_frames: i64,
) -> bool {
    !mcv_at_risk
        && intel_age_frames <= INTEL_VALID_FRAMES
        && defend_benefit > 0
        && exchange_benefit * 10 > defend_benefit * 13
}

/// Besiege exit: time limit without forcing recall, yard in danger,
/// or threat cleared (success handled by caller logging).
pub fn weijiu_should_exit(elapsed: i64, yard_hp_percent: i64, threat_cleared: bool) -> bool {
    elapsed >= WEIJIU_TIME_LIMIT || yard_hp_percent < 40 || threat_cleared
}

// ---------------------------------------------------- Playbook (M5e-3)
// Spec: TACTICS-RESEARCH 2.3/2.6/2.8 + guardrails. Squad-level only.

/// Hero: retreat below 40% HP, escort cap 15% of army, sortie cooldown.
pub const HERO_RETREAT_HP: i64 = 40;
pub const HERO_ESCORT_PERCENT: i64 = 15;
pub const HERO_COOLDOWN: i64 = 900;
pub const HERO_MAX_SORTIES: i64 = 6;
/// Kite: range advantage at least 2 cells, re-evaluate every 450.
pub const KITE_RANGE_ADVANTAGE: i64 = 2;
pub const KITE_EVAL_FRAMES: i64 = 450;
pub const KITE_MAX_PER_MATCH: i64 = 8;
/// Defensive lure: pocket needs >=2 defenses, 450-frame chase window.
pub const LURE_MIN_DEFENSES: i64 = 2;
pub const LURE_CHASE_FRAMES: i64 = 450;
pub const LURE_COOLDOWN: i64 = 1800;
pub const LURE_MAX_PER_MATCH: i64 = 6;

/// Hero sortie gate: hero healthy, escort within cap and at least
/// hero-cost-equivalent power, target value at least hero cost,
/// reserve stays home, combined occupation within cap.
pub fn hero_eligible(
    army: i64,
    escort: i64,
    occupied: i64,
    hero_hp: i64,
    hero_cost: i64,
    escort_power: i64,
    target_value: i64,
) -> bool {
    army >= 18
        && hero_hp >= HERO_RETREAT_HP
        && escort >= 2
        && escort * 100 <= army * HERO_ESCORT_PERCENT
        && (occupied + escort) * 100 <= army * PLAYBOOK_OCCUPY_PERCENT
        && army - occupied - escort >= army * RESERVE_PERCENT / 100
        && escort_power * 100 >= hero_cost
        && target_value >= hero_cost
}

pub fn hero_should_retreat(hero_hp: i64, escort_alive: i64) -> bool {
    hero_hp < HERO_RETREAT_HP || escort_alive <= 0
}

/// Kite gate: range advantage >= 2 cells and speed not inferior.
/// Ranges/speeds are adapter-read type values (cells / type Speed).
pub fn kite_eligible(own_range: i64, enemy_range: i64, own_speed: i64, enemy_speed: i64) -> bool {
    own_range - enemy_range >= KITE_RANGE_ADVANTAGE && own_speed >= enemy_speed && enemy_speed > 0
}

/// Kite stop: enemy closed inside (range - 1) or exchange degraded.
pub fn kite_should_stop(dist_cells: i64, own_range: i64, hp_loss_percent: i64) -> bool {
    dist_cells < own_range - 1 || hp_loss_percent > 25
}

/// Lure gate: defense pocket formed, bait faster than chaser and
/// wounded-but-mobile (15..40% HP), enemy actually near the bait.
pub fn lure_eligible(
    defenses: i64,
    bait_hp: i64,
    bait_speed: i64,
    enemy_speed: i64,
    enemy_near: bool,
) -> bool {
    defenses >= LURE_MIN_DEFENSES
        && (15..40).contains(&bait_hp)
        && bait_speed > enemy_speed
        && enemy_speed > 0
        && enemy_near
}

/// Lure exit: no chase within the window, bait too wounded, or the
/// enemy entered the pocket (success handled by caller logging).
pub fn lure_should_exit(elapsed: i64, bait_hp: i64, enemy_in_pocket: bool) -> bool {
    elapsed >= LURE_CHASE_FRAMES || bait_hp < 15 || enemy_in_pocket
}

// ------------------------------------------- Playtest fixes (2026-12-26)
// Logan实机反馈: 建筑密度/电厂冗余/出口堵死/造兵不积极/扩展/
// 矿车罢工/卖建筑腾空间/炸桥修桥互斥/队友协助.

/// Power margin (output - drain) above which no new power plant is
/// queued: redundancy is capped, money goes to army/economy instead.
pub const POWER_MARGIN_CAP: i64 = 150;
/// Placement spacing: candidate cells closer than this (squared) to a
/// standing own building pay a superweapon-density penalty.
pub const SPACING_DIST2: i64 = 25;
/// Harvester stuck this many frames in one cell counts as on strike.
pub const HARVESTER_STUCK_FRAMES: i64 = 450;
/// Expansion MCV gates: money, refineries standing, army size.
pub const EXPAND_MONEY: i64 = 2000;
pub const EXPAND_REFINERIES: i64 = 2;
pub const EXPAND_ARMY: i64 = 14;
/// After blowing a bridge, no repair dispatch for this long (mutex).
pub const BRIDGE_REPAIR_LOCKOUT: i64 = 4500;

pub fn power_plant_wanted(low_power: bool, margin: i64, standing: i64) -> bool {
    low_power || (margin < POWER_MARGIN_CAP && standing < 6)
}

/// Density penalty for a placement candidate: each own building
/// within SPACING_DIST2 adds a penalty growing as it gets closer,
/// so one superweapon cannot take out a packed block. Soft penalty
/// only -- a cramped start can still place.
pub fn spacing_penalty(nearest_building_dist2: i64) -> i64 {
    if nearest_building_dist2 >= SPACING_DIST2 {
        0
    } else {
        (SPACING_DIST2 - nearest_building_dist2.max(0)) * 8
    }
}

/// Exit-corridor penalty: RA2 production/refinery exits face south
/// (+y). A candidate in the corridor south of a standing production
/// building (or a production candidate whose own corridor already
/// holds a building) is heavily penalized, never hard-rejected.
pub fn exit_corridor_penalty(dx: i64, dy: i64) -> i64 {
    if (1..=4).contains(&dy) && dx.abs() <= 2 {
        250
    } else {
        0
    }
}

/// Sell-to-unblock utility: only when an exit is provably blocked
/// (ready product cannot leave / harvester stuck at the refinery)
/// and the blocker is cheap relative to the blocked production.
pub fn sell_blocker_worth(blocked_frames: i64, blocker_cost: i64, blocked_value: i64) -> bool {
    blocked_frames >= 600 && blocker_cost > 0 && blocker_cost * 2 < blocked_value
}

pub fn expansion_mcv_wanted(
    frame: i64,
    money: i64,
    refineries: i64,
    army: i64,
    yards: i64,
    mcvs: i64,
    defending: bool,
    depot: bool,
) -> bool {
    // MCV production requires the service depot (Yuri: lab);
    // without it the queue
    // order is refused asynchronously and re-queued every cooldown
    // (Allied seat baseline: MCV queued 3x, yards stayed 1).
    depot
        && !defending
        && frame > 10500
        && money >= EXPAND_MONEY
        && refineries >= EXPAND_REFINERIES
        && army >= EXPAND_ARMY
        && yards < 3
        && mcvs == 0
}

/// Expansion saving mode: expansion is due but the MCV is not yet
/// affordable because combat queues drain every credit the moment
/// it arrives (amazon seed1: MCV only queued at tick 39391). While
/// saving, the adapter caps combat queue depth so money can pile
/// to EXPAND_MONEY; a small army (< EXPAND_ARMY) never saves, so
/// rebuild after a lost wave always outranks expansion.
pub fn expansion_saving(
    frame: i64,
    money: i64,
    refineries: i64,
    army: i64,
    yards: i64,
    mcvs: i64,
    defending: bool,
    depot: bool,
) -> bool {
    depot
        && !defending
        && frame > 9000
        && money < EXPAND_MONEY
        && refineries >= EXPAND_REFINERIES
        && army >= EXPAND_ARMY
        && yards < 3
        && mcvs == 0
}

/// Building-queue guard: while the army is below fighting strength,
/// expensive non-essential buildings (lab / radar / third-plus
/// production) must not drain the rebuild fund (amazon seed7:
/// money 3 with army 8 after the wave died). Power, first
/// refinery/war factory/barracks and defenses always pass.
pub fn building_queue_allowed(slot_is_essential: bool, army: i64, money: i64, frame: i64) -> bool {
    slot_is_essential || frame <= 6000 || army >= 12 || money >= 3500
}

/// Blow-the-bridge gate: defending, enemy on/near the deck stronger
/// than local defense, no own units on the deck, and we do not need
/// the bridge ourselves right now (no wave out / not attacking).
pub fn blow_bridge_wanted(
    defending: bool,
    enemy_power: i64,
    defense_power: i64,
    own_on_deck: i64,
    enemy_on_deck: i64,
    wave_out: bool,
) -> bool {
    defending
        && !wave_out
        && enemy_on_deck >= 3
        && own_on_deck == 0
        && enemy_power > defense_power * 6 / 5
}

/// Repair gate is the exact complement window: not losing a defense,
/// and the post-blow lockout has expired, so blow and repair never
/// fight each other.
pub fn repair_bridge_wanted(defending: bool, frames_since_blow: i64) -> bool {
    !defending && frames_since_blow >= BRIDGE_REPAIR_LOCKOUT
}

/// Urgent bridge repair: a formed army is waiting while no strong enemy
/// group is on the deck.
pub fn bridge_repair_urgent(army: i64, enemy_on_deck: i64) -> bool {
    army >= 18 && enemy_on_deck < 3
}

/// Risk gate for bridge repair: enemies on the deck, heavy threat while
/// defending, or the post-blow lockout.
pub fn bridge_repair_risky(
    urgent: bool,
    defending: bool,
    enemy_on_deck: i64,
    threat_near: i64,
    frames_since_blow: i64,
) -> bool {
    enemy_on_deck >= 3
        || (!urgent && defending && threat_near >= 6)
        || frames_since_blow < BRIDGE_REPAIR_LOCKOUT
}

/// Minimum frames between bridge repair dispatches.
pub fn bridge_repair_cooldown(urgent: bool) -> i64 {
    if urgent { 450 } else { 1350 }
}

/// Naval fleet target (ships + capital ships in production). Kept small so
/// shipyard spending never starves the land army.
pub const NAVAL_FLEET_CAP: i64 = 4;
pub const NAVAL_CAPITAL_CAP: i64 = 2;

pub fn naval_capital_wanted(naval: i64, capital: i64, same_type: bool) -> bool {
    !same_type && naval >= 2 && capital < NAVAL_CAPITAL_CAP
}

/// Support arm (V3 / Mirage / Magnetron) target: one or two long-range
/// support vehicles once the main armor core stands and its prerequisite
/// building exists.
pub fn support_wanted(side: i64, main: i64, support: i64, radar: bool, lab: bool) -> bool {
    match side {
        0 => radar && main >= 8 && support < 2,
        1 => lab && main >= 6 && support < 2,
        2 => lab && main >= 8 && support < 1,
        _ => false,
    }
}

/// Yuri Floating Disc wing cap: enough to drain power/refineries without
/// replacing the land army.
pub const DISK_WING_CAP: i64 = 8;

pub fn disk_wing_cap(side: i64) -> i64 {
    if side == 2 { DISK_WING_CAP } else { 22 }
}

/// Floating Disc drain sortie: hover long enough to drain, break off on HP
/// loss or when the target dies.
pub const DISK_SORTIE_FRAMES: i64 = 2700;
pub const DISK_ABORT_HP_LOSS_PERCENT: i64 = 35;

pub fn disk_should_return(elapsed: i64, hp_loss_percent: i64, target_alive: bool) -> bool {
    elapsed >= DISK_SORTIE_FRAMES
        || hp_loss_percent >= DISK_ABORT_HP_LOSS_PERCENT
        || !target_alive
}

/// GGI deployment hysteresis: deploy near home when enemy air is seen;
/// undeploy after air has been clear for a while unless ground threat is near.
pub fn ggi_deploy_wanted(air_near: i64, threat_near: i64) -> bool {
    air_near >= 2 || (air_near >= 1 && threat_near >= 2)
}

pub fn ggi_undeploy_wanted(air_near: i64, threat_near: i64, frames_since_air: i64) -> bool {
    air_near == 0 && threat_near == 0 && frames_since_air >= 900
}

/// Ally aid gate: ally under visible attack, we are not defending
/// ourselves, and we keep the reserve home after sending aid.
pub fn ally_aid_wanted(
    ally_threat: i64,
    army: i64,
    aid: i64,
    defending: bool,
    reserve_percent: i64,
) -> bool {
    // Team-game rescale (4v4 audit): gates calibrated for 1v1
    // never fired while a teammate was rushed at frame ~6000
    // with army ~12. Aid earlier with a smaller detachment; the
    // reserve stays home either way.
    !defending
        && ally_threat >= 4
        && aid >= 3
        && army - aid >= army * reserve_percent / 100
        && army >= 12
}

// ------------------------------------------------------------ Rules table
//
// Prerequisite graph (2026-12-28, Logan's rule-list idea): what must
// stand before something else can be built or decided, in one table
// instead of scattered gate comments. Human-readable mirror:
// docs/ironmarshal/RULES.md -- keep the two in sync.
//
// Slot indices mirror state.rs slot constants exactly (MCV=0 ..
// SCOUT_UNIT=26); state.rs carries compile-time asserts tying the
// two together. Sides: 0 Soviet, 1 Allied, 2 Yuri.
//
// Why: repeated decision deaths were prerequisite deaths, not
// threshold deaths -- depot never stood so no replacement MCV could
// ever queue (zombie round), radar died in relocation so the lab
// (radar prerequisite) never stood (allied-lab round), AA defense
// queued without radar and blocked the rebuild queue (seed13).
// Decisions consult this table: queue the missing prerequisite
// instead of the unreachable item, and trigger insurance builds
// (depot before yard loss) from reachability, not build-order luck.

pub const SLOT_MCV: usize = 0;
pub const SLOT_YARD: usize = 1;
pub const SLOT_POWER: usize = 2;
pub const SLOT_BARRACKS: usize = 3;
pub const SLOT_REFINERY: usize = 4;
pub const SLOT_WAR_FACTORY: usize = 5;
pub const SLOT_RADAR: usize = 6;
pub const SLOT_LAB: usize = 7;
pub const SLOT_HARVESTER: usize = 8;
pub const SLOT_INFANTRY: usize = 9;
pub const SLOT_VEHICLE: usize = 10;
pub const SLOT_VEHICLE2: usize = 11;
pub const SLOT_DEFENSE: usize = 12;
pub const SLOT_ANTI_AIR: usize = 13;
pub const SLOT_AIRCRAFT: usize = 14;
pub const SLOT_HERO: usize = 15;
pub const SLOT_ENGINEER: usize = 16;
pub const SLOT_SHIPYARD: usize = 17;
pub const SLOT_NAVAL: usize = 18;
pub const SLOT_SUPPORT: usize = 19;
pub const SLOT_INFANTRY2: usize = 20;
pub const SLOT_NAVAL2: usize = 21;
pub const SLOT_AA_DEFENSE: usize = 22;
pub const SLOT_DEPOT: usize = 23;
pub const SLOT_SUPER1: usize = 24;
pub const SLOT_SUPER2: usize = 25;
pub const SLOT_SCOUT: usize = 26;
pub const RULE_SLOTS: usize = 27;

/// Slot names for logs/docs, index-aligned with the constants above.
pub const RULE_SLOT_NAMES: [&str; RULE_SLOTS] = [
    "mcv",
    "yard",
    "power",
    "barracks",
    "refinery",
    "war_factory",
    "radar",
    "lab",
    "harvester",
    "infantry",
    "vehicle",
    "vehicle2",
    "defense",
    "anti_air",
    "aircraft",
    "hero",
    "engineer",
    "shipyard",
    "naval",
    "support",
    "infantry2",
    "naval2",
    "aa_defense",
    "depot",
    "super1",
    "super2",
    "scout",
];

/// Direct prerequisites of a slot for a side. A prerequisite counts
/// as met when at least one stands. Buildings additionally need a
/// standing yard to queue at all (see `reachable`).
pub fn prereqs_of(slot: usize, side: i64) -> &'static [usize] {
    match slot {
        SLOT_MCV => {
            // Replacement/expansion MCV: war factory + depot.
            // Yuri PCV unlocks via lab instead of depot (bot code
            // has relied on this since bot-hardening).
            if side == 2 {
                &[SLOT_WAR_FACTORY, SLOT_LAB]
            } else {
                &[SLOT_WAR_FACTORY, SLOT_DEPOT]
            }
        }
        SLOT_YARD => &[SLOT_MCV],
        SLOT_POWER => &[SLOT_YARD],
        SLOT_BARRACKS | SLOT_REFINERY => &[SLOT_POWER],
        SLOT_WAR_FACTORY | SLOT_RADAR | SLOT_SHIPYARD => &[SLOT_REFINERY],
        SLOT_LAB => &[SLOT_RADAR],
        SLOT_DEPOT => &[SLOT_WAR_FACTORY],
        SLOT_DEFENSE => {
            // Soviet Tesla / Allied Prism tower need radar to be
            // buildable (economy.rs defense note); the table
            // omitted it, so missing_prereq never redirected a
            // radar-less defense queue and the rebuild loop
            // deadlocked on async refusals (SIMPLE_SUGGEST B1/A4).
            // Yuri psychic tower kept barracks-only pending INI
            // verification.
            if side == 2 {
                &[SLOT_BARRACKS]
            } else {
                &[SLOT_BARRACKS, SLOT_RADAR]
            }
        }
        // Patriot / Flak Cannon / Gatling Cannon need only a
        // barracks (and the yard, checked by callers); radar is not
        // a prerequisite in retail rules.
        SLOT_AA_DEFENSE => &[SLOT_BARRACKS],
        SLOT_SUPER1 | SLOT_SUPER2 => &[SLOT_LAB],
        SLOT_HARVESTER => &[SLOT_REFINERY, SLOT_WAR_FACTORY],
        SLOT_INFANTRY | SLOT_INFANTRY2 | SLOT_ENGINEER | SLOT_SCOUT => &[SLOT_BARRACKS],
        SLOT_HERO => &[SLOT_BARRACKS, SLOT_LAB],
        SLOT_VEHICLE | SLOT_ANTI_AIR => &[SLOT_WAR_FACTORY],
        SLOT_VEHICLE2 => &[SLOT_WAR_FACTORY, SLOT_LAB],
        SLOT_SUPPORT => {
            // Stage-4 audit (B3): Soviet V3 unlocks on radar,
            // not lab (economy.rs queue guard already encodes
            // this); Mirage/Magnetron need the lab.
            if side == 0 {
                &[SLOT_WAR_FACTORY, SLOT_RADAR]
            } else {
                &[SLOT_WAR_FACTORY, SLOT_LAB]
            }
        }
        SLOT_AIRCRAFT => {
            // Allied aircraft come from the airforce command
            // (radar slot); Kirov / Floating Disc also need lab.
            if side == 1 {
                &[SLOT_RADAR]
            } else {
                &[SLOT_RADAR, SLOT_LAB]
            }
        }
        SLOT_NAVAL => &[SLOT_SHIPYARD],
        SLOT_NAVAL2 => &[SLOT_SHIPYARD, SLOT_LAB],
        _ => &[],
    }
}

/// True when every direct prerequisite of `slot` stands.
pub fn prereqs_met(slot: usize, side: i64, standing: &[i64; RULE_SLOTS]) -> bool {
    prereqs_of(slot, side).iter().all(|&p| standing[p] > 0)
}

/// Deepest missing prerequisite of `slot` (the one to build first),
/// or None when all prerequisites stand. Depth-capped; the graph
/// is a DAG by construction (yard <- mcv is the only cycle-shaped
/// edge and MCV itself is a unit, never a building-queue target).
pub fn missing_prereq(slot: usize, side: i64, standing: &[i64; RULE_SLOTS]) -> Option<usize> {
    fn walk(slot: usize, side: i64, standing: &[i64; RULE_SLOTS], depth: i64) -> Option<usize> {
        if depth > 8 {
            return None;
        }
        for &p in prereqs_of(slot, side) {
            if standing[p] <= 0 {
                // Recurse: build the prerequisite's own missing
                // prerequisite first. MCV is never queued from the
                // building queue, so stop at it.
                if p != SLOT_MCV {
                    if let Some(deeper) = walk(p, side, standing, depth + 1) {
                        return Some(deeper);
                    }
                }
                return Some(p);
            }
        }
        None
    }
    walk(slot, side, standing, 0)
}

/// True when `slot` can be queued now or after building missing
/// prerequisites with the current yard: a building slot needs a
/// standing yard; a unit slot needs its production building chain
/// reachable the same way. False is the decision-death state
/// (e.g. no yard + no depot => MCV unreachable forever).
#[allow(dead_code)] // rules-table API for future decision checks
pub fn reachable(slot: usize, side: i64, standing: &[i64; RULE_SLOTS]) -> bool {
    if standing[SLOT_YARD] > 0 {
        return true;
    }
    // No yard: only what already stands can produce. The slot is
    // reachable iff its direct prerequisites all stand (zombie
    // recovery case: war+depot standing => MCV reachable).
    prereqs_met(slot, side, standing)
}

/// Depot/MCV insurance (rules round): queue the depot from surplus
/// before the yard is lost, so a replacement MCV stays reachable
/// (MCV prerequisite war+depot; Yuri unlocks via lab, exempt). Surplus gates keep it from starving army/economy --
/// depot-before-lab as a build-order move ablated harmful
/// (Allied 33399), so this fires only on spare money + army.
pub fn depot_insurance_wanted(
    side: i64,
    yards: i64,
    war_factories: i64,
    depots: i64,
    mcvs: i64,
    refineries: i64,
    labs: i64,
    frame: i64,
    money: i64,
    army: i64,
    defending: bool,
) -> bool {
    yards >= 1
        && war_factories >= 1
        && depots == 0
        && mcvs == 0
        && refineries >= 2
        && side != 2
        && ((frame >= 18000 && money >= 1000) || (labs >= 1 && money >= 400))
        && army >= 10
        && !defending
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_doctrine_holds_blow_and_repair_mutex() {
        assert!(blow_bridge_wanted(true, 4000, 3000, 0, 3, false));
        assert!(!blow_bridge_wanted(true, 4000, 3000, 1, 3, false));
        assert!(!blow_bridge_wanted(true, 4000, 3000, 0, 2, false));
        assert!(!blow_bridge_wanted(true, 4000, 3000, 0, 3, true));
        assert!(!blow_bridge_wanted(false, 4000, 3000, 0, 3, false));
        assert!(repair_bridge_wanted(false, BRIDGE_REPAIR_LOCKOUT));
        assert!(!repair_bridge_wanted(false, BRIDGE_REPAIR_LOCKOUT - 1));
        assert!(!repair_bridge_wanted(true, BRIDGE_REPAIR_LOCKOUT));
        assert!(bridge_repair_urgent(18, 2));
        assert!(!bridge_repair_urgent(17, 0));
        assert!(!bridge_repair_urgent(20, 3));
        assert!(bridge_repair_risky(false, false, 0, 0, BRIDGE_REPAIR_LOCKOUT - 1));
        assert!(!bridge_repair_risky(false, false, 0, 0, BRIDGE_REPAIR_LOCKOUT));
        assert!(bridge_repair_risky(false, true, 0, 6, BRIDGE_REPAIR_LOCKOUT));
        assert!(!bridge_repair_risky(true, true, 0, 6, BRIDGE_REPAIR_LOCKOUT));
        assert!(bridge_repair_risky(true, true, 3, 0, BRIDGE_REPAIR_LOCKOUT));
        assert_eq!(bridge_repair_cooldown(true), 450);
        assert_eq!(bridge_repair_cooldown(false), 1350);
    }

    #[test]
    fn navy_capital_and_support_composition_stay_bounded() {
        assert!(naval_capital_wanted(2, 0, false));
        assert!(!naval_capital_wanted(1, 0, false));
        assert!(!naval_capital_wanted(2, 2, false));
        assert!(!naval_capital_wanted(2, 0, true));
        assert!(support_wanted(0, 8, 0, true, false));
        assert!(!support_wanted(0, 8, 0, false, true));
        assert!(support_wanted(1, 6, 1, false, true));
        assert!(!support_wanted(1, 6, 2, true, true));
        assert!(support_wanted(2, 8, 0, true, true));
        assert!(!support_wanted(2, 8, 1, true, true));
        assert_eq!(disk_wing_cap(2), DISK_WING_CAP);
        assert_eq!(disk_wing_cap(0), 22);
    }

    #[test]
    fn disk_and_ggi_hysteresis_hold() {
        assert!(!disk_should_return(0, 0, true));
        assert!(disk_should_return(DISK_SORTIE_FRAMES, 0, true));
        assert!(disk_should_return(0, DISK_ABORT_HP_LOSS_PERCENT, true));
        assert!(disk_should_return(0, 0, false));
        assert!(ggi_deploy_wanted(2, 0));
        assert!(ggi_deploy_wanted(1, 2));
        assert!(!ggi_deploy_wanted(1, 1));
        assert!(ggi_undeploy_wanted(0, 0, 900));
        assert!(!ggi_undeploy_wanted(0, 0, 899));
        assert!(!ggi_undeploy_wanted(0, 2, 900));
    }
}
