//! Single deterministic scheduler; the Wasm callback cadence lives in policy.

pub(crate) mod doctrine_state;
mod init;
mod legacy;
pub(crate) mod state;

pub(crate) use init::start;

use crate::{
    ECO_EXPANSION_ON, ECO_LOGISTICS_ON, ECO_ORE_GATE_ON, EXPAND_CELL, EXPAND_QUEUED_FRAME, KD_YARD_POS, KIROV_DOC_ON, Line, Mode, Prop, RELOCATE_CELL, SIDE, TICK_COUNT,
    YARD, army_size, budget_left, crisis, frame, get, harvester_care, idle_regroup,
    kd_harvester_bridge, ld, me, opening, owned, side_of, st, tier, ty,
};
use crate::adapter::observation::observe_home;
use crate::economy::production::{kd_aa_infantry, kd_barracks_other, kd_build, kd_take_infantry, kd_train};
use crate::operations::{expedition, recovery, squad};
use crate::strategic::{self, Intent};
use crate::tactical::{bridge, defense, navy, strike, units};

// Playtest-fix feature flags (bisect and rollout switches for the active
// doctrine; all default on).
const KD_CRISIS_ON: bool = true;
const KD_OPENING_ON: bool = false;
const KD_HARVEST_ON: bool = false;
const KD_HARV_BRIDGE_ON: bool = true;
const KD_IDLE_ON: bool = false;

pub(crate) fn tick() {
    let tick_count = ld(&TICK_COUNT);
    st(&TICK_COUNT, tick_count + 1);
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
                Line::new().text("ironmarshal: side ").num(side as i64).log();
            }
            None => return,
        }
    }
    let yard = owned(house, ty(YARD));
    if !KIROV_DOC_ON {
        legacy::tick(house, yard);
        return;
    }

    let yard_cell = match strategic::intent(observe_home(yard)) {
        Intent::Recover => {
            // Packed MCV travelling to the crisis destination: drive it there
            // before the in-place deploy recovery can claim it.
            if ld(&RELOCATE_CELL) != 0 && recovery::relocate_move() {
                return;
            }
            recovery::kd_no_yard_recovery(i64::from(frame()));
            return;
        }
        Intent::Wait => return,
        Intent::Operate(cell) => cell,
    };
    st(&KD_YARD_POS, yard_cell.0);
    let now = i64::from(frame());
    crate::economy::production::kd_ore_survey_step(house, now);
    if ECO_ORE_GATE_ON {
        crate::economy::harvest::kd_eco_survey(yard_cell, now);
    }

    // Crisis relocation: the 450-frame footprint-clear delay and the pack
    // order own the tick while the yard is being packed up.
    if legacy::relocation_step(house, yard, yard_cell) {
        return;
    }
    if ECO_EXPANSION_ON
        && now % 150 == 15
        && budget_left() > 300_000
        && (ld(&EXPAND_CELL) != 0 || now - ld(&EXPAND_QUEUED_FRAME) < 20000)
    {
        crate::economy::legacy::expansion_move(yard_cell, now);
    }
    // Crisis trigger on its own phase (15 mod 150), never on the scan visit.
    if KD_CRISIS_ON
        && now % 150 == 15
        && now % 45 != 0
        && budget_left() > 420_000
        && crisis(yard_cell, now, army_size(), false)
    {
        return;
    }

    // Bridge doctrine runs before engineer claims so a bridge repair
    // outranks oil-well capture; its bridge lease keeps the deck
    // force-attack from being overwritten by the later home-defense recall.
    bridge::kd_bridge_doctrine(yard_cell, now);

    // Preserve the established sequence: logistics, factory queues, then forces.
    // Every side runs one opening scout (Soviet/Allied dog, Yuri Brute).
    if ld(&SIDE) != 0 {
        expedition::kd_scout_dogs(yard_cell, now);
        kd_aa_infantry(now);
        kd_barracks_other(now);
        expedition::kd_oil_claims_only(yard_cell, now);
    } else {
        // Soviet barracks: nobody else pulls the finished product, so the
        // first ready dog/engineer wedged the factory for the whole match.
        if crate::plan::DOCTRINE.take_sov_inf {
            kd_take_infantry();
        }
        expedition::kd_scout_dogs(yard_cell, now);
        kd_aa_infantry(now);
        expedition::kd_oil_raids(yard_cell, now);
    }
    if KD_OPENING_ON && now % 150 == 105 && now % 45 != 0 && budget_left() > 400_000 {
        opening(yard_cell, now, Mode::Develop);
    }
    if now % 150 == 75 && now % 45 != 0 && budget_left() > 400_000 && KD_HARV_BRIDGE_ON {
        kd_harvester_bridge(now);
    }
    kd_train(now);
    kd_build(yard_cell, now);
    defense::kd_home_defense(yard_cell, now);
    defense::kd_deploy_ggi(yard_cell, now);
    squad::kd_ore_escort(yard_cell, now);
    if KD_IDLE_ON && now > 6000 && now % 450 == 15 && now % 45 != 0 && budget_left() > 400_000 {
        idle_regroup(yard_cell, now);
    }
    strike::kd_air_strikes(yard_cell, now);
    units::kd_support_standoff(yard_cell, now);
    navy::kd_naval_sortie(yard_cell, now);
    if now % 600 == 75 && budget_left() > 250_000 {
        if ECO_LOGISTICS_ON {
            crate::economy::harvest::kd_harvester_logistics(yard_cell, now);
        } else if KD_HARVEST_ON {
            harvester_care(yard_cell, now);
        }
    }
}
