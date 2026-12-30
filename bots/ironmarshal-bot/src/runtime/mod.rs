//! Single deterministic scheduler; the Wasm callback cadence lives in policy.

pub(crate) mod doctrine_state;
mod init;
mod legacy;
pub(crate) mod state;

pub(crate) use init::start;

use crate::{
    KD_YARD_POS, KIROV_DOC_ON, Line, Prop, SIDE, TICK_COUNT, YARD, frame, get, ld, me, owned,
    side_of, st, tier, ty,
};
use crate::adapter::observation::observe_home;
use crate::economy::production::{kd_barracks_other, kd_build, kd_train};
use crate::operations::{expedition, recovery, squad};
use crate::strategic::{self, Intent};
use crate::tactical::{defense, strike};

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
            recovery::kd_no_yard_recovery(i64::from(frame()));
            return;
        }
        Intent::Wait => return,
        Intent::Operate(cell) => cell,
    };
    st(&KD_YARD_POS, yard_cell.0);
    let now = i64::from(frame());

    // Preserve the established sequence: logistics, factory queues, then forces.
    if ld(&SIDE) != 0 {
        kd_barracks_other(now);
        expedition::kd_oil_claims_only(yard_cell, now);
    } else {
        expedition::kd_oil_raids(yard_cell, now);
        expedition::kd_scout_dogs(yard_cell, now);
    }
    kd_train(now);
    kd_build(yard_cell, now);
    defense::kd_home_defense(yard_cell, now);
    squad::kd_ore_escort(yard_cell, now);
    strike::kd_air_strikes(yard_cell, now);
}
