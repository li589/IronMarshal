//! Opening playbook: scout run, crate pickup, neutral tech capture,
//! close-spawn handling, and garrison.

use crate::*;

// ------------------------------------------------------- Opening playbook
// Logan 2026-12-27: no-vision opening -- dog/brute + starting
// infantry fog probe, crate pickup, neutral tech capture
// (oil/hospital), garrison, close-start bunker/rush branch.
// Fair play: only Visible/seen_by reads; start waypoints are
// public map knowledge. Every dispatch is counted for bench
// evidence; gates keep the economy first (one dog, one early
// engineer only when a tech building is actually seen).

pub(crate) fn is_open_scout(unit: Techno) -> bool {
    unit.0 != 0 && OPEN_SCOUT.iter().any(|h| ld(h) == unit.0)
}

pub(crate) fn opening(yard_cell: Cell, frame: i64, current: Mode) {
    if !tier().playbook || frame > 40000 || frame - ld(&OPEN_FRAME) < 150 {
        return;
    }
    st(&OPEN_FRAME, frame);
    // Nearest other start (public waypoints): close-start branch.
    if ld(&OPEN_CLOSE) == 0 {
        let mut best = i64::MAX;
        for n in 0..8u32 {
            if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                let d = isqrt(distance2(cell, yard_cell));
                if d > 12 && d < best {
                    best = d;
                }
            }
        }
        if best != i64::MAX {
            st(&OPEN_NEAREST_START, best);
            st(&OPEN_CLOSE, if best <= 52 { 1 } else { 2 });
            Line::new()
                .text("ironmarshal: opening nearest_start ")
                .num(best)
                .text(" close ")
                .num(ld(&OPEN_CLOSE))
                .text(" scout_type ")
                .num(ty(SCOUT_UNIT).0)
                .log();
        }
    }
    // --- Scout legs (frame < 9000): midpoint toward nearest start,
    // perpendicular midpoint, then home. Avoid conflict: visible
    // enemies beside a scout send it home early.
    if OPEN_SCOUT_ON && frame < 18000 && (current == Mode::Defend || ld(&OPEN_SCOUT_LEG) >= 6) {
        gate_inc(6);
    }
    if OPEN_SCOUT_ON
        && frame < if SCOUT_EXT_ON { 27000 } else { 18000 }
        && current != Mode::Defend
        && ld(&OPEN_SCOUT_LEG) < if SCOUT_EXT_ON { 9 } else { 6 }
    {
        // Assign: produced dog/brute first, one starting infantry.
        let mut cands = [Techno(NO_HANDLE); 8];
        let mut clen = collect(SCOUT_UNIT, &mut cands, 0);
        if ld(&SIDE) == 2 {
            clen = collect(INFANTRY2, &mut cands, clen);
        }
        clen = collect(INFANTRY, &mut cands, clen);
        for slot in OPEN_SCOUT.iter() {
            let cur = ld(slot);
            let alive = cur != 0
                && get(Techno(cur), Prop::Cell).is_ok()
                && get(Techno(cur), Prop::HealthPercent).unwrap_or(0) > 0;
            if !alive {
                st(slot, 0);
                for &u in &cands[..clen] {
                    if !is_open_scout(u) {
                        st(slot, u.0);
                        break;
                    }
                }
            }
        }
        // Leg target.
        let leg = ld(&OPEN_SCOUT_LEG);
        let reached = ld(&OPEN_SCOUT_CELL) != 0
            && OPEN_SCOUT.iter().any(|h| {
                ld(h) != 0
                    && get(Techno(ld(h)), Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, Cell(ld(&OPEN_SCOUT_CELL))) <= 36)
            });
        if ld(&OPEN_SCOUT_CELL) == 0 || reached || frame - ld(&OPEN_SCOUT_SINCE) > 2700 {
            if reached {
                st(&OPEN_SCOUT_REACHED, ld(&OPEN_SCOUT_REACHED) + 1);
            }
            let next_leg = if ld(&OPEN_SCOUT_CELL) == 0 {
                0
            } else {
                leg + 1
            };
            st(&OPEN_SCOUT_LEG, next_leg);
            st(&OPEN_SCOUT_SINCE, frame);
            // Nearest start cell again for the leg geometry.
            let mut start_cell = yard_cell;
            let mut best = i64::MAX;
            for n in 0..8u32 {
                if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                    let d = distance2(cell, yard_cell);
                    if d > 144 && d < best {
                        best = d;
                        start_cell = cell;
                    }
                }
            }
            let (yx, yy) = (i64::from(yard_cell.x()), i64::from(yard_cell.y()));
            let (sx, sy) = (i64::from(start_cell.x()), i64::from(start_cell.y()));
            // Scout extension: legs used to end ~3256 frames in
            // on amazon (6 legs, targets within 18 cells of home)
            // -- Logan: no opening fog probe. Later cycles push
            // farther toward the nearest start (55% -> 75% -> 85%).
            let frac = if SCOUT_EXT_ON { 55 } else { 55 };
            let target = match next_leg % 3 {
                0 => Cell::at(
                    (yx + (sx - yx) * frac / 100).clamp(2, 249) as u16,
                    (yy + (sy - yy) * frac / 100).clamp(2, 249) as u16,
                ),
                1 => Cell::at(
                    (yx + (sx - yx) / 3 - (sy - yy) / 3).clamp(2, 249) as u16,
                    (yy + (sy - yy) / 3 + (sx - yx) / 3).clamp(2, 249) as u16,
                ),
                _ => yard_cell,
            };
            st(&OPEN_SCOUT_CELL, target.0);
            st(&SCOUT_ORDER_FRAME, frame);
            for slot in OPEN_SCOUT.iter() {
                if ld(slot) != 0
                    && me()
                        .order(&Order::move_to(&[Techno(ld(slot))], target))
                        .is_ok()
                {
                    st(&OPEN_SCOUT_ORDERS, ld(&OPEN_SCOUT_ORDERS) + 1);
                }
            }
            Line::new()
                .text("ironmarshal: opening scout leg ")
                .num(next_leg)
                .text(" target ")
                .num(i64::from(target.x()))
                .text(",")
                .num(i64::from(target.y()))
                .text(" scouts ")
                .num(ld(&OPEN_SCOUT[0]))
                .text("/")
                .num(ld(&OPEN_SCOUT[1]))
                .log();
        }
        // Reissue: a scout that stopped short (blocked/parked)
        // never got a second order -- Logan: dog does not move.
        // Narrow: early, stationary, far from leg target, 900f cd.
        if false
            && frame < 9000
            && frame - ld(&SCOUT_ORDER_FRAME) >= 900
            && ld(&OPEN_SCOUT_CELL) != 0
        {
            // ablated Death1 41128
            for slot in OPEN_SCOUT.iter() {
                let unit = Techno(ld(slot));
                if unit.is_none() || get(unit, Prop::Moving).unwrap_or(1) != 0 {
                    continue;
                }
                if get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, Cell(ld(&OPEN_SCOUT_CELL))) > 36)
                    && me()
                        .order(&Order::move_to(&[unit], Cell(ld(&OPEN_SCOUT_CELL))))
                        .is_ok()
                {
                    st(&SCOUT_ORDER_FRAME, frame);
                    st(&SCOUT_REISSUE, ld(&SCOUT_REISSUE) + 1);
                }
            }
        }
        // Conflict avoidance + reissue on a slow cadence.
        for slot in OPEN_SCOUT.iter() {
            let unit = Techno(ld(slot));
            if unit.is_none() {
                continue;
            }
            if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 && ld(&OPEN_SCOUT_LEG) < 2 {
                st(&OPEN_SCOUT_LEG, 2);
                st(&OPEN_SCOUT_CELL, yard_cell.0);
                st(&OPEN_SCOUT_SINCE, frame);
                let _ = me().order(&Order::move_to(&[unit], yard_cell));
            }
        }
    }
    // --- Crate pickup: crates are cell overlays (WoodCrateImg /
    // WaterCrateImg). Scan seen cells near the yard, match the
    // overlay name, send the nearest spare unit.
    if OPEN_CRATE_ON && frame - ld(&OPEN_CRATE_FRAME) >= 900 && ld(&OPEN_CRATE_DISPATCH) < 8 {
        // Taken check for the last dispatch.
        if ld(&OPEN_CRATE_CELL) != 0 && ld(&OPEN_CRATE_UNIT) != 0 {
            let at = get(Techno(ld(&OPEN_CRATE_UNIT)), Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, Cell(ld(&OPEN_CRATE_CELL))) <= 2);
            let overlay_gone = get(Cell(ld(&OPEN_CRATE_CELL)), Prop::Overlay)
                .map(|v| {
                    let mut buf = [0u8; 32];
                    !vera20k_sdk::name_of(vera20k_sdk::NameKind::Overlay, TypeRef(v).id(), &mut buf)
                        .unwrap_or("")
                        .contains("CRATE")
                })
                .unwrap_or(false);
            if at || overlay_gone {
                st(&OPEN_CRATE_TAKEN, ld(&OPEN_CRATE_TAKEN) + 1);
                st(&OPEN_CRATE_CELL, 0);
                st(&OPEN_CRATE_UNIT, 0);
            }
        }
        let mut find = Find::cells()
            .near(yard_cell, 48 * 256)
            .seen_by(me())
            .where_prop(Prop::Overlay, Op::Gt, 0);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let mut crate_cell = 0i64;
        for _ in 0..2 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let cell = Cell(raw);
                let overlay = get(cell, Prop::Overlay).unwrap_or(0);
                if overlay <= 0 {
                    continue;
                }
                let mut buf = [0u8; 32];
                let name = vera20k_sdk::name_of(
                    vera20k_sdk::NameKind::Overlay,
                    TypeRef(overlay).id(),
                    &mut buf,
                )
                .unwrap_or("");
                if ld(&OPEN_OVERLAY_PROBE) < 6 {
                    st(&OPEN_OVERLAY_PROBE, ld(&OPEN_OVERLAY_PROBE) + 1);
                    Line::new()
                        .text("ironmarshal: opening overlay probe ")
                        .text(name)
                        .text(" at ")
                        .num(i64::from(cell.x()))
                        .text(",")
                        .num(i64::from(cell.y()))
                        .log();
                }
                if name.contains("CRATE") || name.contains("Crate") {
                    if ld(&OPEN_CRATE_SEEN_CELL) != cell.0 {
                        st(&OPEN_CRATE_SEEN_CELL, cell.0);
                        st(&OPEN_CRATE_SEEN, ld(&OPEN_CRATE_SEEN) + 1);
                    }
                    if crate_cell == 0 {
                        crate_cell = cell.0;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if crate_cell != 0 && ld(&OPEN_CRATE_CELL) == 0 {
            // Nearest spare: scout first, then infantry/vehicle.
            let mut units = [Techno(NO_HANDLE); 16];
            let mut len = collect(INFANTRY, &mut units, 0);
            len = collect(VEHICLE, &mut units, len);
            let mut best_unit = Techno(NO_HANDLE);
            let mut best_d = i64::MAX;
            for slot in OPEN_SCOUT.iter() {
                if ld(slot) != 0 {
                    if let Ok(c) = get(Techno(ld(slot)), Prop::Cell).map(Cell) {
                        let d = distance2(c, Cell(crate_cell));
                        if d < best_d {
                            best_d = d;
                            best_unit = Techno(ld(slot));
                        }
                    }
                }
            }
            for &u in &units[..len] {
                if is_open_scout(u) {
                    continue;
                }
                if let Ok(c) = get(u, Prop::Cell).map(Cell) {
                    let d = distance2(c, Cell(crate_cell));
                    if d < best_d {
                        best_d = d;
                        best_unit = u;
                    }
                }
            }
            if best_unit.is_none() || best_d > 18 * 18 {
                gate_inc(7);
            }
            if !best_unit.is_none()
                && best_d <= 18 * 18
                && me()
                    .order(&Order::move_to(&[best_unit], Cell(crate_cell)))
                    .is_ok()
            {
                st(&OPEN_CRATE_FRAME, frame);
                st(&OPEN_CRATE_CELL, crate_cell);
                st(&OPEN_CRATE_UNIT, best_unit.0);
                st(&OPEN_CRATE_DISPATCH, ld(&OPEN_CRATE_DISPATCH) + 1);
                Line::new()
                    .text("ironmarshal: opening crate dispatch count ")
                    .num(ld(&OPEN_CRATE_DISPATCH))
                    .log();
            }
        }
    }
    // --- Neutral buildings: tech capture + garrison candidates.
    if OPEN_NEUTRAL_ON && frame < if NEUTRAL_EXT_ON { 40000 } else { 24000 } {
        // Captured check: target now owned by us.
        if ld(&OPEN_CAPTURE_TARGET) != 0 {
            let target = Techno(ld(&OPEN_CAPTURE_TARGET));
            if get(target, Prop::Owner).unwrap_or(-1) == me().0 {
                st(&OPEN_CAPTURED, ld(&OPEN_CAPTURED) + 1);
                st(&OPEN_CAPTURE_TARGET, 0);
                Line::new()
                    .text("ironmarshal: opening neutral captured count ")
                    .num(ld(&OPEN_CAPTURED))
                    .log();
            }
        }
        if ld(&OPEN_GARRISON_TARGET) != 0
            && get(Techno(ld(&OPEN_GARRISON_TARGET)), Prop::PassengerCount).unwrap_or(0) > 0
            && ld(&OPEN_GARRISONED) < ld(&OPEN_GARRISON_DISPATCH)
        {
            st(&OPEN_GARRISONED, ld(&OPEN_GARRISONED) + 1);
        }
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let (mut tech, mut tech_score, mut tech_cell) = (Techno(NO_HANDLE), i64::MIN, 0i64);
        let (mut gar, mut gar_cell) = (Techno(NO_HANDLE), 0i64);
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                let building = Techno(raw);
                let Ok(cell) = get(building, Prop::Cell).map(Cell) else {
                    continue;
                };
                let d2 = distance2(cell, yard_cell);
                if d2 > 60 * 60 {
                    continue;
                }
                let btype = get(building, Prop::Type).unwrap_or(0);
                let prio = TECH_TYPES
                    .iter()
                    .position(|t| ld(t) != 0 && ld(t) == btype)
                    .map(|i| 5 - i as i64);
                if ld(&OPEN_NEUTRAL_PROBE) < 8 {
                    st(&OPEN_NEUTRAL_PROBE, ld(&OPEN_NEUTRAL_PROBE) + 1);
                    let mut buf = [0u8; 32];
                    let tname = vera20k_sdk::name_of(
                        vera20k_sdk::NameKind::TechnoType,
                        TypeRef(btype).id(),
                        &mut buf,
                    )
                    .unwrap_or("");
                    Line::new()
                        .text("ironmarshal: opening neutral probe ")
                        .text(tname)
                        .text(" at ")
                        .num(i64::from(cell.x()))
                        .text(",")
                        .num(i64::from(cell.y()))
                        .text(" dist ")
                        .num(isqrt(d2))
                        .text(" prio ")
                        .num(prio.unwrap_or(0))
                        .text(" space ")
                        .num(get(building, Prop::TransportSpaceLeft).unwrap_or(-9))
                        .text(" cap ")
                        .num(if btype > 0 {
                            get(Techno(btype), Prop::Passengers).unwrap_or(-9)
                        } else {
                            -9
                        })
                        .log();
                }
                // Bridge huts (prio 1) belong to bridge doctrine;
                // opening capture is for income/tech buildings.
                if let Some(prio) = prio.filter(|&p| p >= 3) {
                    if ld(&OPEN_NEUTRAL_CELL) != cell.0 {
                        st(&OPEN_NEUTRAL_SEEN, ld(&OPEN_NEUTRAL_SEEN) + 1);
                    }
                    st(&OPEN_NEUTRAL_CELL, cell.0);
                    let score = prio * 10000 - d2;
                    if score > tech_score {
                        tech_score = score;
                        tech = building;
                        tech_cell = cell.0;
                    }
                } else if gar.is_none() && d2 <= 30 * 30 {
                    let space = get(building, Prop::TransportSpaceLeft).unwrap_or(0);
                    let cap = if btype > 0 {
                        get(Techno(btype), Prop::Passengers).unwrap_or(0)
                    } else {
                        0
                    };
                    if space > 0 || cap > 0 {
                        gar = building;
                        gar_cell = cell.0;
                    }
                }
            }
        }
        // Capture dispatch. Engineer must be on-map: owned() also
        // matches the factory-held queued engineer, whose capture
        // order is refused GONE (BayOPigs probe cmd17 reason1).
        let mut eng = [Techno(NO_HANDLE); 4];
        let elen = collect(ENGINEER, &mut eng, 0);
        let engineer = eng[..elen]
            .iter()
            .find(|e| eng_free_for(e.0, 2))
            .copied()
            .unwrap_or(Techno(NO_HANDLE));
        if !tech.is_none() && engineer.is_none() && elen > 0 {
            st(&ENG_RESERVE_BLOCK, ld(&ENG_RESERVE_BLOCK) + 1);
        }
        if !tech.is_none() && engineer.is_none() {
            gate_inc(4);
        } else if !tech.is_none() && army_size() < 20 {
            gate_inc(3);
        } else if !tech.is_none()
            && (ld(&OPEN_CAPTURE_DISPATCH) >= 3
                || distance2(Cell(tech_cell), yard_cell) > 50 * 50
                || frame - ld(&OPEN_CAPTURE_FRAME) < 3000
                || current == Mode::Defend)
        {
            gate_inc(5);
        }
        // Close oil (<=30 cells) pays back fast; army 16 suffices
        // (army>=20 under pressure was unreachable -- audit).
        // Ablation: close-oil army16 hurt Death1 (55516->46218,
        // neutral_close 5/32 in team seats); army>=20 restored,
        // counter kept to prove the gate.
        let neutral_army_ok = army_size() >= 20;
        if neutral_army_ok && army_size() < 20 && !tech.is_none() {
            st(&NEUTRAL_CLOSE, ld(&NEUTRAL_CLOSE) + 1);
        }
        if !tech.is_none()
            && !engineer.is_none()
            && ld(&OPEN_CAPTURE_DISPATCH) < if NEUTRAL_EXT_ON { 3 } else { 2 }
            && neutral_army_ok
            && distance2(Cell(tech_cell), yard_cell)
                <= if NEUTRAL_EXT_ON { 50 * 50 } else { 42 * 42 }
            && frame - ld(&OPEN_CAPTURE_FRAME) >= if NEUTRAL_EXT_ON { 3000 } else { 4500 }
            && current != Mode::Defend
            && me()
                .order(&Order::capture_building(&[engineer], tech))
                .is_ok()
        {
            eng_reserve(engineer.0, 2);
            st(&ENG_TASK_NEUTRAL, ld(&ENG_TASK_NEUTRAL) + 1);
            st(&OPEN_CAPTURE_FRAME, frame);
            st(&OPEN_CAPTURE_TARGET, tech.0);
            st(&OPEN_CAPTURE_DISPATCH, ld(&OPEN_CAPTURE_DISPATCH) + 1);
            // Bridge doctrine must not double-dispatch the engineer.
            st(&BRIDGE_REPAIR_FRAME, frame);
            // No escort attack-move onto the building cell: the
            // escort stands on the entry cell and the engineer
            // never gets in (BayOPigs oil dist 15, dispatch at
            // 1156, still neutral at 12016).
            let sent = 0;
            Line::new()
                .text("ironmarshal: opening neutral capture dispatch count ")
                .num(ld(&OPEN_CAPTURE_DISPATCH))
                .text(" escort ")
                .num(sent)
                .log();
        } else if !gar.is_none()
            && frame < 9000
            && frame - ld(&OPEN_GARRISON_FRAME) >= 2700
            && count_standing(INFANTRY) >= 8
            && current != Mode::Defend
        {
            // Garrison: Enter order on a civilian building near
            // home (defensive strongpoint, Logan opening idea).
            let mut inf = [Techno(NO_HANDLE); 8];
            let len = collect(INFANTRY, &mut inf, 0);
            let mut squad = [Techno(NO_HANDLE); 3];
            let mut n = 0;
            for &u in &inf[..len] {
                if n < 3 && !is_open_scout(u) {
                    squad[n] = u;
                    n += 1;
                }
            }
            if n == 3
                && me()
                    .order(&Order::new(Command::Enter, gar.0, 0, &squad))
                    .is_ok()
            {
                st(&OPEN_GARRISON_FRAME, frame);
                st(&OPEN_GARRISON_TARGET, gar.0);
                st(&OPEN_GARRISON_DISPATCH, ld(&OPEN_GARRISON_DISPATCH) + 1);
                Line::new()
                    .text("ironmarshal: opening garrison dispatch count ")
                    .num(ld(&OPEN_GARRISON_DISPATCH))
                    .text(" at ")
                    .num(i64::from(Cell(gar_cell).x()))
                    .text(",")
                    .num(i64::from(Cell(gar_cell).y()))
                    .log();
            }
        }
        // Engineer steal: visible enemy yard close by, engineer
        // idle, army escort available (close-start branch).
        if ld(&OPEN_CLOSE) == 1
            && !engineer.is_none()
            && frame < 15000
            && frame - ld(&OPEN_CAPTURE_FRAME) >= 2700
            && army_size() >= 14
            && current != Mode::Defend
        {
            let mut find = Find::objects()
                .seen_by(me())
                .where_prop(Prop::Visible, Op::Eq, 1)
                .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
                .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
            let mut page = [NO_HANDLE; 16];
            if let Ok((count, _)) = find.page(&mut page, 0) {
                for &raw in &page[..count] {
                    let building = Techno(raw);
                    let btype = get(building, Prop::Type).unwrap_or(0);
                    let is_yard = (0..3).any(|side| ld(&TYPES[side][YARD]) == btype);
                    let near = get(building, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 45 * 45);
                    if is_yard
                        && near
                        && me()
                            .order(&Order::capture_building(&[engineer], building))
                            .is_ok()
                    {
                        eng_reserve(engineer.0, 3);
                        st(&ENG_TASK_STEAL, ld(&ENG_TASK_STEAL) + 1);
                        st(&OPEN_CAPTURE_FRAME, frame);
                        st(&OPEN_STEAL_DISPATCH, ld(&OPEN_STEAL_DISPATCH) + 1);
                        Line::new()
                            .text("ironmarshal: opening engineer steal dispatch count ")
                            .num(ld(&OPEN_STEAL_DISPATCH))
                            .log();
                        break;
                    }
                }
            }
        }
    }
}
