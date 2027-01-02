//! Active factory queues and construction: one item per settled queue.

use crate::*;

fn kd_napsis_ty() -> TypeRef {
    TypeRef::techno_type("NAPSIS").unwrap_or(TypeRef(0))
}

fn kd_has_napsis() -> bool {
    let t = kd_napsis_ty();
    !t.is_none() && !owned(me(), t).is_none()
}

fn kd_pending_prod(house: House, kind: i64, type_ref: TypeRef) -> i64 {
    if type_ref.is_none() {
        return 0;
    }
    let (queued, ready, ty_now) = match kind {
        3 => (
            get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0),
            get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0),
            get(house, Prop::Factory_Vehicle_Type).unwrap_or(0),
        ),
        4 => (
            get(house, Prop::Factory_Building_Queued).unwrap_or(0),
            get(house, Prop::Factory_Building_Ready).unwrap_or(0),
            get(house, Prop::Factory_Building_Type).unwrap_or(0),
        ),
        _ => (0, 0, 0),
    };
    if (queued != 0 || ready != 0) && ty_now == type_ref.0 { 1 } else { 0 }
}

/// Effective enemy-air expectation for AA production: remembered visible air
/// for a long window, else a standing floor once radar stands.
pub(crate) fn kd_eff_air(radar: bool) -> i64 {
    if i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 9000 {
        ld(&ENEMY_AIR).max(ld(&AIR_INTEL_COUNT))
    } else if radar {
        1
    } else {
        ld(&ENEMY_AIR)
    }
}

/// Reactive AA infantry (Soviet Flak Trooper / Allied Guardian GI) while enemy
/// air is visible or remembered. Yuri Brutes are assault infantry, not AA.
pub(crate) fn kd_aa_infantry(frame: i64) {
    let side = ld(&SIDE);
    if side == 2 || ty(INFANTRY2).is_none() || count_standing(BARRACKS) == 0 {
        return;
    }
    let eff_air = kd_eff_air(count_standing(RADAR) > 0);
    // Two remembered aircraft are enough to start reactive AA; waiting for
    // three let early Kirov pairs destroy yards on Death1 and Roulette.
    if eff_air < 2 {
        return;
    }
    let want = decision::aa_want(eff_air, side).min(4);
    if count_standing(INFANTRY2) >= want {
        return;
    }
    let house = me();
    let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    let it = get(house, Prop::Factory_Infantry_Type).unwrap_or(0);
    if iq != 0 || it != 0 || frame - ld(&KD_AA_INF_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }
    if send_order(house, &Order::queue_production(ty(INFANTRY2))).is_ok() {
        st(&KD_AA_INF_AT, frame);
    }
}

fn kd_resell_present() -> bool {
    let h = ld(&KD_RESELL_HANDLE);
    if h == 0 {
        return false;
    }
    let mut refs = [Techno(NO_HANDLE); 8];
    let n = collect(REFINERY, &mut refs, 0).min(8);
    let mut alive = false;
    for &b in &refs[..n] {
        if b.0 == h {
            alive = true;
            break;
        }
    }
    if !alive {
        st(&KD_RESELL_HANDLE, 0);
    }
    alive
}

/// Standing permanent refineries (a temporary build-sell refinery does not
/// count toward the ore-field cap or the harvester target).
pub(crate) fn kd_ref_count() -> i64 {
    let n = count_standing(REFINERY);
    if kd_resell_present() { (n - 1).max(0) } else { n }
}

/// Yuri mines: YAREFN refineries (built or deployed SMIN) plus SMIN vehicles
/// plus pending ones; each one is both refinery and harvester.
fn kd_yuri_mines(house: House) -> i64 {
    kd_ref_count()
        + count_standing(HARVESTER)
        + kd_pending_prod(house, 3, ty(HARVESTER))
        + kd_pending_prod(house, 4, ty(REFINERY))
}

/// Clear a sustained blocked war-factory exit: a ready product whose
/// Cell stays 0,0 (in factory limbo) means TakeProduct cannot place it.
/// Scatter nearby own units first, otherwise sell the cheapest own
/// building covering the stock RA2 exit cell (factory Location + 5,1).
fn kd_vehicle_exit_watch(house: House, frame: i64, ready: bool) {
    if !ready {
        st(&KD_VEH_READY_SINCE, -1);
        return;
    }
    if ld(&KD_VEH_READY_SINCE) < 0 {
        st(&KD_VEH_READY_SINCE, frame);
        return;
    }
    if frame - ld(&KD_VEH_READY_SINCE) < 600 || frame - ld(&KD_EXIT_CLEAR_AT) < 600 {
        return;
    }
    st(&KD_EXIT_CLEAR_AT, frame);
    let mut factories = [Techno(NO_HANDLE); 8];
    let flen = collect(WAR_FACTORY, &mut factories, 0);
    let mut best: Option<Techno> = None;
    let mut best_cost = i64::MAX;
    let mut exit_cell = Cell(0);
    let mut factory_cell = Cell(0);
    for &factory in &factories[..flen] {
        let Ok(fc) = get(factory, Prop::Cell).map(Cell) else {
            continue;
        };
        let ex = Cell::at((i64::from(fc.x()) + 5).clamp(2, 249) as u16, (i64::from(fc.y()) + 1).clamp(2, 249) as u16);
        for slot in [POWER, DEFENSE, RADAR, LAB, BARRACKS, REFINERY, AA_DEFENSE, DEPOT] {
            let mut buf = [Techno(NO_HANDLE); 16];
            let n = collect(slot, &mut buf, 0);
            for &b in &buf[..n] {
                let Ok(bc) = get(b, Prop::Cell).map(Cell) else {
                    continue;
                };
                let dx = i64::from(ex.x()) - i64::from(bc.x());
                let dy = i64::from(ex.y()) - i64::from(bc.y());
                if (0..=4).contains(&dx) && (0..=2).contains(&dy) {
                    let cost = get(Techno(get(b, Prop::Type).unwrap_or(0)), Prop::Cost).unwrap_or(1000);
                    if cost < best_cost {
                        best_cost = cost;
                        best = Some(b);
                        exit_cell = ex;
                        factory_cell = fc;
                    }
                }
            }
        }
    }
    if let Some(blocker) = best {
        if send_order(house, &Order::sell(&[blocker])).is_ok() {
            st(&KD_EXIT_SELLS, ld(&KD_EXIT_SELLS) + 1);
            st(&KD_EXIT_CLEARS, ld(&KD_EXIT_CLEARS) + 1);
            Line::new()
                .text("ironmarshal: exit clear sold blocker cost ")
                .num(best_cost)
                .text(" exit ")
                .num(i64::from(exit_cell.x()))
                .text(",")
                .num(i64::from(exit_cell.y()))
                .text(" factory ")
                .num(i64::from(factory_cell.x()))
                .text(",")
                .num(i64::from(factory_cell.y()))
                .text(" held ")
                .num(frame - ld(&KD_VEH_READY_SINCE))
                .log();
            return;
        }
    }
    // No covering building: scatter own units standing on/near the exit.
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect_army(&mut units);
    n = collect(HARVESTER, &mut units, n);
    let mut moved = 0i64;
    for &unit in &units[..n] {
        let Ok(uc) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        if exit_cell.0 != 0 && distance2(uc, exit_cell) <= 16 {
            let dx = if uc.x() < exit_cell.x() { -8i64 } else { 8 };
            let dy = if uc.y() < exit_cell.y() { -8i64 } else { 8 };
            let ring = Cell::at(
                (i64::from(exit_cell.x()) + dx).clamp(2, 249) as u16,
                (i64::from(exit_cell.y()) + dy).clamp(2, 249) as u16,
            );
            if send_order(house, &Order::move_to(&[unit], ring)).is_ok() {
                moved += 1;
            }
        }
    }
    if moved > 0 {
        st(&KD_EXIT_CLEARS, ld(&KD_EXIT_CLEARS) + 1);
        Line::new()
            .text("ironmarshal: exit clear scattered units ")
            .num(moved)
            .log();
    }
}

/// Safe multi-base gate: only when the home base is stable (standing
/// war factory, at least three refineries, a real army, no near threat,
/// not defending) and the house can actually spare 3000 credits at an
/// idle factory window. Standard decisive matches keep credits pinned
/// near zero, so this never delays early offense or flips wins; long
/// games with a strong economy unlock a second base.
fn kd_expand_strong(refineries: i64, frame: i64) -> bool {
    ECO_EXPANSION_ON
        && !ty(MCV).is_none()
        && frame >= 35000
        && ld(&RELOCATE_CELL) == 0
        && ld(&EXPAND_CELL) == 0
        && frame - ld(&RELOCATE_ARRIVED_FRAME) >= 3000
        && frame - ld(&EXPAND_QUEUED_FRAME) >= 2700
        && count_standing(YARD) == 1
        && count_standing(MCV) == 0
        && count_standing(WAR_FACTORY) > 0
        && refineries >= 3
        && army_size() >= 16
        && mode() != Mode::Defend
        && ld(&THREAT_NEAR) < 2
}

fn kd_expand_depot_ok() -> bool {
    count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0)
}

fn kd_expand_mcv_due(house: House, refineries: i64, frame: i64) -> bool {
    kd_expand_strong(refineries, frame)
        && kd_expand_depot_ok()
        && get(house, Prop::Money).unwrap_or(0) >= 3000
}

fn kd_ore_survey_page(house: House, frame: i64) {
    let yard_cell = Cell(ld(&KD_YARD_POS));
    if ld(&KD_ECO_SCAN_ACTIVE) == 0
        || yard_cell.0 == 0
        || ld(&KD_ECO_SCAN_YARD) != yard_cell.0
    {
        st(&KD_ECO_SCAN_ACTIVE, 0);
        return;
    }
    if ld(&KD_ECO_SCAN_TICK) == frame {
        return;
    }
    st(&KD_ECO_SCAN_TICK, frame);
    let mut find = Find::cells()
        .near(yard_cell, plan::DOCTRINE.ore_radius * 256)
        .seen_by(house)
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let after = ld(&KD_ECO_SCAN_AFTER);
    let mut cells = ld(&KD_ECO_SCAN_CELLS);
    let enough = plan::ore_cells_for_max_cap(&plan::DOCTRINE);
    match find.page(&mut page, after) {
        Ok((count, next)) => {
            let mut cn = ld(&ORE_CELL_CACHE_N).clamp(0, 16) as usize;
            for &raw in &page[..count] {
                if cn >= 16 {
                    break;
                }
                let mut dup = false;
                for i in 0..cn {
                    if ld(&ORE_CELL_CACHE[i]) == raw {
                        dup = true;
                        break;
                    }
                }
                if !dup {
                    st(&ORE_CELL_CACHE[cn], raw);
                    cn += 1;
                }
            }
            st(&ORE_CELL_CACHE_N, cn as i64);
            cells += count as i64;
            if cells >= enough || next == 0 {
                let cap = plan::ref_cap_for_cells(cells, &plan::DOCTRINE);
                if cap > ld(&KD_ECO_REF_CAP) {
                    st(&KD_ECO_REF_CAP, cap);
                    Line::new()
                        .text("ironmarshal: ore ref cap ")
                        .num(cap)
                        .text(" cells ")
                        .num(cells)
                        .log();
                }
                st(&KD_ECO_SCAN_AT, frame);
                st(&KD_ECO_SCAN_ACTIVE, 0);
                st(&KD_ECO_SCAN_AFTER, 0);
                st(&KD_ECO_SCAN_CELLS, 0);
            } else {
                st(&KD_ECO_SCAN_CELLS, cells);
                st(&KD_ECO_SCAN_AFTER, next);
            }
        }
        Err(_) => {
            st(&KD_ECO_SCAN_ACTIVE, 0);
            st(&KD_ECO_SCAN_AFTER, 0);
            st(&KD_ECO_SCAN_CELLS, 0);
        }
    }
}

/// Advance the ore-field survey by one result page on each visit while it is
/// active: the survey keeps its one-shot timing (started by `kd_ref_cap` on
/// the first refinery step) without paying the whole cell scan on one tick.
pub(crate) fn kd_ore_survey_step(house: House, frame: i64) {
    if ld(&KD_ECO_SCAN_ACTIVE) != 0 {
        kd_ore_survey_page(house, frame);
    }
}

pub(crate) fn kd_ref_cap(house: House, frame: i64) -> i64 {
    if !plan::DOCTRINE.eco_ref_cap_on {
        return 99;
    }
    let yard_cell = Cell(ld(&KD_YARD_POS));
    if ld(&KD_ECO_SCAN_ACTIVE) != 0
        && (yard_cell.0 == 0 || ld(&KD_ECO_SCAN_YARD) != yard_cell.0)
    {
        st(&KD_ECO_SCAN_ACTIVE, 0);
        st(&KD_ECO_SCAN_AFTER, 0);
        st(&KD_ECO_SCAN_CELLS, 0);
    }
    if ld(&KD_ECO_SCAN_ACTIVE) == 0
        && yard_cell.0 != 0
        && plan::ore_scan_due(frame, ld(&KD_ECO_SCAN_AT))
    {
        st(&ORE_CELL_CACHE_N, 0);
        st(&KD_ECO_SCAN_ACTIVE, 1);
        st(&KD_ECO_SCAN_AFTER, 0);
        st(&KD_ECO_SCAN_CELLS, 0);
        st(&KD_ECO_SCAN_TICK, -1);
        st(&KD_ECO_SCAN_YARD, yard_cell.0);
        kd_ore_survey_page(house, frame);
    }
    let cap = ld(&KD_ECO_REF_CAP);
    if cap <= 0 { 1 } else { cap }
}

/// Non-Soviet barracks JIT: take ready infantry out (critical so finished
/// engineers/dogs never wedge the queue), and submit at most one unit
/// when Infantry queue is observed empty and >=120f since last order.
pub(crate) fn kd_take_infantry() {
    if get(me(), Prop::Factory_Infantry_Ready).unwrap_or(0) != 0 {
        let _ = send_order(me(), &Order::take_product(KIND_INFANTRY));
    }
}

pub(crate) fn kd_barracks_other(frame: i64) {
    kd_take_infantry();
    if count_standing(BARRACKS) == 0 { return; }
    let house = me();
    let q = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    let t = get(house, Prop::Factory_Infantry_Type).unwrap_or(0);
    if q != 0 || t != 0 || frame - ld(&KD_BAR_AT) < crate::policy::JIT_SETTLE_FRAMES { return; }
    let eng_n = if ty(ENGINEER).is_none() { 99 } else { count_standing(ENGINEER) };
    let dog_n = if ty(SCOUT_UNIT).is_none() { 99 } else { count_standing(SCOUT_UNIT) };
    let inf_n = count_standing(INFANTRY);
    let chosen = if eng_n < 3 && !ty(ENGINEER).is_none() {
        Some(ENGINEER)
    } else if dog_n < 4 && !ty(SCOUT_UNIT).is_none() {
        Some(SCOUT_UNIT)
    } else if inf_n < 10 {
        Some(INFANTRY)
    } else {
        None
    };
    if let Some(slot) = chosen {
        let ct = ty(slot);
        if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
            st(&KD_BAR_AT, frame);
        }
    }
}

/// Non-Soviet war-factory + vehicle-queue production (Allied & Yuri).
/// Keeps main ground armor and faction AA coming off the land queue,
/// avoids Yuri SMIN -> new refinery -> infinite SMIN loop, and leaves
/// category-1 air (if any) on the land queue while category-2 air runs
/// on the separate Aircraft queue in `kd_air_queue_other`.
fn kd_train_other(frame: i64) {
    let house = me();
    crate::tactical::navy::kd_navy_train(house, frame);
    let vready = get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0;
    if vready {
        let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
    }
    kd_vehicle_exit_watch(house, frame, vready);
    if count_standing(WAR_FACTORY) == 0 || ty(VEHICLE).is_none() {
        return;
    }
    let side = ld(&SIDE);
    let radar_n = count_standing(RADAR);
    let eff_air = kd_eff_air(radar_n > 0);
    let aa_goal = decision::aa_want(eff_air, side);
    let air_group = eff_air >= 3;
    let air_cat = if ty(AIRCRAFT).is_none() {
        2
    } else {
        get(ty(AIRCRAFT), Prop::Category).unwrap_or(2)
    };
    let vq = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
    let vt = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
    if vq != 0 || vt != 0 || frame - ld(&KD_VQ_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }
    let refineries = kd_ref_count();
    let cur_harv = count_standing(HARVESTER);
    // Up to three harvesters per refinery at the war factory; the hard cap is
    // four per refinery (build-sell tops up the last one).
    let base_want_h = (refineries * 3).min(10).max(3);
    let want_h = if ECO_ORE_GATE_ON {
        plan::eco_harvester_target_from(base_want_h, refineries, ld(&ECO_ORE_CELLS))
    } else {
        base_want_h
    };
    let harv_cap = plan::harv_cap(refineries, &plan::DOCTRINE);
    let main_t = count_standing(VEHICLE);
    let base_tanks = if side == 1 { 8 } else if crate::tactical::strike::KD_WAVE_MIN_ON { 8 } else { 5 };
    // Yuri's Gatling Tank is both main armor and AA: grow the main line to
    // cover a remembered air group instead of queueing a nonexistent AA slot.
    let target_tanks = if side == 2 { base_tanks.max(aa_goal) } else { base_tanks };
    let harv_need = if side == 2 {
        // Yuri's refinery is also its harvester: YAREFN (built or deployed
        // SMIN) plus SMIN vehicles count as one mine each; the total must
        // count deployed mines too, or every deployment triggers another
        // SMIN and the war factory pumps out endless mines.
        let want_smin = plan::yuri_mine_target(plan::DOCTRINE.yuri_harv, refineries);
        if ECO_YURI_MINES_ON {
            kd_yuri_mines(house) < want_smin
                && cur_harv < plan::YURI_MOBILE_SMIN_TARGET
                && !ty(HARVESTER).is_none()
        } else if plan::DOCTRINE.eco_ref_cap_on && plan::DOCTRINE.yuri_cap {
            let cap = kd_ref_cap(house, frame);
            kd_yuri_mines(house) < cap && !ty(HARVESTER).is_none()
        } else {
            let old_want = if plan::DOCTRINE.yuri_harv { 3 } else { refineries };
            cur_harv < old_want && !ty(HARVESTER).is_none()
        }
    } else {
        cur_harv < want_h && cur_harv < harv_cap && !ty(HARVESTER).is_none()
    };
    let cur_aa = if side == 2 {
        main_t
    } else if ty(ANTI_AIR).is_none() {
        99
    } else {
        count_standing(ANTI_AIR)
    };
    let lab_on = count_standing(LAB) > 0;
    let zep_n = if air_cat == 1 && !ty(AIRCRAFT).is_none() { count_standing(AIRCRAFT) } else { 0 };
    let v2_n = if ty(VEHICLE2).is_none() { 99 } else { count_standing(VEHICLE2) };
    let support_n = if ty(SUPPORT).is_none() { 99 } else { count_standing(SUPPORT) };
    let support_due = KD_SUPPORT_ON
        && !ty(SUPPORT).is_none()
        && decision::support_wanted(side, main_t, support_n, radar_n > 0, lab_on);

    let air_urgent = ld(&ENEMY_AIR_NEAR) >= 2 || ld(&ENEMY_AIR_POWER_NEAR) >= 30;
    let expand_mcv = kd_expand_mcv_due(house, refineries, frame);
    let chosen = if expand_mcv {
        MCV
    } else if side != 2 && air_urgent && cur_aa < aa_goal && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else if harv_need {
        HARVESTER
    } else if side != 2 && air_group && cur_aa < aa_goal && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else if main_t < target_tanks {
        VEHICLE
    } else if support_due {
        SUPPORT
    } else if air_cat == 1 && zep_n < decision::disk_wing_cap(side) && (side == 1 || lab_on) {
        // Yuri DISK requires YAWEAP + YATECH (lab), not radar.
        AIRCRAFT
    } else if side == 1 && lab_on && v2_n < 16 && !ty(VEHICLE2).is_none() {
        // Allied Prism tank SREF requires GAWEAP + GATECH.
        VEHICLE2
    } else {
        VEHICLE
    };
    let ct = ty(chosen);
    if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
        st(&KD_VQ_AT, frame);
        if chosen == MCV {
            st(&EXPAND_QUEUED_FRAME, frame);
            Line::new()
                .text("ironmarshal: expansion mcv queued")
                .log();
        }
    }
}

/// Aircraft-queue production for fast air (`Category == 2`), e.g. Allied
/// ORCA jets on the separate Aircraft factory queue. Independent of the
/// land vehicle queue so tanks never starve.
fn kd_air_queue_other(frame: i64) {
    if ty(AIRCRAFT).is_none() {
        return;
    }
    if get(ty(AIRCRAFT), Prop::Category).unwrap_or(2) != 2 {
        return;
    }
    let house = me();
    if get(house, Prop::Factory_Aircraft_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_AIRCRAFT));
    }
    let side = ld(&SIDE);
    let radar_n = count_standing(RADAR);
    if radar_n == 0 {
        return;
    }
    let lab_ok = side == 1 || count_standing(LAB) > 0;
    if !lab_ok {
        return;
    }
    // ORCA need parking bays (four per airforce command). Keep one Allied
    // strike wing so the parallel Aircraft queue does not drain ground funds.
    let cap = crate::policy::aircraft_cap(side, radar_n);
    if count_standing(AIRCRAFT) >= cap {
        return;
    }
    let aq = get(house, Prop::Factory_Aircraft_Queued).unwrap_or(0);
    let at = get(house, Prop::Factory_Aircraft_Type).unwrap_or(0);
    if aq != 0 || at != 0 || frame - ld(&KD_AQ_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }
    // Only queue once a decent ground armor core exists so air never steals
    // the early survival cash.
    if count_standing(VEHICLE) >= 8 {
        if send_order(house, &Order::queue_production(ty(AIRCRAFT))).is_ok() {
            st(&KD_AQ_AT, frame);
        }
    }
}

pub(crate) fn kd_build(yard_cell: Cell, frame: i64) {
    let house = me();
    // Async-refusal guard: if last queued building never entered queue, skip slot.
    let last_slot = ld(&KD_LAST_SLOT);
    if last_slot >= 0 {
        let el = frame - ld(&KD_LAST_SLOT_AT);
        if el >= 90 && el <= 600 {
            if get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0 {
                let s = last_slot as usize;
                if s < SLOTS {
                    st(&KD_SKIP_UNTIL[s], frame + 3600);
                }
                st(&KD_LAST_SLOT, -1);
            } else {
                st(&KD_LAST_SLOT, -1);
            }
        } else if el > 600 {
            st(&KD_LAST_SLOT, -1);
        }
    }

    // Build-sell refinery: once the placed temporary refinery finishes and
    // its free harvester is out, sell it; the permanent refinery count stays
    // at the ore-field cap and the war factory stays on army production.
    if ld(&KD_RESELL_ON) != 0 && ld(&KD_RESELL_CELL) == 0 && frame - ld(&KD_RESELL_AT) > 4500 {
        st(&KD_RESELL_ON, 0);
        st(&KD_RESELL_AT, 0);
    }
    if ld(&KD_RESELL_ON) != 0 && ld(&KD_RESELL_CELL) != 0 {
        let cell = ld(&KD_RESELL_CELL);
        let mut refs = [Techno(NO_HANDLE); 8];
        let n = collect(REFINERY, &mut refs, 0).min(8);
        let mut found = Techno(NO_HANDLE);
        for &b in &refs[..n] {
            if let Ok(c) = get(b, Prop::Cell).map(Cell) {
                if c.0 == cell || distance2(c, Cell(cell)) <= 4 {
                    found = b;
                    break;
                }
            }
        }
        if found.is_none() {
            if frame - ld(&KD_RESELL_AT) > 900 {
                st(&KD_RESELL_ON, 0);
                st(&KD_RESELL_CELL, 0);
                st(&KD_RESELL_HANDLE, 0);
            }
        } else {
            st(&KD_RESELL_HANDLE, found.0);
            let under = get(found, Prop::UnderConstruction).unwrap_or(1) != 0;
            if !under {
                let harv_now = count_standing(HARVESTER);
                let spawned = harv_now > ld(&KD_RESELL_HARV0);
                if (spawned || frame - ld(&KD_RESELL_AT) > 900)
                    && send_order(house, &Order::sell(&[found])).is_ok()
                {
                    st(&KD_RESELL_ON, 0);
                    st(&KD_RESELL_CELL, 0);
                    st(&KD_RESELL_AT, 0);
                    Line::new()
                        .text("ironmarshal: resell refinery sold harv ")
                        .num(harv_now)
                        .log();
                }
            }
        }
    }

    let aa_air = kd_eff_air(count_standing(RADAR) > 0);
    if get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0 {
        if ld(&KD_DREADY_SINCE) < 0 {
            st(&KD_DREADY_SINCE, frame);
        }
        let product = TypeRef(get(house, Prop::Factory_Defense_Type).unwrap_or(0));
        if ld(&ENEMY_AIR_NEAR) >= 3 && product.0 != 0 && product.0 != ty(AA_DEFENSE).0 {
            let _ = send_order(house, &Order::cancel_production(product));
            st(&KD_DREADY_SINCE, -1);
            return;
        }
        if frame - ld(&KD_DREADY_SINCE) > 1500 {
            let _ = send_order(house, &Order::cancel_production(product));
            st(&KD_DREADY_SINCE, -1);
        } else {
            place(product, yard_cell);
            return;
        }
    } else {
        st(&KD_DREADY_SINCE, -1);
    }
    if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0 {
        if ld(&KD_BREADY_SINCE) < 0 {
            st(&KD_BREADY_SINCE, frame);
        }
        let product = TypeRef(get(house, Prop::Factory_Building_Type).unwrap_or(0));
        if frame - ld(&KD_BREADY_SINCE) > 1500 {
            let _ = send_order(house, &Order::cancel_production(product));
            st(&KD_BREADY_SINCE, -1);
            if ld(&KD_RESELL_ON) != 0 && ld(&KD_RESELL_CELL) == 0 {
                st(&KD_RESELL_ON, 0);
                st(&KD_RESELL_AT, 0);
            }
        } else {
            let resell = ld(&KD_RESELL_ON) != 0
                && ld(&KD_RESELL_CELL) == 0
                && product.0 == ty(REFINERY).0;
            let placed = crate::economy::legacy::place_ex(product, yard_cell, resell);
            if resell && placed.0 != 0 {
                st(&KD_RESELL_CELL, placed.0);
                st(&KD_RESELL_AT, frame);
            }
            return;
        }
    } else {
        st(&KD_BREADY_SINCE, -1);
    }

    let bq = get(house, Prop::Factory_Building_Queued).unwrap_or(0);
    let dq = get(house, Prop::Factory_Defense_Queued).unwrap_or(0);
    let dt = get(house, Prop::Factory_Defense_Type).unwrap_or(0);
    let bt = get(house, Prop::Factory_Building_Type).unwrap_or(0);
    let po = get(house, Prop::PowerOutput).unwrap_or(0);
    let pd = get(house, Prop::PowerDrain).unwrap_or(0);
    let low_power = get(house, Prop::LowPower).unwrap_or(0) != 0;
    let pow_n = count_standing(POWER);

    // Power closed loop: positive margin always first.
    if (low_power || po < pd + 30) && pow_n < 14 && !ty(POWER).is_none() {
        if bq > 0 {
            if bt != 0 && bt != ty(POWER).0 && frame - ld(&KD_BQUEUE_AT) >= 120 {
                let _ = send_order(house, &Order::cancel_production(TypeRef(bt)));
                st(&KD_BQUEUE_AT, frame);
                if ld(&KD_RESELL_ON) != 0 && ld(&KD_RESELL_CELL) == 0 && bt == ty(REFINERY).0 {
                    st(&KD_RESELL_ON, 0);
                    st(&KD_RESELL_AT, 0);
                }
            }
        } else if frame - ld(&KD_BQUEUE_AT) >= 240 {
            if send_order(house, &Order::queue_production(ty(POWER))).is_ok() {
                st(&KD_BQUEUE_AT, frame);
            }
        }
        return;
    }

    // Static AA (Patriot / Flak Cannon / Gatling Cannon) uses its own defense
    // queue and only needs a barracks, not radar. Scale with remembered air.
    if ld(&ENEMY_AIR_NEAR) >= 3
        && dq != 0
        && dt != 0
        && dt != ty(AA_DEFENSE).0
        && frame - ld(&KD_AA_DEF_AT) >= 240
    {
        let _ = send_order(house, &Order::cancel_production(TypeRef(dt)));
        st(&KD_AA_DEF_AT, frame);
        return;
    }
    // Match the infantry early warning: a Kirov pair can kill the yard
    // before a gun queued only after a larger air group finishes.
    if aa_air >= 2
        && !ty(AA_DEFENSE).is_none()
        && count_standing(BARRACKS) > 0
        && dq == 0
        && frame - ld(&KD_AA_DEF_AT) >= 240
        && get(house, Prop::Money).unwrap_or(0) >= 1000
    {
        let aa_goal = decision::aa_want(aa_air, ld(&SIDE));
        let aa_gun_cap = (aa_goal / 2 + 1).clamp(2, 6);
        if count_standing(AA_DEFENSE) < aa_gun_cap
            && send_order(house, &Order::queue_production(ty(AA_DEFENSE))).is_ok()
        {
            st(&KD_AA_DEF_AT, frame);
            return;
        }
    }

    if bq != 0 || frame - ld(&KD_BQUEUE_AT) < 240 {
        return;
    }

    // Depot prerequisite insurance: MCV production needs a service depot
    // (Yuri: lab), so queue it once the home economy and army can spare it.
    if ECO_EXPANSION_ON
        && DEPOT_INSURANCE_ON
        && ld(&SIDE) != 2
        && !ty(DEPOT).is_none()
        && frame >= 30000
        && mode() != Mode::Defend
        && ld(&THREAT_NEAR) < 2
        && count_standing(YARD) >= 1
        && count_standing(YARD) < 2
        && count_standing(WAR_FACTORY) >= 1
        && count_standing(DEPOT) == 0
        && count_standing(MCV) == 0
        && count_standing(REFINERY) >= 3
        && get(house, Prop::Money).unwrap_or(0) >= 4000
        && army_size() >= 20
        && decision::depot_insurance_wanted(
            ld(&SIDE),
            count_standing(YARD),
            count_standing(WAR_FACTORY),
            count_standing(DEPOT),
            count_standing(MCV),
            count_standing(REFINERY),
            0,
            frame,
            get(house, Prop::Money).unwrap_or(0),
            army_size(),
            false,
        )
        && send_order(house, &Order::queue_production(ty(DEPOT))).is_ok()
    {
        st(&KD_BQUEUE_AT, frame);
        Line::new()
            .text("ironmarshal: depot insurance queued")
            .log();
        return;
    }

    // Opening phase tracking: diagnostic, sampled a few times early in the
    // match until the opening reaches a standing war factory so it adds no
    // per-visit count scans.
    if frame % 3000 == 150
        && frame <= 18000
        && ld(&KD_PLAN_PHASE) != plan::OpeningPhase::WarFactoryDone.code()
    {
        let phase_view = plan::WorldView {
            power: pow_n,
            barracks: count_standing(BARRACKS),
            refineries: kd_ref_count(),
            war_factories: count_standing(WAR_FACTORY),
            ..plan::WorldView::default()
        };
        let phase = plan::opening_phase(&phase_view);
        if phase.code() != ld(&KD_PLAN_PHASE) {
            st(&KD_PLAN_PHASE, phase.code());
            Line::new()
                .text("ironmarshal: plan opening phase ")
                .text(phase.name())
                .log();
        }
    }

    // Build-order plan selected by side and doctrine (Soviet barracks-first
    // opening when configured). First unsatisfied step wins; the build
    // arbiter keeps the power closed loop ahead of it and the build-sell
    // refinery rule behind it.
    let side = ld(&SIDE);
    let radar_n = count_standing(RADAR);
    let order = plan::build_order(side, &plan::DOCTRINE);
    let mut plan_slot = -1i64;
    for &(slot, target) in order {
        if target == 0 {
            continue;
        }
        if slot == 99 {
            if side == 2 && !kd_has_napsis() && frame >= ld(&KD_NAPSIS_AT) {
                let nt = kd_napsis_ty();
                if !nt.is_none() {
                    st(&KD_NAPSIS_AT, frame + 900);
                    if send_order(house, &Order::queue_production(nt)).is_ok() {
                        st(&KD_BQUEUE_AT, frame);
                        return;
                    }
                }
            }
            continue;
        }
        if slot == REFINERY
            && plan::DOCTRINE.eco_ref_cap_on
            && !(side == 2 && !plan::DOCTRINE.yuri_cap)
        {
            if target > kd_ref_cap(house, frame) {
                continue;
            }
            if side == 2
                && plan::DOCTRINE.yuri_cap
                && kd_yuri_mines(house) >= kd_ref_cap(house, frame)
            {
                continue;
            }
        }
        let have = if slot == REFINERY { kd_ref_count() } else { count_standing(slot) };
        if have >= target {
            continue;
        }
        if slot >= SLOTS || frame < ld(&KD_SKIP_UNTIL[slot]) || ty(slot).is_none() {
            continue;
        }
        if slot == DEFENSE {
            if ld(&SIDE) != 2 && radar_n == 0 {
                continue;
            }
            if dq != 0 {
                continue;
            }
        }
        plan_slot = slot as i64;
        break;
    }

    // Soviet service depot prerequisite for MCV production, queued only
    // once the build plan is satisfied and the base can spare it.
    if ECO_EXPANSION_ON
        && side == 0
        && plan_slot < 0
        && count_standing(DEPOT) == 0
        && count_standing(LAB) > 0
        && count_standing(RADAR) > 0
        && kd_expand_strong(kd_ref_count(), frame)
        && get(house, Prop::Money).unwrap_or(0) >= 1500
        && !ty(DEPOT).is_none()
        && send_order(house, &Order::queue_production(ty(DEPOT))).is_ok()
    {
        st(&KD_BQUEUE_AT, frame);
        Line::new()
            .text("ironmarshal: expand depot queued")
            .log();
        return;
    }

    // Build-sell refinery rule (evaluated only when no permanent building is
    // wanted right now).
    let mut resell_ready = false;
    let mut resell_harv = 0i64;
    if plan_slot < 0
        && plan::DOCTRINE.resell_on
        && side != 2
        && bq == 0
        && ld(&KD_RESELL_ON) == 0
        && ld(&KD_RESELL_HANDLE) == 0
        && frame - ld(&KD_BQUEUE_AT) >= plan::RESELL_IDLE_FRAMES
    {
        let refs = kd_ref_count();
        let cap = if plan::DOCTRINE.eco_ref_cap_on {
            kd_ref_cap(house, frame)
        } else if side == 1 {
            5
        } else {
            6
        };
        let ore_cells = ld(&ECO_ORE_CELLS);
        let resell_target = if ECO_ORE_GATE_ON {
            let base = plan::resell_harvester_target(side, refs);
            plan::eco_harvester_target_from(base, refs, ore_cells)
        } else {
            plan::resell_harvester_target(side, refs)
        };
        let cur_h = count_standing(HARVESTER);
        let eff_h = cur_h + kd_pending_prod(house, 3, ty(HARVESTER));
        let view = plan::WorldView {
            side,
            frame,
            money: get(house, Prop::Money).unwrap_or(0),
            refineries: refs,
            harvesters: cur_h,
            effective_harvesters: eff_h,
            war_harvester_target: resell_target,
            refinery_cap: cap,
            harvester_cap: plan::resell_max_harvesters(refs, &plan::DOCTRINE),
            queue_idle_frames: frame - ld(&KD_BQUEUE_AT),
            resell_busy: false,
            ..plan::WorldView::default()
        };
        if plan::resell_eligible(&view, &plan::DOCTRINE)
            && !ty(REFINERY).is_none()
            && !ty(HARVESTER).is_none()
        {
            resell_ready = true;
            resell_harv = cur_h;
        }
    }
    match plan::choose_build(false, plan_slot, resell_ready) {
        plan::BuildIntent::Plan(slot) => {
            if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
                st(&KD_BQUEUE_AT, frame);
                st(&KD_LAST_SLOT, slot as i64);
                st(&KD_LAST_SLOT_AT, frame);
            }
            return;
        }
        plan::BuildIntent::Resell => {
            if send_order(house, &Order::queue_production(ty(REFINERY))).is_ok() {
                st(&KD_RESELL_ON, 1);
                st(&KD_RESELL_CELL, 0);
                st(&KD_RESELL_HANDLE, 0);
                st(&KD_RESELL_AT, frame);
                st(&KD_RESELL_HARV0, resell_harv);
                st(&KD_BQUEUE_AT, frame);
                st(&KD_LAST_SLOT, -1);
                Line::new()
                    .text("ironmarshal: resell refinery queued harv ")
                    .num(resell_harv)
                    .log();
            }
            return;
        }
        plan::BuildIntent::Power | plan::BuildIntent::Idle => {}
    }
    let _ = crate::tactical::navy::kd_navy_build(house, yard_cell, frame);
}

pub(crate) fn kd_train(frame: i64) {
    if ld(&SIDE) != 0 {
        kd_train_other(frame);
        kd_air_queue_other(frame);
        return;
    }
    let house = me();
    crate::tactical::navy::kd_navy_train(house, frame);
    // Pull ready products from BOTH vehicle and aircraft factories (ZEP
    // uses the land vehicle queue in stock rules).
    let vready = get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0;
    if vready {
        let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
    }
    kd_vehicle_exit_watch(house, frame, vready);
    if get(house, Prop::Factory_Aircraft_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_AIRCRAFT));
    }
    if count_standing(WAR_FACTORY) == 0 || ty(VEHICLE).is_none() {
        return;
    }

    // Strict single-item JIT: never stack orders during input delay.
    let vq = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
    let vt = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
    if vq != 0 || vt != 0 || frame - ld(&KD_VQ_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }

    let refineries = kd_ref_count();
    let cur_harv = count_standing(HARVESTER);
    let want_harv = if ECO_ORE_GATE_ON {
        plan::eco_harvester_target(refineries, ld(&ECO_ORE_CELLS))
    } else {
        plan::train_harvester_target(refineries)
    };
    let harv_cap = plan::harv_cap(refineries, &plan::DOCTRINE);
    let radar_n = count_standing(RADAR);
    let eff_air = kd_eff_air(radar_n > 0);
    let aa_goal = decision::aa_want(eff_air, 0);
    let air_group = eff_air >= 4;
    let kirov_unlocked = count_standing(LAB) > 0 && radar_n > 0 && !ty(AIRCRAFT).is_none();
    let zep_n = if kirov_unlocked { count_standing(AIRCRAFT) } else { 0 };
    let cur_aa = if ty(ANTI_AIR).is_none() { 99 } else { count_standing(ANTI_AIR) };
    let main_t = count_standing(VEHICLE);
    let support_n = if ty(SUPPORT).is_none() { 99 } else { count_standing(SUPPORT) };
    let support_due = KD_SUPPORT_ON
        && !ty(SUPPORT).is_none()
        && decision::support_wanted(0, main_t, support_n, radar_n > 0, count_standing(LAB) > 0);

    // Keep the armor core ahead of the full AA goal: a small early AA cap
    // covers air raids without starving wave rebuilds (the old full-priority
    // branch kept Soviet main armor below 8 after the first wave on Death7).
    let early_aa = aa_goal.min(2);
    let expand_mcv = kd_expand_mcv_due(house, refineries, frame);
    let chosen = if expand_mcv {
        MCV
    } else if plan::DOCTRINE.sov_train_order {
        if refineries > 0
            && cur_harv < want_harv
            && cur_harv < harv_cap
            && !ty(HARVESTER).is_none()
        {
            HARVESTER
        } else if air_group
            && ld(&WAVES) > 0
            && main_t >= 4
            && ld(&THREAT_NEAR) < 8
            && cur_aa < early_aa
            && !ty(ANTI_AIR).is_none()
        {
            ANTI_AIR
        } else if main_t < 8 {
            // Keep the home armor core alive (it used to stop being replaced
            // the moment Kirovs unlocked, leaving the ground army at zero).
            VEHICLE
        } else if cur_aa < aa_goal && !ty(ANTI_AIR).is_none() {
            // Mobile AA before Kirovs: the old order made this branch unreachable.
            ANTI_AIR
        } else if support_due {
            SUPPORT
        } else if kirov_unlocked && zep_n < 24 {
            // Kirov doctrine: once unlocked, war factories mass Kirovs.
            AIRCRAFT
        } else {
            VEHICLE
        }
    } else if refineries > 0 && cur_harv < want_harv && cur_harv < harv_cap && !ty(HARVESTER).is_none() {
        HARVESTER
    } else if air_group && cur_aa < aa_goal && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else if kirov_unlocked && zep_n < 24 {
        AIRCRAFT
    } else if main_t < 8 {
        VEHICLE
    } else if cur_aa < aa_goal && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else if support_due {
        SUPPORT
    } else if kirov_unlocked {
        AIRCRAFT
    } else {
        VEHICLE
    };
    let ct = ty(chosen);
    if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
        st(&KD_VQ_AT, frame);
        if chosen == MCV {
            st(&EXPAND_QUEUED_FRAME, frame);
            Line::new()
                .text("ironmarshal: expansion mcv queued")
                .log();
        } else if chosen == ANTI_AIR {
            st(&QUEUED_AA, ld(&QUEUED_AA) + 1);
        } else if chosen == VEHICLE {
            st(&QUEUED_VEHICLES, ld(&QUEUED_VEHICLES) + 1);
        }
    }
}
