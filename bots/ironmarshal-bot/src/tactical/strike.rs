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

    // Air wing: Yuri discs run their own drain sortie (power/refineries),
    // Allied ORCA jets strike visible high-value buildings.
    if !ty(AIRCRAFT).is_none() {
        if side == 2 && KD_DISK_ON {
            crate::tactical::disk::kd_disk_raid(yard_cell, frame);
        } else {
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
    }

    kd_ground_wave(yard_cell, frame, side);
}

/// Continuous ground attack: after a wave's visible building target dies,
/// idle committed survivors re-evaluate and attack the next visible building
/// without waiting for the wave cooldown. Minimum group size keeps the wave's
/// concentration; fog probes stay on the normal wave cadence.
const KD_GROUND_CONTINUE_ON: bool = true;
/// Committed units this close to home are left for home defense.
const KD_GROUND_CONTINUE_MIN_D2: i64 = 625;
/// Minimum idle committed units before moving on to the next target, so
/// survivors keep the wave's concentration instead of trickling in.
const KD_GROUND_CONTINUE_MIN: usize = 4;
/// Minimum frames between continuous-attack orders.
const KD_GROUND_CONTINUE_COOLDOWN: i64 = 600;

fn wave_units_record(tanks: &[Techno], sent: &[Techno]) {
    let mut kept = [0i64; 96];
    let mut kn = 0usize;
    for i in 0..KD_WAVE_UNIT.len() {
        let h = ld(&KD_WAVE_UNIT[i]);
        if h != 0 && tanks.iter().any(|u| u.0 == h) && kn < kept.len() {
            kept[kn] = h;
            kn += 1;
        }
    }
    for &u in sent {
        if u.0 == 0 || kept[..kn].contains(&u.0) || kn >= kept.len() {
            continue;
        }
        kept[kn] = u.0;
        kn += 1;
    }
    for i in 0..KD_WAVE_UNIT.len() {
        st(&KD_WAVE_UNIT[i], if i < kn { kept[i] } else { 0 });
    }
}

fn wave_unit_committed(unit: Techno) -> bool {
    for i in 0..KD_WAVE_UNIT.len() {
        if ld(&KD_WAVE_UNIT[i]) == unit.0 {
            return true;
        }
    }
    false
}

fn kd_ground_continue(yard_cell: Cell, frame: i64, tanks: &[Techno]) {
    if !KD_GROUND_CONTINUE_ON
        || ld(&THREAT_NEAR) >= 8
        || ld(&KD_WAVE_UNIT[0]) == 0
        || frame - ld(&KD_WAVE_CONTINUE_AT) < KD_GROUND_CONTINUE_COOLDOWN
    {
        return;
    }
    let active = ld(&KD_WAVE_TARGET_HANDLE);
    if active == 0 {
        return;
    }
    if get(Techno(active), on_map()).unwrap_or(0) != 0
        && get(Techno(active), Prop::HealthPercent).unwrap_or(0) > 0
    {
        return;
    }
    let mut ready = [Techno(NO_HANDLE); 96];
    let mut rn = 0usize;
    for &unit in tanks {
        if !wave_unit_committed(unit) || !lease_can_claim(unit, OrderOwner::Strike, frame) {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        if distance2(cell, yard_cell) <= KD_GROUND_CONTINUE_MIN_D2 {
            continue;
        }
        let m = get(unit, Prop::Mission).unwrap_or(-1);
        if m == Mission::Attack as i64
            || m == Mission::AttackMove as i64
            || m == Mission::Move as i64
        {
            continue;
        }
        if rn < ready.len() {
            ready[rn] = unit;
            rn += 1;
        }
    }
    if rn < KD_GROUND_CONTINUE_MIN {
        return;
    }
    let Some((target_b, tcell)) = kd_pick_enemy_building(yard_cell) else {
        return;
    };
    remember_enemy_building(tcell, frame);
    if send_order(me(), &Order::attack(&ready[..rn], target_b)).is_ok() {
        lease_claim(&ready[..rn], OrderOwner::Strike, frame, 600);
        st(&KD_WAVE_CONTINUE_AT, frame);
        st(&KD_WAVE_TARGET_HANDLE, target_b.0);
        st(&KD_WAVE_CONTINUE, ld(&KD_WAVE_CONTINUE) + 1);
        Line::new()
            .text("ironmarshal: wave continue n ")
            .num(rn as i64)
            .text(" target ")
            .num(i64::from(tcell.x()))
            .text(",")
            .num(i64::from(tcell.y()))
            .text(" total ")
            .num(ld(&KD_WAVE_CONTINUE))
            .log();
    }
}

/// Shared ground armor wave for every side: Prism (VEHICLE2) + main armor
/// (Grizzly/Rhino/YTNK) toward a visible building, else an explore probe.
fn kd_ground_wave(yard_cell: Cell, frame: i64, side: i64) {
    let mut tanks = [Techno(NO_HANDLE); 96];
    let mut tn = if ty(VEHICLE2).is_none() { 0 } else { collect(VEHICLE2, &mut tanks, 0) };
    tn = collect(VEHICLE, &mut tanks, tn.min(96));
    let armor_n = tn;
    tn = collect(SUPPORT, &mut tanks, tn.min(96));
    let v2_n = if ty(VEHICLE2).is_none() { 0 } else { count_standing(VEHICLE2) };
    let enough = if side == 1 {
        // Allied waves keep the Prism wing gate; the 12-tank gate fed the
        // "all" cell into the enemy defenses (DRAW 40000 -> LOSS 33255).
        v2_n >= 6 || armor_n >= 14
    } else if KD_WAVE_MIN_ON {
        armor_n >= 8
    } else {
        armor_n >= 14
    };
    let ground_delay = crate::policy::ground_wave_cooldown(side);
    let mut launched = false;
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
                    wave_units_record(&tanks[..tn.min(96)], &ready[..send]);
                    st(&KD_GROUND_AT, frame);
                    st(&KD_WAVE_TARGET_HANDLE, target_b.0);
                    st(&WAVES, ld(&WAVES) + 1);
                    launched = true;
                    Line::new()
                        .text("ironmarshal: ground wave ")
                        .num(ld(&WAVES))
                        .text(" sent ")
                        .num(send as i64)
                        .text(" target ")
                        .num(i64::from(tcell.x()))
                        .text(",")
                        .num(i64::from(tcell.y()))
                        .log();
                }
            } else {
                let go_cell = push_cell(yard_cell, frame, &tanks[..tn.min(96)]);
                if go_cell.0 != yard_cell.0 && order_attack_move(&ready[..send], go_cell) {
                    lease_claim(&ready[..send], OrderOwner::Strike, frame, 600);
                    wave_units_record(&tanks[..tn.min(96)], &ready[..send]);
                    st(&KD_GROUND_AT, frame);
                    st(&KD_WAVE_TARGET_HANDLE, 0);
                    st(&WAVES, ld(&WAVES) + 1);
                    launched = true;
                    Line::new()
                        .text("ironmarshal: ground wave ")
                        .num(ld(&WAVES))
                        .text(" sent ")
                        .num(send as i64)
                        .text(" probe ")
                        .num(i64::from(go_cell.x()))
                        .text(",")
                        .num(i64::from(go_cell.y()))
                        .log();
                }
            }
        }
    }
    if !launched {
        kd_ground_continue(yard_cell, frame, &tanks[..tn.min(96)]);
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

/// Kirov formation switch: spread the wing across visible enemy buildings in
/// a 2D slot grid (or a 2D probe grid in fog) and send attack-moves so they
/// bomb targets along the route instead of stacking on one building.
const KD_KIROV_FORMATION_ON: bool = true;
/// Small wings keep the direct focus attack; formation path bombing starts
/// once the wing is large enough to clear defenses on the way in.
const KD_KIROV_FORMATION_MIN: usize = 4;

fn kirov_formation_cell(target: Cell, ox: i64, oy: i64) -> Cell {
    let x = i64::from(target.x()) + ox;
    let y = i64::from(target.y()) + oy;
    if !(0..=u16::MAX as i64).contains(&x) || !(0..=u16::MAX as i64).contains(&y) {
        return target;
    }
    let cell = Cell::at(x as u16, y as u16);
    if cell.land_type().is_ok() { cell } else { target }
}

/// Probe/fallback grid spacing: wider when several structures are visible,
/// one-cell spacing for a lone target so the wing stays in bomb range.
fn kirov_formation_spacing() -> i64 {
    let n = ld(&ENEMY_BLD_N).clamp(0, crate::world_model::targets::BUILDING_SLOTS as i64);
    if n >= 4 { 3 } else if n >= 2 { 2 } else { 1 }
}

fn kirov_assign_find(unit: Techno) -> Option<usize> {
    let mut empty = None;
    for i in 0..KD_KIROV_ASSIGN_HANDLE.len() {
        if ld(&KD_KIROV_ASSIGN_HANDLE[i]) == unit.0 {
            return Some(i);
        }
        if ld(&KD_KIROV_ASSIGN_HANDLE[i]) == 0 && empty.is_none() {
            empty = Some(i);
        }
    }
    empty
}

fn kirov_assign_set(unit: Techno, dest: Cell, frame: i64) {
    if let Some(i) = kirov_assign_find(unit) {
        st(&KD_KIROV_ASSIGN_HANDLE[i], unit.0);
        st(&KD_KIROV_ASSIGN_DEST[i], dest.0);
        st(&KD_KIROV_ASSIGN_AT[i], frame);
    }
}

fn kirov_assigned(unit: Techno) -> (Cell, i64) {
    for i in 0..KD_KIROV_ASSIGN_HANDLE.len() {
        if ld(&KD_KIROV_ASSIGN_HANDLE[i]) == unit.0 {
            return (Cell(ld(&KD_KIROV_ASSIGN_DEST[i])), ld(&KD_KIROV_ASSIGN_AT[i]));
        }
    }
    (Cell(0), 0)
}

fn kirov_available(unit: Techno, cell: Cell, frame: i64) -> bool {
    let m = get(unit, Prop::Mission).unwrap_or(-1);
    if m == Mission::Attack as i64 {
        return false;
    }
    if m == Mission::Move as i64 || m == Mission::AttackMove as i64 {
        let (dest, at) = kirov_assigned(unit);
        if dest.0 == 0 {
            return true;
        }
        if distance2(cell, dest) <= 4 {
            return true;
        }
        if frame - at >= 9000 {
            return true;
        }
        return false;
    }
    true
}

/// Soviet Kirov strike wing: 2D formation path bombing on the active path;
/// the old single-target attack is kept behind the switch for ablation.
fn kd_soviet_air(yard_cell: Cell, frame: i64) {
    if ty(AIRCRAFT).is_none() {
        return;
    }
    let mut zeps = [Techno(NO_HANDLE); 64];
    let zn = collect(AIRCRAFT, &mut zeps, 0).min(64);
    if zn == 0 {
        return;
    }
    // Centroid of Kirovs for distance scoring and formation orientation.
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
    let target = kd_pick_enemy_building(front);
    if KD_KIROV_FORMATION_ON {
        if zn >= KD_KIROV_FORMATION_MIN {
            if let Some((_, tcell)) = target {
                remember_enemy_building(tcell, frame);
            }
            let mut bld_cells = [Cell::at(0, 0); crate::world_model::targets::BUILDING_SLOTS];
            let mut bld_n = 0usize;
            let slot_n = ld(&ENEMY_BLD_N).clamp(0, crate::world_model::targets::BUILDING_SLOTS as i64) as usize;
            for i in 0..slot_n {
                let h = ld(&ENEMY_BLD_SLOTS[i * 3]);
                let c = Cell(ld(&ENEMY_BLD_SLOTS[i * 3 + 1]));
                if h != 0
                    && c.0 != 0
                    && get(Techno(h), on_map()).unwrap_or(0) != 0
                    && bld_n < bld_cells.len()
                {
                    bld_cells[bld_n] = c;
                    bld_n += 1;
                }
            }
            let (probe_goal, probe) = if bld_n == 0 {
                let go_cell = push_cell(yard_cell, frame, &zeps[..zn]);
                if go_cell.0 == yard_cell.0 {
                    return;
                }
                (go_cell, 1i64)
            } else {
                (bld_cells[0], 0i64)
            };
            let force = ld(&KD_KIROV_SENT_N) < KD_KIROV_FORMATION_MIN as i64;
            let dx = i64::from(probe_goal.x()) - i64::from(front.x());
            let dy = i64::from(probe_goal.y()) - i64::from(front.y());
            let probe_spacing = kirov_formation_spacing();
            let (_, _, probe_offsets) = plan::kirov_formation_offsets(zn, probe_spacing, dx, dy);
            let mut sent = 0i64;
            for i in 0..zn {
                let unit = zeps[i];
                let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                    continue;
                };
                if !force && !kirov_available(unit, cell, frame) {
                    continue;
                }
                let dest = if bld_n > 0 {
                    let b = i % bld_n;
                    let g = i / bld_n;
                    let gc = (zn - 1 - b) / bld_n + 1;
                    let (_, _, offs) = plan::kirov_formation_offsets(gc, 1, 1, 0);
                    let (ox, oy) = offs[g.min(gc - 1)];
                    kirov_formation_cell(bld_cells[b], ox, oy)
                } else {
                    let (ox, oy) = probe_offsets[i];
                    kirov_formation_cell(probe_goal, ox, oy)
                };
                let (assigned, _) = kirov_assigned(unit);
                if !force
                    && assigned.0 == dest.0
                    && distance2(cell, dest) <= 4
                {
                    continue;
                }
                if send_order(me(), &Order::attack_move(&[unit], dest)).is_ok() {
                    kirov_assign_set(unit, dest, frame);
                    sent += 1;
                }
            }
            if force || sent > 0 {
                st(&KD_KIROV_SENT_N, zn as i64);
            }
            if sent > 0 {
                st(&KD_RAIDS, ld(&KD_RAIDS) + 1);
                st(&KD_KIROV_FORMATIONS, ld(&KD_KIROV_FORMATIONS) + 1);
                st(&KD_KIROV_ORDERS, ld(&KD_KIROV_ORDERS) + sent);
                Line::new()
                    .text("ironmarshal: kirov formation n ")
                    .num(sent)
                    .text(" wing ")
                    .num(zn as i64)
                    .text(" bld ")
                    .num(bld_n as i64)
                    .text(" goal ")
                    .num(i64::from(probe_goal.x()))
                    .text(",")
                    .num(i64::from(probe_goal.y()))
                    .text(" probe ")
                    .num(probe)
                    .text(" force ")
                    .num(if force { 1 } else { 0 })
                    .log();
            }
            return;
        }
        st(&KD_KIROV_SENT_N, 0);
    }

    if let Some((target_b, tcell)) = target {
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
