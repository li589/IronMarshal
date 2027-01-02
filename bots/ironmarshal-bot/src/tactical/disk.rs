//! Active Yuri Floating Disc drain sorties.
//!
//! Discs hover over drainable enemy power plants and refineries long enough
//! to drain credits/power, then return home on HP loss, target death or the
//! sortie timer. One order per sortie avoids resetting the disc's path while
//! its drain link is active.

use crate::*;
use crate::world_model::targets::{BUILDING_SLOTS, kd_pick_enemy_building};

fn is_drainable_type(bt: i64) -> bool {
    if bt == 0 {
        return false;
    }
    for side in 0..SIDES.len() {
        if ld(&TYPES[side][POWER]) == bt || ld(&TYPES[side][REFINERY]) == bt {
            return true;
        }
    }
    false
}

fn kd_pick_disc_target(from: Cell) -> Option<(Techno, Cell)> {
    let n = ld(&ENEMY_BLD_N).clamp(0, BUILDING_SLOTS as i64) as usize;
    let mut best: Option<(Techno, Cell, i64)> = None;
    for i in 0..n {
        let base = i * 3;
        let handle = ld(&ENEMY_BLD_SLOTS[base]);
        if handle == 0 {
            continue;
        }
        let b = Techno(handle);
        if get(b, on_map()).unwrap_or(0) == 0 {
            continue;
        }
        let bt = get(b, Prop::Type).unwrap_or(0);
        if !is_drainable_type(bt) {
            continue;
        }
        let cell = Cell(ld(&ENEMY_BLD_SLOTS[base + 1]));
        let w = ld(&ENEMY_BLD_SLOTS[base + 2]);
        let score = w * 100_000 - distance2(cell, from) * 8;
        if best.map_or(true, |(_, _, bs)| score > bs) {
            best = Some((b, cell, score));
        }
    }
    best.map(|(b, c, _)| (b, c))
        .or_else(|| kd_pick_enemy_building(from))
}

pub(crate) fn kd_disk_raid(yard_cell: Cell, frame: i64) {
    if !KD_DISK_ON || ld(&SIDE) != 2 {
        return;
    }
    let mut wing = [Techno(NO_HANDLE); 16];
    let len = collect(AIRCRAFT, &mut wing, 0).min(16);
    if len == 0 {
        st(&KD_DISK_SINCE, 0);
        st(&KD_DISK_TARGET, 0);
        return;
    }
    let mut hp_sum = 0i64;
    for &u in &wing[..len] {
        hp_sum += get(u, Prop::HealthPercent).unwrap_or(0);
    }
    if ld(&KD_DISK_SINCE) > 0 {
        let target = Techno(ld(&KD_DISK_TARGET));
        let target_alive = !target.is_none()
            && get(target, on_map()).unwrap_or(0) != 0
            && get(target, Prop::HealthPercent).unwrap_or(0) > 0;
        let start_hp = ld(&KD_DISK_START_HP).max(1);
        let hp_loss = (ld(&KD_DISK_START_HP) - hp_sum).max(0) * 100 / start_hp;
        let elapsed = frame - ld(&KD_DISK_SINCE);
        if decision::disk_should_return(elapsed, hp_loss, target_alive) {
            let _ = send_order(me(), &Order::move_to(&wing[..len], yard_cell));
            st(&KD_DISK_SINCE, 0);
            st(&KD_DISK_TARGET, 0);
            st(&KD_DISK_UNTIL, frame + 1800);
            st(&KD_DISK_RETURNS, ld(&KD_DISK_RETURNS) + 1);
            Line::new()
                .text("ironmarshal: disk return wing ")
                .num(len as i64)
                .text(" hp_loss ")
                .num(hp_loss)
                .log();
        }
        return;
    }
    if frame < ld(&KD_DISK_UNTIL) || len < 3 {
        return;
    }
    let Some((target_b, tcell)) = kd_pick_disc_target(yard_cell) else {
        return;
    };
    if send_order(me(), &Order::attack(&wing[..len], target_b)).is_ok() {
        st(&KD_DISK_SINCE, frame);
        st(&KD_DISK_TARGET, target_b.0);
        st(&KD_DISK_START_HP, hp_sum);
        st(&KD_DISK_SORTIES, ld(&KD_DISK_SORTIES) + 1);
        st(&S6_DISC_DRAIN, ld(&S6_DISC_DRAIN) + 1);
        Line::new()
            .text("ironmarshal: disk drain sortie wing ")
            .num(len as i64)
            .text(" target ")
            .num(i64::from(tcell.x()))
            .text(",")
            .num(i64::from(tcell.y()))
            .text(" count ")
            .num(ld(&KD_DISK_SORTIES))
            .log();
    }
}
