//! Active air strikes and ground waves. Only visible objects are direct targets.

use crate::*;
use crate::world_model::targets::kd_pick_enemy_building;

/// Non-Soviet strikes: fly/aircraft strikes + ground tank pushes.
fn kd_air_strikes_other(yard_cell: Cell, frame: i64) {
    if frame - ld(&KD_SW_ARMY_AT) < 300 {
        return;
    }
    st(&KD_SW_ARMY_AT, frame);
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
                st(&KD_LAST_ENEMY_BLD, tcell.0);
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
            } else if ld(&KD_LAST_ENEMY_BLD) != 0 {
                let go_cell = Cell(ld(&KD_LAST_ENEMY_BLD));
                let mut idle_z = [Techno(NO_HANDLE); 64];
                let mut iz = 0usize;
                for &z in &zeps[..zn] {
                    let m = get(z, Prop::Mission).unwrap_or(-1);
                    if m != Mission::Attack as i64 && iz < 64 {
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

    // Ground armor pushes: Prism (VEHICLE2) + Grizzly/YTNK toward key targets.
    let mut tanks = [Techno(NO_HANDLE); 96];
    let mut tn = if ty(VEHICLE2).is_none() { 0 } else { collect(VEHICLE2, &mut tanks, 0) };
    tn = collect(VEHICLE, &mut tanks, tn.min(96));
    let v2_n = if ty(VEHICLE2).is_none() { 0 } else { count_standing(VEHICLE2) };
    let enough = if side == 1 { v2_n >= 6 || tn >= 14 } else { tn >= 14 };
    let ground_delay = crate::policy::ground_wave_cooldown(side);
    if enough && frame - ld(&KD_GROUND_AT) >= ground_delay && ld(&THREAT_NEAR) < 8 {
        let tn_send = tn.min(24);
        let send = tn_send - (tn_send / 4).max(1);
        if let Some((target_b, _)) = kd_pick_enemy_building(yard_cell) {
            if send_order(me(), &Order::attack(&tanks[..send], target_b)).is_ok() {
                st(&KD_GROUND_AT, frame);
                st(&WAVES, ld(&WAVES) + 1);
            }
        } else if ld(&KD_LAST_ENEMY_BLD) != 0 {
            if order_attack_move(&tanks[..send], Cell(ld(&KD_LAST_ENEMY_BLD))) {
                st(&KD_GROUND_AT, frame);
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
        st(&KD_LAST_ENEMY_BLD, tcell.0);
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
        if iz > 0 {
            if send_order(me(), &Order::attack(&idle_z[..iz], target_b)).is_ok() {
                st(&KD_RAIDS, ld(&KD_RAIDS) + 1);
            }
        }
        return;
    }

    // No visible enemy building right now: push Kirovs to last known enemy base
    // sector (attack-move reveals fog and auto-acquires structures on arrival).
    let go_cell = if ld(&KD_LAST_ENEMY_BLD) != 0 {
        Cell(ld(&KD_LAST_ENEMY_BLD))
    } else {
        // Explore a public waypoint far from yard.
        let mut chosen = yard_cell;
        for i in 0..8 {
            let n = ((ld(&KD_SCOUT_IDX) + i as i64).rem_euclid(8)) as u32;
            if let Ok(c) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                if distance2(c, yard_cell) > 900 {
                    chosen = c;
                    break;
                }
            }
        }
        chosen
    };
    if go_cell.0 != yard_cell.0 {
        // Send Kirovs that are far from the goal / sitting idle.
        let mut idle_z = [Techno(NO_HANDLE); 64];
        let mut iz = 0usize;
        for &z in &zeps[..zn] {
            let m = get(z, Prop::Mission).unwrap_or(-1);
            if m != Mission::Attack as i64 && iz < 64 {
                idle_z[iz] = z;
                iz += 1;
            }
        }
        if iz > 0 {
            let _ = order_attack_move(&idle_z[..iz], go_cell);
        }
    }
}
