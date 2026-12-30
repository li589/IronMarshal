//! Active home defense on the existing sampling and recall cadence.

use crate::*;

/// Units farther than 30 cells from the yard are fighting elsewhere and keep
/// their orders; the ones still near home answer the recall.
const DEFEND_RADIUS2: i64 = 900;

pub(crate) fn kd_home_defense(yard_cell: Cell, frame: i64) {
    if frame % 45 >= 15 {
        return;
    }
    if budget_left() > 380_000 {
        scan_enemy_composition(yard_cell);
    }
    let air_near = ld(&ENEMY_AIR_NEAR);
    if air_near > 0 && frame - ld(&KD_AIR_ORDER_AT) >= 300 {
        st(&KD_AIR_ORDER_AT, frame);
        let target = Techno(ld(&ENEMY_AIR_PEAK_HANDLE));
        if !target.is_none() {
            let mut aa = [Techno(NO_HANDLE); 32];
            let an = collect_aa(&mut aa, 0);
            if an > 0 {
                let _ = send_order(me(), &Order::attack(&aa[..an.min(32)], target));
            }
        }
    }
    let threat = ld(&THREAT_NEAR);
    if threat < 4 {
        return;
    }
    if frame - ld(&KD_HOME_ORDER_AT) < 450 {
        return;
    }
    st(&KD_HOME_ORDER_AT, frame);
    // Ground defenders (armor + infantry, never Kirovs) near home rally to
    // the yard; a force already fighting away from home keeps its orders.
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect_near(VEHICLE2, yard_cell, &mut units, 0);
    n = collect_near(VEHICLE, yard_cell, &mut units, n);
    n = collect_near(INFANTRY, yard_cell, &mut units, n);
    n = collect_near(INFANTRY2, yard_cell, &mut units, n);
    n = collect_near(ANTI_AIR, yard_cell, &mut units, n);
    if n > 0 {
        let _ = order_attack_move(&units[..n.min(80)], yard_cell);
    }
}

/// The side's units whose own weapons can fire at an aircraft.
fn collect_aa(units: &mut [Techno], mut n: usize) -> usize {
    let side = ld(&SIDE);
    if side == 2 {
        // Yuri has no dedicated AA vehicle: the Gattling tank is the arm.
        return collect(VEHICLE, units, n);
    }
    n = collect(ANTI_AIR, units, n);
    if side == 1 {
        // Guardian GI carries the missile launcher.
        n = collect(INFANTRY2, units, n);
    }
    n
}

fn collect_near(slot: usize, yard: Cell, units: &mut [Techno], mut n: usize) -> usize {
    let t = ty(slot);
    if t.is_none() {
        return n;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 16];
    let mut after = 0;
    while n < units.len() {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            if n >= units.len() {
                break;
            }
            let unit = Techno(raw);
            if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                if distance2(cell, yard) <= DEFEND_RADIUS2 {
                    units[n] = unit;
                    n += 1;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    n
}
