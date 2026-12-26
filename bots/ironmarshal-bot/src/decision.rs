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
//! mode machine and the economy rules; tactical micro is M5c.

// ---------------------------------------------------------------- Weights

/// Combat units that trigger an attack wave.
pub const ATTACK_THRESHOLD: i64 = 18;
/// Hard anti-hoard cap: at this many combat units the bot stops queueing
/// more combat units and must spend the army on an attack instead.
pub const HOARD_CAP: i64 = 24;
/// Minimum frames between attack waves (15 frames = 1 game second).
pub const WAVE_COOLDOWN: i64 = 900;
/// Share of the army kept home as reserve during an attack wave, in
/// percent. The reserve is released when defending.
pub const RESERVE_PERCENT: i64 = 25;
/// Visible enemy combat units near the base that force Defend mode.
pub const THREAT_UNITS: i64 = 4;
/// Harvesters wanted per refinery, and the absolute cap.
pub const HARVESTERS_PER_REFINERY: i64 = 2;
pub const HARVESTER_CAP: i64 = 6;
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
pub fn next_mode(current: Mode, army: i64, threat: i64, wave_due: bool) -> Mode {
    if threat >= THREAT_UNITS {
        return Mode::Defend;
    }
    match current {
        Mode::Defend => {
            // Threat cleared: fall back to whichever fits the army size.
            if army >= ATTACK_THRESHOLD && wave_due {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
        Mode::Develop => {
            if army >= ATTACK_THRESHOLD && wave_due {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
        Mode::Attack => {
            // Stay in Attack until the wave has actually been spent
            // (army back below the threshold); the adapter leaves Attack
            // by reporting the smaller army on the next evaluation.
            if army >= ATTACK_THRESHOLD {
                Mode::Attack
            } else {
                Mode::Develop
            }
        }
    }
}

/// Whether an attack wave should be ordered now.
pub fn should_attack(mode: Mode, army: i64, frames_since_wave: i64) -> bool {
    mode == Mode::Attack && army >= ATTACK_THRESHOLD && frames_since_wave >= WAVE_COOLDOWN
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
