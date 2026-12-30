//! Bounded squad task lifecycle: a small ore-field escort and the home reserve.

use crate::*;

/// Escort size: two units, never more. A small escort must not replace the
/// home defense or the attack wave.
pub(crate) const ESCORT_SIZE: usize = 2;
/// Combat units kept back from escorts.
pub(crate) const RESERVE_MIN: i64 = 4;
/// Visible enemies within 12 cells of an own refinery or harvester make it a
/// threatened site.
pub(crate) const SITE_RADIUS2: i64 = 144;
/// Escort stays on the task until the site has been clear this long.
const CLEAR_FRAMES: i64 = 180;
/// An escort that has not finished by then is released.
const MAX_TASK_FRAMES: i64 = 2400;
/// Dispatch cooldown.
const DISPATCH_COOLDOWN: i64 = 300;

/// One task slot per seat: Idle -> Active -> Idle. Home defense and the
/// attack waves still order every unit they collect, so the escort never
/// overrides them.
pub(crate) fn kd_ore_escort(yard_cell: Cell, frame: i64) {
    if frame % 45 >= 15 {
        return;
    }
    if ld(&SQUAD_TASK) == 0 {
        dispatch(frame);
        return;
    }
    let mut alive = 0i64;
    for slot in SQUAD_UNITS.iter() {
        let handle = ld(slot);
        if handle == 0 {
            continue;
        }
        if get(Techno(handle), on_map()).unwrap_or(0) != 0 {
            alive += 1;
        } else {
            st(slot, 0);
        }
    }
    if ld(&ORE_THREAT) > 0 {
        st(&SQUAD_CLEAR_AT, 0);
    } else if ld(&SQUAD_CLEAR_AT) == 0 {
        st(&SQUAD_CLEAR_AT, frame);
    }
    let clear_at = ld(&SQUAD_CLEAR_AT);
    let done = alive == 0
        || (clear_at != 0 && frame - clear_at >= CLEAR_FRAMES)
        || frame - ld(&SQUAD_START) >= MAX_TASK_FRAMES;
    if done {
        release(frame);
    }
    let _ = yard_cell;
}

fn release(frame: i64) {
    st(&SQUAD_TASK, 0);
    st(&SQUAD_AT, frame);
    st(&SQUAD_RELEASED, ld(&SQUAD_RELEASED) + 1);
    for slot in SQUAD_UNITS.iter() {
        st(slot, 0);
    }
}

fn dispatch(frame: i64) {
    if frame - ld(&SQUAD_AT) < DISPATCH_COOLDOWN {
        return;
    }
    if ld(&ORE_THREAT) <= 0 {
        return;
    }
    let site = Cell(ld(&ORE_THREAT_CELL));
    if site.0 == 0 {
        return;
    }
    let army = count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(INFANTRY)
        + count_standing(INFANTRY2)
        + count_standing(ANTI_AIR);
    if army < RESERVE_MIN + ESCORT_SIZE as i64 {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 64];
    let mut n = collect(VEHICLE2, &mut units, 0);
    n = collect(VEHICLE, &mut units, n);
    n = collect(INFANTRY2, &mut units, n);
    n = collect(ANTI_AIR, &mut units, n);
    n = collect(INFANTRY, &mut units, n);
    let mut picked = [Techno(NO_HANDLE); ESCORT_SIZE];
    let mut picked_d = [i64::MAX; ESCORT_SIZE];
    let mut picked_n = 0usize;
    for &unit in &units[..n] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let d = distance2(cell, site);
        if picked_n == ESCORT_SIZE && d >= picked_d[ESCORT_SIZE - 1] {
            continue;
        }
        let mut at = picked_n.min(ESCORT_SIZE - 1);
        if picked_n < ESCORT_SIZE {
            picked_n += 1;
            at = picked_n - 1;
        }
        while at > 0 && picked_d[at - 1] > d {
            picked_d[at] = picked_d[at - 1];
            picked[at] = picked[at - 1];
            at -= 1;
        }
        picked_d[at] = d;
        picked[at] = unit;
    }
    if picked_n == 0 {
        return;
    }
    st(&SQUAD_AT, frame);
    st(&SQUAD_TASK, 1);
    st(&SQUAD_START, frame);
    st(&SQUAD_CLEAR_AT, 0);
    st(&SQUAD_CELL, site.0);
    for i in 0..ESCORT_SIZE {
        st(&SQUAD_UNITS[i], if i < picked_n { picked[i].0 } else { 0 });
    }
    st(&SQUAD_DISPATCHED, ld(&SQUAD_DISPATCHED) + 1);
    let enemy = Techno(ld(&ORE_THREAT_ENEMY));
    if !enemy.is_none() && send_order(me(), &Order::attack(&picked[..picked_n], enemy)).is_ok() {
        return;
    }
    let _ = order_attack_move(&picked[..picked_n], site);
}
