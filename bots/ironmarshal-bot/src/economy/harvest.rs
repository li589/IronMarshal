//! Active harvester logistics, Yuri slave-miner handling and ore survey.

use crate::*;
use crate::economy::production::kd_ref_count;

/// Frames a harvester may stay in one cell before it counts as stuck.
const HARV_IDLE_FRAMES: i64 = 900;
/// Minimum frames between recovery orders for one harvester.
const HARV_RETRY_FRAMES: i64 = 300;
fn cached_ore_target(
    from: Cell,
    refs: &[Cell],
    used: &[Cell],
    harvester_cells: &[Cell],
    for_yuri: bool,
    exclude: Cell,
) -> Option<Cell> {
    let n = ld(&ORE_CELL_CACHE_N).clamp(0, 16) as usize;
    let intel_age = i64::from(frame()) - ld(&INTEL_FRAME);
    let intel = Cell(ld(&INTEL_CELL));
    let peak = Cell(ld(&ENEMY_PEAK_CELL));
    let mut best: Option<Cell> = None;
    let mut best_score = i64::MIN;
    for i in 0..n {
        let cell = Cell(ld(&ORE_CELL_CACHE[i]));
        if cell.0 == 0 {
            continue;
        }
        if distance2(cell, from) > 3600 {
            continue;
        }
        let mut near_ref = i64::MAX / 4;
        for &r in refs {
            let d2 = distance2(cell, r);
            if d2 < near_ref {
                near_ref = d2;
            }
        }
        let d2 = distance2(cell, from);
        let mut score = -d2 - near_ref / 2;
        if intel.0 != 0 && intel_age < 18000 && distance2(cell, intel) <= 900 {
            score -= 60000 * (18000 - intel_age.max(9000)) / 9000;
        }
        if peak.0 != 0 && intel_age < 18000 && distance2(cell, peak) <= 625 {
            score -= 30000 * (18000 - intel_age.max(9000)) / 9000;
        }
        let mut crowd = 0i64;
        for &h in harvester_cells {
            if h.0 != 0 && distance2(cell, h) <= 36 {
                crowd += 1;
            }
        }
        score -= crowd * 12000;
        if for_yuri {
            let mut claimed = 0i64;
            for &r in refs {
                if distance2(cell, r) <= 100 {
                    claimed += 1;
                }
            }
            score -= claimed * 24000;
        }
        for &u in used {
            if u.0 != 0 && distance2(cell, u) <= 25 {
                score -= 40000;
            }
        }
        if exclude.0 != 0 && distance2(cell, exclude) <= 4 {
            score -= 30000;
        }
        if score > best_score {
            best_score = score;
            best = Some(cell);
        }
    }
    best
}

fn harv_slot(unit: Techno) -> Option<usize> {
    let mut empty = None;
    for i in 0..HARV_IDLE_HANDLE.len() {
        if ld(&HARV_IDLE_HANDLE[i]) == unit.0 {
            return Some(i);
        }
        if ld(&HARV_IDLE_HANDLE[i]) == 0 && empty.is_none() {
            empty = Some(i);
        }
    }
    empty
}

fn track_cell(slot: usize, unit: Techno, cell: Cell, frame: i64) {
    if ld(&HARV_IDLE_HANDLE[slot]) != unit.0 || ld(&HARV_IDLE_CELL[slot]) != cell.0 {
        st(&HARV_IDLE_HANDLE[slot], unit.0);
        st(&HARV_IDLE_CELL[slot], cell.0);
        st(&HARV_IDLE_SINCE[slot], frame);
        st(&HARV_IDLE_RETRY_AT[slot], frame - 100000);
    }
}

fn nearest_cell(from: Cell, cells: &[Cell]) -> Option<Cell> {
    let mut best: Option<Cell> = None;
    let mut best_d2 = i64::MAX;
    for &c in cells {
        if c.0 == 0 {
            continue;
        }
        let d2 = distance2(from, c);
        if d2 < best_d2 {
            best_d2 = d2;
            best = Some(c);
        }
    }
    best
}

fn dock_cells(yard_cell: Cell) -> ([Cell; 12], usize) {
    let mut docks = [Cell::at(0, 0); 12];
    let mut n = 0usize;
    let mut refs = [Techno(NO_HANDLE); 6];
    let rn = collect(REFINERY, &mut refs, 0).min(6);
    for &r in &refs[..rn] {
        if let Ok(c) = get(r, Prop::Cell).map(Cell) {
            if n < docks.len() {
                docks[n] = c;
                n += 1;
            }
        }
    }
    let mut yards = [Techno(NO_HANDLE); 4];
    let yn = collect(YARD, &mut yards, 0).min(4);
    for &y in &yards[..yn] {
        if let Ok(c) = get(y, Prop::Cell).map(Cell) {
            if n < docks.len() && !docks[..n].contains(&c) {
                docks[n] = c;
                n += 1;
            }
        }
    }
    if n == 0 && yard_cell.0 != 0 {
        docks[0] = yard_cell;
        n = 1;
    }
    (docks, n)
}

fn issue_harvest(unit: Techno, target: Cell, slot: usize, frame: i64) -> bool {
    if send_order(me(), &Order::harvest(&[unit], target)).is_ok() {
        st(&HARV_IDLE_RETRY_AT[slot], frame);
        st(&HARV_IDLE_SINCE[slot], frame);
        st(&HARV_IDLE_RECOVERED, ld(&HARV_IDLE_RECOVERED) + 1);
        true
    } else {
        false
    }
}

fn kd_harvester_standard(yard_cell: Cell, frame: i64) {
    let mut harvesters = [Techno(NO_HANDLE); 16];
    let len = collect(HARVESTER, &mut harvesters, 0).min(16);
    if len == 0 {
        return;
    }
    let mut harv_cells = [Cell::at(0, 0); 16];
    for i in 0..len {
        if let Ok(c) = get(harvesters[i], Prop::Cell).map(Cell) {
            harv_cells[i] = c;
        }
    }
    let mut docks = [Cell::at(0, 0); 12];
    let mut dock_n = 0usize;
    let mut logistics_ready = false;
    let mut used = [Cell::at(0, 0); 8];
    let mut used_n = 0usize;
    let mut recovered = 0i64;
    let mut idle_n = 0i64;
    for &unit in &harvesters[..len] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let Some(slot) = harv_slot(unit) else {
            continue;
        };
        track_cell(slot, unit, cell, frame);
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        let storage = get(unit, Prop::Storage).unwrap_or(0);
        let idle_mission = mission == Mission::Guard as i64
            || mission == Mission::AreaGuard as i64
            || mission == Mission::Stop as i64
            || mission == Mission::Sleep as i64;
        let idle_candidate = idle_mission
            || (storage == 0
                && mission != Mission::Harvest as i64
                && mission != Mission::Return as i64
                && mission != Mission::Move as i64
                && mission != Mission::AttackMove as i64);
        let idle = idle_candidate && get(unit, Prop::Moving).unwrap_or(1) == 0;
        let retry_ok = frame - ld(&HARV_IDLE_RETRY_AT[slot]) >= HARV_RETRY_FRAMES;
        let same_cell = frame - ld(&HARV_IDLE_SINCE[slot]);
        let idle_due = idle && storage == 0 && same_cell >= HARV_IDLE_FRAMES && retry_ok;
        if !idle_due {
            continue;
        }
        if !logistics_ready {
            let (d, dn) = dock_cells(yard_cell);
            docks = d;
            dock_n = dn;
            logistics_ready = true;
        }
        let refs = &docks[..dock_n];
        if let Some(dock) = nearest_cell(cell, refs) {
            if distance2(cell, dock) <= 36 {
                continue;
            }
        }
        let target = cached_ore_target(
            cell,
            refs,
            &used[..used_n],
            &harv_cells[..len],
            false,
            Cell(0),
        );
        if let Some(target) = target {
            if issue_harvest(unit, target, slot, frame) {
                if used_n < used.len() {
                    used[used_n] = target;
                    used_n += 1;
                }
                idle_n += 1;
                recovered += 1;
            }
        } else if let Some(dock) = nearest_cell(cell, refs) {
            if distance2(cell, dock) > 64
                && send_order(me(), &Order::move_to(&[unit], dock)).is_ok()
            {
                st(&HARV_IDLE_RETRY_AT[slot], frame);
                st(&HARV_IDLE_SINCE[slot], frame);
                st(&HARV_IDLE_RECOVERED, ld(&HARV_IDLE_RECOVERED) + 1);
                idle_n += 1;
                recovered += 1;
            }
        }
    }
    if recovered > 0 {
        Line::new()
            .text("ironmarshal: harv logistics idle ")
            .num(idle_n)
            .text(" total ")
            .num(ld(&HARV_IDLE_RECOVERED))
            .log();
    }
}

fn kd_yuri_slave_logistics(yard_cell: Cell, frame: i64) {
    let mut miners = [Techno(NO_HANDLE); 8];
    let len = collect(HARVESTER, &mut miners, 0).min(8);
    if len == 0 {
        return;
    }
    let mut miner_cells = [Cell::at(0, 0); 8];
    for i in 0..len {
        if let Ok(c) = get(miners[i], Prop::Cell).map(Cell) {
            miner_cells[i] = c;
        }
    }
    let mut docks = [Cell::at(0, 0); 12];
    let mut dock_n = 0usize;
    let mut logistics_ready = false;
    let mut used = [Cell::at(0, 0); 4];
    let mut used_n = 0usize;
    let mut dispatched = 0i64;
    for &unit in &miners[..len] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let Some(slot) = harv_slot(unit) else {
            continue;
        };
        track_cell(slot, unit, cell, frame);
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        let idle_mission = mission == Mission::Guard as i64
            || mission == Mission::AreaGuard as i64
            || mission == Mission::Stop as i64
            || mission == Mission::Sleep as i64;
        let idle = idle_mission && get(unit, Prop::Moving).unwrap_or(1) == 0;
        let retry_ok = frame - ld(&HARV_IDLE_RETRY_AT[slot]) >= HARV_RETRY_FRAMES;
        let same_cell = frame - ld(&HARV_IDLE_SINCE[slot]);
        if !idle || same_cell < HARV_IDLE_FRAMES || !retry_ok {
            continue;
        }
        if !logistics_ready {
            let (d, dn) = dock_cells(yard_cell);
            docks = d;
            dock_n = dn;
            logistics_ready = true;
        }
        let refs = &docks[..dock_n];
        let target = cached_ore_target(
            cell,
            refs,
            &used[..used_n],
            &miner_cells[..len],
            true,
            cell,
        );
        if let Some(target) = target {
            if send_order(me(), &Order::harvest(&[unit], target)).is_ok() {
                st(&HARV_IDLE_RETRY_AT[slot], frame);
                st(&HARV_IDLE_SINCE[slot], frame);
                st(&HARV_YURI_DISPATCH, ld(&HARV_YURI_DISPATCH) + 1);
                st(&HARV_IDLE_RECOVERED, ld(&HARV_IDLE_RECOVERED) + 1);
                if used_n < used.len() {
                    used[used_n] = target;
                    used_n += 1;
                }
                dispatched += 1;
            }
        }
    }
    if dispatched > 0 {
        Line::new()
            .text("ironmarshal: yuri smin dispatch ")
            .num(dispatched)
            .text(" total ")
            .num(ld(&HARV_YURI_DISPATCH))
            .log();
    }
}

pub(crate) fn kd_harvester_logistics(yard_cell: Cell, frame: i64) {
    if !ECO_LOGISTICS_ON {
        kd_harvester_bridge(frame);
        return;
    }
    if ld(&SIDE) == 2 {
        kd_yuri_slave_logistics(yard_cell, frame);
    } else {
        kd_harvester_standard(yard_cell, frame);
    }
}

/// Periodic visible ore survey around owned yards/refineries. Production and
/// building rules consume the count to stop adding refineries/harvesters once
/// the local fields are drained.
pub(crate) fn kd_eco_survey(yard_cell: Cell, frame: i64) {
    if frame < 3000 || frame - ld(&ECO_ORE_FRAME) < ECO_ORE_SCAN_FRAMES {
        return;
    }
    if budget_left() < 250_000 {
        return;
    }
    st(&ECO_ORE_FRAME, frame);
    st(&ECO_ORE_YARD, yard_cell.0);
    let house = me();
    let mut find = Find::cells()
        .near(yard_cell, plan::DOCTRINE.ore_radius * 256)
        .seen_by(house)
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut len = 0usize;
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        len += count;
        if next == 0 || len >= 64 {
            break;
        }
        after = next;
    }
    st(&ECO_ORE_CELLS, len as i64);
    let refs = kd_ref_count();
    let harv = count_standing(HARVESTER);
    let want = plan::eco_harvester_target(refs, len as i64);
    st(&ECO_HARV_WANT, want);
    Line::new()
        .text("ironmarshal: eco survey ore ")
        .num(len as i64)
        .text(" refs ")
        .num(refs)
        .text(" harv ")
        .num(harv)
        .text(" want ")
        .num(want)
        .text(" money ")
        .num(get(house, Prop::Money).unwrap_or(0))
        .log();
}
