//! Active home defense on the existing sampling and recall cadence.

use crate::*;

/// Units farther than 30 cells from the yard are fighting elsewhere and keep
/// their orders; the ones still near home answer the recall.
const DEFEND_RADIUS2: i64 = 900;
/// Any visible ground combat unit inside the 28-cell threat ring pulls the
/// home guard out to meet it (the old threshold of 4 let single raiders and
/// small squads chew on harvesters/buildings before the army reacted).
const THREAT_MIN: i64 = 2;
/// Recall cooldown: short enough to re-aim at a moving attacker, long enough
/// that a unit already fighting is not re-ordered every visit.
const RECALL_COOLDOWN: i64 = 360;
/// Only meet an attacker at its own cell when it is this close to the yard;
/// a peak farther out keeps the rally on the yard instead of chasing it.
const RALLY_PEAK_RADIUS2: i64 = 196;
/// Meeting point distance in front of the yard toward the threat (cells).
const RALLY_STEP: i64 = 8;
/// Prompt ground response switch: off reverts to the old 4-unit threshold,
/// 450-frame cooldown, rally to the yard cell and re-ordering every unit.
const KD_DEF_PROMPT: bool = true;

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
            if an > 0 && send_order(me(), &Order::attack(&aa[..an.min(32)], target)).is_ok() {
                lease_claim(&aa[..an.min(32)], OrderOwner::Defense, frame, 300);
            }
        }
    }
    let threat = ld(&THREAT_NEAR);
    if threat < if KD_DEF_PROMPT { THREAT_MIN } else { 4 } {
        return;
    }
    if frame - ld(&KD_HOME_ORDER_AT) < if KD_DEF_PROMPT { RECALL_COOLDOWN } else { 450 } {
        return;
    }
    st(&KD_HOME_ORDER_AT, frame);
    // Ground defenders (armor + infantry, never Kirovs) near home meet the
    // attacker in front of the yard: rallying onto the yard cell itself
    // stacked the whole army on the construction yard and the base choke.
    let rally = if KD_DEF_PROMPT { rally_cell(yard_cell) } else { yard_cell };
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect_near(VEHICLE2, yard_cell, &mut units, 0, DEFEND_RADIUS2);
    n = collect_near(VEHICLE, yard_cell, &mut units, n, DEFEND_RADIUS2);
    n = collect_near(INFANTRY, yard_cell, &mut units, n, DEFEND_RADIUS2);
    n = collect_near(INFANTRY2, yard_cell, &mut units, n, DEFEND_RADIUS2);
    n = collect_near(ANTI_AIR, yard_cell, &mut units, n, DEFEND_RADIUS2);
    let recall_r2 = if plan::DOCTRINE.defend_recall_all {
        plan::defend_recall_radius2(threat, n as i64)
    } else {
        DEFEND_RADIUS2
    };
    if recall_r2 > DEFEND_RADIUS2 {
        n = collect_near(VEHICLE2, yard_cell, &mut units, 0, recall_r2);
        n = collect_near(VEHICLE, yard_cell, &mut units, n, recall_r2);
        n = collect_near(INFANTRY, yard_cell, &mut units, n, recall_r2);
        n = collect_near(INFANTRY2, yard_cell, &mut units, n, recall_r2);
        n = collect_near(ANTI_AIR, yard_cell, &mut units, n, recall_r2);
    }
    let mut ready = [Techno(NO_HANDLE); 96];
    let mut rn = 0usize;
    let same_rally = ld(&KD_HOME_RALLY) == rally.0;
    let scout = ld(&KD_SCOUT_DOG_HANDLE);
    for &unit in &units[..n.min(96)] {
        let m = get(unit, Prop::Mission).unwrap_or(-1);
        // Keep the designated opening scout on its fog-probe waypoints.
        if scout != 0 && unit.0 == scout {
            continue;
        }
        // A unit already on an attack order is fighting; re-ordering it to
        // the rally point interrupts the fight (and makes the turret swing
        // as the move destination flips back and forth). A unit attack-moving
        // elsewhere (an explore push) is still recalled: the base is under
        // attack inside the 28-cell ring. Units already attack-moving to the
        // same rally keep that order instead of resetting their path every
        // cooldown.
        if KD_DEF_PROMPT && m == Mission::Attack as i64 {
            continue;
        }
        if KD_DEF_PROMPT && m == Mission::AttackMove as i64 {
            if same_rally {
                continue;
            }
            let dest = get(unit, Prop::Destination).map(Cell).unwrap_or(Cell(0));
            if dest.0 != 0 && distance2(dest, rally) <= 16 {
                continue;
            }
        }
        if !lease_can_claim(unit, OrderOwner::Defense, frame) {
            continue;
        }
        if rn < ready.len() {
            ready[rn] = unit;
            rn += 1;
        }
    }
    if rn > 0 && order_attack_move(&ready[..rn], rally) {
        lease_claim(&ready[..rn], OrderOwner::Defense, frame, RECALL_COOLDOWN);
        st(&KD_HOME_RALLY, rally.0);
    }
}

/// Deploy Allied Guardian GIs near the yard when enemy aircraft are seen:
/// their missile launcher is the deployed weapon and answers Kirov groups.
pub(crate) fn kd_deploy_ggi(yard_cell: Cell, frame: i64) {
    if ld(&SIDE) != 1 || frame % 300 >= 45 {
        return;
    }
    let air = ld(&ENEMY_AIR_NEAR);
    let threat = ld(&THREAT_NEAR);
    if air > 0 {
        st(&KD_GI_LAST_AIR, frame);
    }
    let deploy = decision::ggi_deploy_wanted(air, threat);
    let undeploy = KD_GGI_HYSTERESIS_ON
        && decision::ggi_undeploy_wanted(air, threat, frame - ld(&KD_GI_LAST_AIR));
    if !deploy && !undeploy {
        return;
    }
    if frame - ld(&S5_GI_FRAME) < 900 {
        return;
    }
    let mut inf = [Techno(NO_HANDLE); 64];
    let len = collect(INFANTRY2, &mut inf, 0).min(64);
    if len == 0 {
        return;
    }
    let mut toggle = [Techno(NO_HANDLE); 64];
    let mut tlen = 0usize;
    let mut deployed = 0i64;
    for &unit in &inf[..len] {
        let is_dep = get(unit, Prop::Deployed).unwrap_or(0) != 0;
        if is_dep {
            deployed += 1;
        }
        let near = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) <= 400);
        let want = if deploy { !is_dep && near } else { undeploy && is_dep && near };
        if want && tlen < toggle.len() {
            toggle[tlen] = unit;
            tlen += 1;
        }
    }
    if deployed > ld(&S5_GI_DEPLOYED_MAX) {
        st(&S5_GI_DEPLOYED_MAX, deployed);
    }
    if tlen > 0
        && send_order(me(), &Order::toggle_infantry_deploy(&toggle[..tlen])).is_ok()
    {
        st(&S5_GI_FRAME, frame);
        if deploy {
            st(&S5_GI_DEPLOY, ld(&S5_GI_DEPLOY) + tlen as i64);
        } else {
            st(&S5_GI_UNDEPLOY, ld(&S5_GI_UNDEPLOY) + tlen as i64);
        }
        Line::new()
            .text("ironmarshal: ggi deploy toggle n ")
            .num(tlen as i64)
            .text(" deployed ")
            .num(deployed)
            .text(" air ")
            .num(air)
            .log();
    }
}

/// Meeting point for the home guard: the strongest visible enemy inside the
/// 30-cell peak cell itself, so the attack-move walks onto the attacker and
/// engages (a point short of it parked the army out of weapon range). Without
/// a peak in that ring, `RALLY_STEP` cells toward the far ring's peak.
fn rally_cell(yard_cell: Cell) -> Cell {
    let peak = ld(&ENEMY_PEAK_CELL);
    if peak != 0 {
        let peak = Cell(peak);
        if distance2(peak, yard_cell) <= RALLY_PEAK_RADIUS2 {
            return peak;
        }
    }
    yard_cell
}

/// The side's units whose own weapons can fire at an aircraft.
fn collect_aa(units: &mut [Techno], mut n: usize) -> usize {
    let side = ld(&SIDE);
    if side == 2 {
        // Yuri has no dedicated AA vehicle: the Gattling tank is the arm.
        return collect(VEHICLE, units, n);
    }
    n = collect(ANTI_AIR, units, n);
    // Soviet Flak Trooper and Allied Guardian GI both carry AA weapons.
    n = collect(INFANTRY2, units, n);
    n
}

fn collect_near(
    slot: usize,
    yard: Cell,
    units: &mut [Techno],
    mut n: usize,
    radius2: i64,
) -> usize {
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
                if distance2(cell, yard) <= radius2 {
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
