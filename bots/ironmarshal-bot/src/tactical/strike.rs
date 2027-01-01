//! Active air strikes and ground waves. Only visible objects are direct targets.

use crate::*;
use crate::world_model::targets::kd_pick_enemy_building;

/// Push to a public start waypoint when no enemy building is visible.
const KD_PUSH_EXPLORE_ON: bool = true;
/// A remembered enemy building counts as fresh for this long; after that the
/// army probes public start waypoints instead of re-walking a dead cell.
const KD_ENEMY_MEMORY_FRAMES: i64 = 9000;
/// Ground waves launch once the standing armor core exists instead of
/// waiting for a tank count the production policy never reaches.
pub(crate) const KD_WAVE_MIN_ON: bool = true;
/// Release attackers/attack-movers that stopped making progress.
const KD_STUCK_RELEASE_ON: bool = true;
/// Skip tanks already attacking or attack-moving when picking a wave.
const KD_READY_FILTER_ON: bool = true;
/// Kirovs kept at home while the rest of the fleet strikes a visible
/// building: with scout vision the fleet used to leave home empty and the
/// 4v4 base fell to the next ground push.
const KD_AIR_HOME_GUARD: usize = 0;

fn remember_enemy_building(cell: Cell, _frame: i64) {
    st(&KD_LAST_ENEMY_BLD, cell.0);
    st(&KD_LAST_ENEMY_AT, i64::from(frame()));
}

/// Push destination when no enemy building is visible: the remembered base
/// sector while it is fresh, else a persistent public start waypoint probe
/// (scout_target keeps one waypoint until reached or timed out). Without the
/// waypoint fallback the army sat at home until an ally revealed the enemy.
fn push_cell(yard_cell: Cell, frame: i64, army: &[Techno]) -> Cell {
    let known = ld(&KD_LAST_ENEMY_BLD);
    if !KD_PUSH_EXPLORE_ON {
        return if known != 0 { Cell(known) } else { yard_cell };
    }
    let fresh = known != 0 && frame - ld(&KD_LAST_ENEMY_AT) < KD_ENEMY_MEMORY_FRAMES;
    if fresh {
        return Cell(known);
    }
    scout_target(army, yard_cell, frame).unwrap_or(yard_cell)
}

/// Release army units that stopped making progress on an attack or move
/// order: a far destination the unit cannot reach (across water/cliff, an
/// island waypoint) leaves it standing in place with the heading flipping
/// and the turret swinging. A stopped unit goes back to Guard and the next
/// wave or regroup re-orders it somewhere reachable.
fn release_stuck_orders(frame: i64) {
    let mut units = [Techno(NO_HANDLE); 96];
    let mut len = if ty(VEHICLE2).is_none() { 0 } else { collect(VEHICLE2, &mut units, 0) };
    len = collect(VEHICLE, &mut units, len.min(96));
    for &unit in &units[..len.min(96)] {
        let m = get(unit, Prop::Mission).unwrap_or(-1);
        let attacking = m == Mission::Attack as i64;
        let moving = m == Mission::AttackMove as i64 || m == Mission::Move as i64;
        if !attacking && !moving {
            continue;
        }
        if get(unit, Prop::Moving).unwrap_or(1) != 0 {
            continue;
        }
        if attacking && get(unit, Prop::TargetInRange).unwrap_or(0) != 0 {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut slot = None;
        for i in 0..KD_STUCK_HANDLE.len() {
            if ld(&KD_STUCK_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&KD_STUCK_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&KD_STUCK_HANDLE[i]) != unit.0 || ld(&KD_STUCK_CELL[i]) != cell.0 {
            st(&KD_STUCK_HANDLE[i], unit.0);
            st(&KD_STUCK_CELL[i], cell.0);
            st(&KD_STUCK_SINCE[i], frame);
        } else if frame - ld(&KD_STUCK_SINCE[i]) >= 450 {
            st(&KD_STUCK_SINCE[i], frame);
            if send_order(me(), &Order::stop(&[unit])).is_ok() {
                st(&KD_STUCK_RELEASED, ld(&KD_STUCK_RELEASED) + 1);
                Line::new()
                    .text("ironmarshal: stuck order released mission ")
                    .num(m)
                    .log();
            }
        }
    }
}

/// Tanks free to take a new order: `striking` is false for an explore push
/// (a tank already on an attack-move keeps its destination) and true for an
/// attack on a visible building (a tank attack-moving elsewhere is recalled
/// to fight it). A tank already in Mission::Attack is fighting and stays.
fn ready_ground(
    tanks: &[Techno],
    striking: bool,
    frame: i64,
    ready: &mut [Techno],
) -> usize {
    let mut n = 0usize;
    for &unit in tanks {
        if n >= ready.len() {
            break;
        }
        if !lease_can_claim(unit, OrderOwner::Strike, frame) {
            continue;
        }
        if !KD_READY_FILTER_ON {
            ready[n] = unit;
            n += 1;
            continue;
        }
        let m = get(unit, Prop::Mission).unwrap_or(-1);
        if m == Mission::Attack as i64 {
            continue;
        }
        if !striking && m == Mission::AttackMove as i64 {
            continue;
        }
        ready[n] = unit;
        n += 1;
    }
    n
}

/// Non-Soviet strikes: fly/aircraft strikes + ground tank pushes.
fn kd_air_strikes_other(yard_cell: Cell, frame: i64) {
    if frame - ld(&KD_SW_ARMY_AT) < 300 {
        return;
    }
    st(&KD_SW_ARMY_AT, frame);
    if KD_STUCK_RELEASE_ON && budget_left() > 250_000 {
        release_stuck_orders(frame);
    }
    let side = ld(&SIDE);

    // Air wing (ORCA jets or DISK discs) strike visible high-value buildings.
    if !ty(AIRCRAFT).is_none() {
        let mut zeps = [Techno(NO_HANDLE); 64];
        let zn = collect(AIRCRAFT, &mut zeps, 0).min(64);
        if zn > 0 {
            let (mut cx, mut cy) = (0i64, 0i64);
            let mut cn = 0i64;
            for &z in &zeps[..zn] {
                if let Ok(c) = get(z, Prop::Cell).map(Cell) {
                    cx += i64::from(c.x());
                    cy += i64::from(c.y());
                    cn += 1;
                }
            }
            let front = if cn > 0 {
                Cell::at((cx / cn) as u16, (cy / cn) as u16)
            } else {
                yard_cell
            };
            if let Some((target_b, tcell)) = kd_pick_enemy_building(front) {
                remember_enemy_building(tcell, frame);
                let mut ready_z = [Techno(NO_HANDLE); 64];
                let mut iz = 0usize;
                for &z in &zeps[..zn] {
                    let m = get(z, Prop::Mission).unwrap_or(-1);
                    // For fixed-wing jets, only send those with ammo and not returning;
                    // simple gate: not Mission::Attack and not Mission::Return.
                    let returning = m == Mission::Return as i64 || m == Mission::Enter as i64;
                    if m != Mission::Attack as i64 && !returning {
                        ready_z[iz] = z;
                        iz += 1;
                    }
                }
                // Fixed-wing need a meaningful wing to pierce AA; hover discs can go in 4+.
                let min_group = if side == 1 { 4 } else { 4 };
                if iz >= min_group {
                    if send_order(me(), &Order::attack(&ready_z[..iz], target_b)).is_ok() {
                        st(&KD_RAIDS, ld(&KD_RAIDS) + 1);
                    }
                }
            } else {
                let go_cell = push_cell(yard_cell, frame, &zeps[..zn]);
                if go_cell.0 != yard_cell.0 {
                    let mut idle_z = [Techno(NO_HANDLE); 64];
                    let mut iz = 0usize;
                    for &z in &zeps[..zn] {
                        let m = get(z, Prop::Mission).unwrap_or(-1);
                        let returning = m == Mission::Return as i64 || m == Mission::Enter as i64;
                        let moving = m == Mission::AttackMove as i64 || m == Mission::Move as i64;
                        if m != Mission::Attack as i64 && !returning && !moving && iz < 64 {
                            idle_z[iz] = z;
                            iz += 1;
                        }
                    }
                    if iz >= 4 {
                        let _ = order_attack_move(&idle_z[..iz], go_cell);
                    }
                }
            }
        }
    }

    kd_ground_wave(yard_cell, frame, side);
}

/// Shared ground armor wave for every side: Prism (VEHICLE2) + main armor
/// (Grizzly/Rhino/YTNK) toward a visible building, else an explore probe.
fn kd_ground_wave(yard_cell: Cell, frame: i64, side: i64) {
    let mut tanks = [Techno(NO_HANDLE); 96];
    let mut tn = if ty(VEHICLE2).is_none() { 0 } else { collect(VEHICLE2, &mut tanks, 0) };
    tn = collect(VEHICLE, &mut tanks, tn.min(96));
    let v2_n = if ty(VEHICLE2).is_none() { 0 } else { count_standing(VEHICLE2) };
    let enough = if side == 1 {
        // Allied waves keep the Prism wing gate; the 12-tank gate fed the
        // "all" cell into the enemy defenses (DRAW 40000 -> LOSS 33255).
        v2_n >= 6 || tn >= 14
    } else if KD_WAVE_MIN_ON {
        tn >= 8
    } else {
        tn >= 14
    };
    let ground_delay = crate::policy::ground_wave_cooldown(side);
    if enough && frame - ld(&KD_GROUND_AT) >= ground_delay && ld(&THREAT_NEAR) < 8 {
        let mut ready = [Techno(NO_HANDLE); 96];
        let target = kd_pick_enemy_building(yard_cell);
        let rn = ready_ground(&tanks[..tn.min(96)], target.is_some(), frame, &mut ready);
        if rn > 0 {
            let send = if plan::DOCTRINE.wave_threat_keep {
                plan::wave_send_count(rn as i64, ld(&THREAT_NEAR)) as usize
            } else {
                (rn - (rn / 4).max(1)).max(1)
            };
            if let Some((target_b, tcell)) = target {
                remember_enemy_building(tcell, frame);
                if send_order(me(), &Order::attack(&ready[..send], target_b)).is_ok() {
                    lease_claim(&ready[..send], OrderOwner::Strike, frame, 600);
                    st(&KD_GROUND_AT, frame);
                    st(&WAVES, ld(&WAVES) + 1);
                }
            } else {
                let go_cell = push_cell(yard_cell, frame, &tanks[..tn.min(96)]);
                if go_cell.0 != yard_cell.0 && order_attack_move(&ready[..send], go_cell) {
                    lease_claim(&ready[..send], OrderOwner::Strike, frame, 600);
                    st(&KD_GROUND_AT, frame);
                    st(&WAVES, ld(&WAVES) + 1);
                }
            }
        }
    }
}

pub(crate) fn kd_air_strikes(yard_cell: Cell, frame: i64) {
    if ld(&SIDE) != 0 {
        kd_air_strikes_other(yard_cell, frame);
        return;
    }
    if frame - ld(&KD_SW_ARMY_AT) < 300 {
        return;
    }
    st(&KD_SW_ARMY_AT, frame);
    if KD_STUCK_RELEASE_ON && budget_left() > 250_000 {
        release_stuck_orders(frame);
    }
    kd_soviet_air(yard_cell, frame);
    kd_ground_wave(yard_cell, frame, 0);
}

/// Soviet Kirov strike wing: visible building attack, else explore probe.
fn kd_soviet_air(yard_cell: Cell, frame: i64) {
    if ty(AIRCRAFT).is_none() {
        return;
    }
    let mut zeps = [Techno(NO_HANDLE); 64];
    let zn = collect(AIRCRAFT, &mut zeps, 0).min(64);
    if zn == 0 {
        return;
    }
    // Centroid of Kirovs for distance scoring.
    let (mut cx, mut cy, mut cn) = (0i64, 0i64, 0i64);
    for &z in &zeps[..zn] {
        if let Ok(c) = get(z, Prop::Cell).map(Cell) {
            cx += i64::from(c.x());
            cy += i64::from(c.y());
            cn += 1;
        }
    }
    let front = if cn > 0 {
        Cell::at((cx / cn) as u16, (cy / cn) as u16)
    } else {
        yard_cell
    };

    if let Some((target_b, tcell)) = kd_pick_enemy_building(front) {
        remember_enemy_building(tcell, frame);
        // Only command Kirovs that are not already attacking, so in-flight
        // bombing runs never get their orders interrupted.
        let mut idle_z = [Techno(NO_HANDLE); 64];
        let mut iz = 0usize;
        for &z in &zeps[..zn] {
            let m = get(z, Prop::Mission).unwrap_or(-1);
            if m != Mission::Attack as i64 {
                idle_z[iz] = z;
                iz += 1;
            }
        }
        let send_n = iz.saturating_sub(KD_AIR_HOME_GUARD);
        if send_n > 0 {
            if send_order(me(), &Order::attack(&idle_z[..send_n], target_b)).is_ok() {
                st(&KD_RAIDS, ld(&KD_RAIDS) + 1);
            }
        }
        return;
    }

    // No visible enemy building right now: push Kirovs to the last known enemy
    // base sector (or a public start waypoint) so they reveal fog and
    // auto-acquire structures on arrival.
    let go_cell = push_cell(yard_cell, frame, &zeps[..zn]);
    if go_cell.0 != yard_cell.0 {
        // Send Kirovs that are not attacking and not already flying to the
        // persistent probe waypoint.
        let mut idle_z = [Techno(NO_HANDLE); 64];
        let mut iz = 0usize;
        for &z in &zeps[..zn] {
            let m = get(z, Prop::Mission).unwrap_or(-1);
            let moving = m == Mission::AttackMove as i64 || m == Mission::Move as i64;
            if m != Mission::Attack as i64 && !moving && iz < 64 {
                idle_z[iz] = z;
                iz += 1;
            }
        }
        if iz > 0 {
            let _ = order_attack_move(&idle_z[..iz], go_cell);
        }
    }
}
