//! Active oil-well claims and scouting orders.

use crate::*;

fn kd_is_oil(bt: i64) -> bool {
    let oil_t = ld(&TECH_TYPES[0]);
    oil_t != 0 && bt == oil_t
}

/// Oil-claim dispatch only (production handled by kd_barracks_other).
pub(crate) fn kd_oil_claims_only(yard_cell: Cell, frame: i64) {
    if frame - ld(&KD_OIL_SCAN_AT) < 300 { return; }
    st(&KD_OIL_SCAN_AT, frame);
    let house = me();
    let mut engs = [Techno(NO_HANDLE); 8];
    let en = collect(ENGINEER, &mut engs, 0).min(8);
    let mut free_engs = [Techno(NO_HANDLE); 8];
    let mut fn_n = 0usize;
    for &e in &engs[..en] {
        let m = get(e, Prop::Mission).unwrap_or(-1);
        if m == Mission::Guard as i64 || m == Mission::AreaGuard as i64 || m == Mission::Stop as i64 {
            if fn_n < free_engs.len() { free_engs[fn_n] = e; fn_n += 1; }
        }
    }
    if fn_n == 0 { return; }
    let mut find = Find::objects().seen_by(house)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
        .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64);
    let mut page = [NO_HANDLE; 32];
    let mut oil_cells: [Cell; 12] = [Cell::at(0, 0); 12];
    let mut oil_objs: [Techno; 12] = [Techno(NO_HANDLE); 12];
    let mut oil_n = 0usize;
    let mut after = 0;
    for _ in 0..3 {
        let Ok((count, next)) = find.page(&mut page, after) else { break };
        for &raw in &page[..count] {
            let b = Techno(raw);
            if !kd_is_oil(get(b, Prop::Type).unwrap_or(0)) { continue; }
            if let Ok(c) = get(b, Prop::Cell).map(Cell) {
                if oil_n < oil_cells.len() {
                    let mut claimed = false;
                    for &e in &engs[..en] {
                        if let Ok(ec) = get(e, Prop::Cell).map(Cell) {
                            if distance2(ec, c) <= 36 { claimed = true; break; }
                        }
                    }
                    if !claimed { oil_cells[oil_n] = c; oil_objs[oil_n] = b; oil_n += 1; }
                }
            }
        }
        if next == 0 { break; }
        after = next;
    }
    if oil_n == 0 { return; }
    let mut used_oil = [false; 12];
    for ei in 0..fn_n {
        let eng = free_engs[ei];
        let Ok(ec) = get(eng, Prop::Cell).map(Cell) else { continue };
        let mut best: Option<usize> = None;
        let mut best_d = i64::MAX;
        for i in 0..oil_n {
            if used_oil[i] { continue; }
            let d = distance2(ec, oil_cells[i]);
            if d < best_d { best_d = d; best = Some(i); }
        }
        if let Some(i) = best {
            used_oil[i] = true;
            let _ = send_order(house, &Order::capture_building(&[eng], oil_objs[i]));
        }
    }
    let _ = yard_cell;
}

pub(crate) fn kd_oil_raids(yard_cell: Cell, frame: i64) {
    if frame - ld(&KD_OIL_SCAN_AT) < 300 {
        return;
    }
    st(&KD_OIL_SCAN_AT, frame);
    let house = me();

    // Top up engineers (target 3) through barracks, well clear of infantry queue.
    let eng_n = count_standing(ENGINEER);
    let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    if eng_n < plan::DOCTRINE.oil_engineers
        && !ty(ENGINEER).is_none()
        && count_standing(BARRACKS) > 0
        && iq == 0
        && frame - ld(&KD_ENG_Q_AT) >= 600
    {
        if send_order(house, &Order::queue_production(ty(ENGINEER))).is_ok() {
            st(&KD_ENG_Q_AT, frame);
        }
    }

    // Find idle engineers (Guard/AreaGuard/Stop).
    let mut engs = [Techno(NO_HANDLE); 8];
    let en = collect(ENGINEER, &mut engs, 0).min(8);
    let mut free_engs = [Techno(NO_HANDLE); 8];
    let mut fn_n = 0usize;
    for &e in &engs[..en] {
        let m = get(e, Prop::Mission).unwrap_or(-1);
        if m == Mission::Guard as i64 || m == Mission::AreaGuard as i64 || m == Mission::Stop as i64 {
            if fn_n < free_engs.len() {
                free_engs[fn_n] = e;
                fn_n += 1;
            }
        }
    }
    if fn_n == 0 {
        return;
    }

    // Scan neutral buildings for unowned oil wells (Relation::Neutral).
    let mut find = Find::objects()
        .seen_by(house)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
        .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64);
    let mut page = [NO_HANDLE; 32];
    let mut oil_cells: [Cell; 12] = [Cell::at(0, 0); 12];
    let mut oil_objs: [Techno; 12] = [Techno(NO_HANDLE); 12];
    let mut oil_n = 0usize;
    let mut after = 0;
    for _ in 0..3 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let b = Techno(raw);
            let bt = get(b, Prop::Type).unwrap_or(0);
            if !kd_is_oil(bt) {
                continue;
            }
            if let Ok(c) = get(b, Prop::Cell).map(Cell) {
                if oil_n < oil_cells.len() {
                    // Skip oil wells that already have one of our engineers adjacent/incoming.
                    let mut claimed = false;
                    for &e in &engs[..en] {
                        if let Ok(ec) = get(e, Prop::Cell).map(Cell) {
                            if distance2(ec, c) <= 36 {
                                claimed = true;
                                break;
                            }
                        }
                    }
                    if !claimed {
                        oil_cells[oil_n] = c;
                        oil_objs[oil_n] = b;
                        oil_n += 1;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if oil_n == 0 {
        return;
    }

    // Assign each free engineer to the nearest distinct unclaimed oil well.
    let mut used_oil = [false; 12];
    for ei in 0..fn_n {
        let eng = free_engs[ei];
        let Ok(ec) = get(eng, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut best: Option<usize> = None;
        let mut best_d = i64::MAX;
        for i in 0..oil_n {
            if used_oil[i] {
                continue;
            }
            let d = distance2(ec, oil_cells[i]);
            if d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
        if let Some(i) = best {
            used_oil[i] = true;
            if send_order(house, &Order::capture_building(&[eng], oil_objs[i])).is_ok() {
                // Keep local loops from resending same well in same pass.
            }
        }
    }
    let _ = yard_cell;
}

/// Scout dogs walk public start waypoints to reveal fog (ablation switch:
/// off keeps the dogs at home, testing whether their vision is what moves
/// the 4v4 balance).
const KD_SCOUT_MOVE_ON: bool = true;

pub(crate) fn kd_scout_dogs(yard_cell: Cell, frame: i64) {
    let house = me();
    let dog_ty = ty(SCOUT_UNIT);
    let dogs_n = count_standing(SCOUT_UNIT);
    let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    let side = ld(&SIDE);
    let d = &plan::DOCTRINE;
    let need_barracks = dogs_n < d.scout_dogs
        && frame >= d.dog_from
        && frame <= d.dog_until;
    let view = plan::WorldView {
        side,
        frame,
        dogs: dogs_n,
        barracks: if need_barracks { count_standing(BARRACKS) } else { 0 },
        ..plan::WorldView::default()
    };
    let state = plan::PlanState { started: true, ..plan::PlanState::default() };
    // Keep a few scout dogs for map fog reveal (cheap, never touches heavy queue).
    if plan::opening_dog_step(&plan::DOCTRINE).fired(&view, &state)
        && !dog_ty.is_none()
        && iq == 0
        && frame - ld(&KD_INF_Q_AT) >= 900
    {
        if send_order(house, &Order::queue_production(dog_ty)).is_ok() {
            st(&KD_INF_Q_AT, frame);
        }
    }
    if !KD_SCOUT_MOVE_ON || frame % 300 >= 15 || dogs_n == 0 || dog_ty.is_none() {
        return;
    }
    let mut dogs = [Techno(NO_HANDLE); 12];
    let dn = collect(SCOUT_UNIT, &mut dogs, 0).min(12);
    if dn == 0 {
        return;
    }
    // One designated scout dog walks the public waypoints; extra garrison
    // dogs (Allied, Yuri brute) stay home to fight off infantry.
    let mut scout = Techno(ld(&KD_SCOUT_DOG_HANDLE));
    let mut found = false;
    for &d in &dogs[..dn] {
        if scout.0 != 0 && d.0 == scout.0 {
            found = true;
            break;
        }
    }
    if !found {
        scout = dogs[0];
        st(&KD_SCOUT_DOG_HANDLE, scout.0);
    }
    let mut idx = ld(&KD_SCOUT_IDX);
    let dog = scout;
    let m = get(dog, Prop::Mission).unwrap_or(-1);
    let moving = get(dog, Prop::Moving).unwrap_or(0) != 0;
    let near_home = get(dog, Prop::Cell)
        .map(Cell)
        .is_ok_and(|c| distance2(c, yard_cell) <= 225);
    let idle = m == Mission::Guard as i64
        || m == Mission::Stop as i64
        || m == Mission::AreaGuard as i64;
    let can_route = idle
        || (m == Mission::Move as i64 && !moving)
        || (near_home && !moving)
        || m == Mission::AttackMove as i64;
    if can_route
        && frame - ld(&KD_HOME_ORDER_AT) >= 0
        && lease_can_claim(dog, OrderOwner::Scout, frame)
    {
        for _ in 0..8 {
            let n = (idx.rem_euclid(8)) as u32;
            idx += 1;
            if let Ok(wp) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                // Opening scout stays near home (40 cells): reaching an
                // enemy base early lures Kirov groups before AA stands.
                let d2 = distance2(wp, yard_cell);
                if d2 > 400 && d2 <= 1600 {
                    if send_order(house, &Order::move_to(&[dog], wp)).is_ok() {
                        lease_claim(&[dog], OrderOwner::Scout, frame, 300);
                    }
                    break;
                }
            }
        }
    }
    st(&KD_SCOUT_IDX, idx);
}
