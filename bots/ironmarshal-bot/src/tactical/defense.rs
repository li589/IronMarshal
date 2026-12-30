//! Active home defense on the existing sampling and recall cadence.

use crate::*;

pub(crate) fn kd_home_defense(yard_cell: Cell, frame: i64) {
    if frame % 45 >= 15 {
        return;
    }
    scan_enemy_composition(yard_cell);
    let threat = ld(&THREAT_NEAR);
    if threat < 4 {
        return;
    }
    if frame - ld(&KD_HOME_ORDER_AT) < 450 {
        return;
    }
    st(&KD_HOME_ORDER_AT, frame);
    // Ground defenders (armor + infantry, never Kirovs) rally to the yard.
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect(VEHICLE, &mut units, 0);
    n = collect(INFANTRY, &mut units, n);
    n = collect(INFANTRY2, &mut units, n);
    n = collect(ANTI_AIR, &mut units, n);
    if n > 0 {
        let _ = order_attack_move(&units[..n.min(80)], yard_cell);
    }
}
