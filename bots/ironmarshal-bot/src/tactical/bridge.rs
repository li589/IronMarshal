//! Active bridge demolition and repair doctrine.
//!
//! Defending units force-attack a bridge deck when a stronger enemy group is
//! crossing it near home; outside that window an idle engineer captures the
//! visible neutral bridge repair hut (CABHUT). The two branches share one
//! blow/repair mutex and a capture-target memory so an engineer is not
//! re-tasked mid-route.

use crate::*;

pub(crate) fn kd_bridge_doctrine(yard_cell: Cell, frame: i64) {
    if !KD_BRIDGE_ON || budget_left() <= 300_000 || frame - ld(&KD_BRIDGE_AT) < 600 {
        return;
    }
    st(&KD_BRIDGE_AT, frame);

    // Visible hostile units standing on a bridge deck near home (high bridge
    // via OnBridge, low bridge via the cell's BridgeDeck property).
    let mut find = visible_enemies(me()).where_prop(Prop::OnBridge, Op::Eq, 1);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut enemy_deck, mut deck_cell) = (0i64, 0i64);
    let mut enemy_power = 0i64;
    let mut best_d2 = i64::MAX;
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                continue;
            };
            let d2 = distance2(cell, yard_cell);
            if d2 > 2500 {
                continue;
            }
            let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
            let cost = get(
                TypeRef(get(unit, Prop::Type).unwrap_or(0)),
                Prop::Cost,
            )
            .unwrap_or(700);
            enemy_power += decision::unit_power(cost, hp, 100);
            enemy_deck += 1;
            if d2 < best_d2 {
                best_d2 = d2;
                deck_cell = cell.0;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    // Low bridges do not set OnBridge; scan visible ground enemies whose cell
    // reports a standing low deck (BridgeDeck == 2) within the same radius.
    if deck_cell == 0 {
        let mut low = visible_enemies(me());
        let mut after = 0;
        for _ in 0..2 {
            let Ok((count, next)) = low.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let unit = Techno(raw);
                let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                    continue;
                };
                let d2 = distance2(cell, yard_cell);
                if d2 > 2500 || get(cell, Prop::BridgeDeck).unwrap_or(0) != 2 {
                    continue;
                }
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                let cost = get(
                    TypeRef(get(unit, Prop::Type).unwrap_or(0)),
                    Prop::Cost,
                )
                .unwrap_or(700);
                enemy_power += decision::unit_power(cost, hp, 100);
                enemy_deck += 1;
                if d2 < best_d2 {
                    best_d2 = d2;
                    deck_cell = cell.0;
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }

    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    let own_deck = army[..len]
        .iter()
        .filter(|&&u| get(u, Prop::OnBridge).unwrap_or(0) != 0)
        .count() as i64;
    let defense_power = len as i64 * decision::unit_power(900, 100, 100)
        + count_standing(DEFENSE) * 8;
    let defending = ld(&THREAT_NEAR) >= 2 || enemy_deck >= 3;
    let wave_out = frame - ld(&KD_GROUND_AT) < 1800 && ld(&WAVES) > 0;
    if frame - ld(&BRIDGE_BLOW_FRAME) >= 2700
        && deck_cell != 0
        && decision::blow_bridge_wanted(
            defending,
            enemy_power,
            defense_power,
            own_deck,
            enemy_deck,
            wave_out,
        )
    {
        let mut shooters = [Techno(NO_HANDLE); 16];
        let mut sn = 0usize;
        for &unit in &army[..len] {
            if sn >= shooters.len() {
                break;
            }
            if lease_can_claim(unit, OrderOwner::Bridge, frame) {
                shooters[sn] = unit;
                sn += 1;
            }
        }
        if sn > 0
            && send_order(
                me(),
                &Order::new(Command::ForceAttackCell, deck_cell, 0, &shooters[..sn]),
            )
            .is_ok()
        {
            lease_claim(&shooters[..sn], OrderOwner::Bridge, frame, 300);
            st(&BRIDGE_BLOW_FRAME, frame);
            st(&BRIDGE_BLOWS, ld(&BRIDGE_BLOWS) + 1);
            Line::new()
                .text("ironmarshal: blow bridge deck enemy ")
                .num(enemy_deck)
                .text(" count ")
                .num(ld(&BRIDGE_BLOWS))
                .log();
            return;
        }
    }

    // Capture memory: count an actual owner change instead of dispatch count,
    // and keep the same hut target reserved while the engineer is en route.
    if ld(&BRIDGE_TARGET) != 0 {
        let target = Techno(ld(&BRIDGE_TARGET));
        let eng = Techno(ld(&BRIDGE_ENGINEER));
        let captured = get(target, Prop::Owner).unwrap_or(-1) == me().0;
        // A bridge repair hut consumes the entering engineer instead of
        // changing owner; count that completion as a repair.
        let consumed = !eng.is_none()
            && (get(eng, on_map()).unwrap_or(0) == 0
                || get(eng, Prop::HealthPercent).unwrap_or(100) <= 0);
        if captured || consumed {
            st(&BRIDGE_CAPTURED, ld(&BRIDGE_CAPTURED) + 1);
            st(&BRIDGE_TARGET, 0);
            st(&BRIDGE_ENGINEER, 0);
            Line::new()
                .text("ironmarshal: bridge hut repaired count ")
                .num(ld(&BRIDGE_CAPTURED))
                .log();
        } else if frame - ld(&BRIDGE_TARGET_FRAME) < 2700 {
            gate_inc(2);
            return;
        } else {
            st(&BRIDGE_TARGET, 0);
            st(&BRIDGE_ENGINEER, 0);
        }
    }

    let urgent = decision::bridge_repair_urgent(len as i64, enemy_deck);
    if decision::bridge_repair_risky(
        urgent,
        defending,
        enemy_deck,
        ld(&THREAT_NEAR),
        frame - ld(&BRIDGE_BLOW_FRAME),
    ) {
        gate_inc(1);
        return;
    }
    if frame - ld(&BRIDGE_REPAIR_FRAME) < decision::bridge_repair_cooldown(urgent) {
        gate_inc(2);
        return;
    }
    let mut engs = [Techno(NO_HANDLE); 8];
    let elen = collect(ENGINEER, &mut engs, 0).min(8);
    let mut engineer = Techno(NO_HANDLE);
    for &e in &engs[..elen] {
        if !eng_free_for(e.0, 1) {
            continue;
        }
        let m = get(e, Prop::Mission).unwrap_or(-1);
        if m == Mission::Guard as i64
            || m == Mission::AreaGuard as i64
            || m == Mission::Stop as i64
        {
            engineer = e;
            break;
        }
    }
    if engineer.is_none() {
        if elen > 0 {
            st(&ENG_RESERVE_BLOCK, ld(&ENG_RESERVE_BLOCK) + 1);
        }
        gate_inc(0);
        return;
    }
    let hut_type = ld(&TECH_TYPES[4]);
    if hut_type == 0 || frame - ld(&BRIDGE_HUT_AT) < 1200 {
        return;
    }
    st(&BRIDGE_HUT_AT, frame);
    let needs_repair_prop = ld(&VISIBLE_BRIDGE_NEEDS_REPAIR);
    let prop_supported = ld(&BRIDGE_PROP_SUPPORTED);
    let fallback_repair = own_deck > 0 || ld(&BRIDGE_BLOWS) > 0;
    if (needs_repair_prop == 0 || prop_supported == 0) && !fallback_repair {
        gate_inc(2);
        return;
    }
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let engineer_cell = get(engineer, Prop::Cell).map(Cell).unwrap_or(yard_cell);
    let mut best_hut = Techno(NO_HANDLE);
    let mut best_hut_d2 = i64::MAX;
    let mut page = [NO_HANDLE; 16];
    let mut after = 0;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let hut = Techno(raw);
            if get(hut, Prop::Type).unwrap_or(0) != hut_type {
                continue;
            }
            let needs_repair = if needs_repair_prop != 0 && prop_supported != 0 {
                match get(hut, Prop(needs_repair_prop as i32)) {
                    Ok(value) => {
                        st(&BRIDGE_PROP_SUPPORTED, 1);
                        Some(value != 0)
                    }
                    Err(_) => {
                        st(&BRIDGE_PROP_SUPPORTED, 0);
                        None
                    }
                }
            } else {
                None
            };
            if needs_repair == Some(false)
                || (needs_repair.is_none()
                    && (!fallback_repair
                        || (own_deck > 0 && get(hut, Prop::HealthPercent).unwrap_or(100) >= 100)))
            {
                st(&BRIDGE_HUT_SKIPS, ld(&BRIDGE_HUT_SKIPS) + 1);
                continue;
            }
            let Ok(cell) = get(hut, Prop::Cell).map(Cell) else {
                continue;
            };
            if distance2(cell, yard_cell) <= 3600 {
                let d2 = distance2(cell, engineer_cell);
                if d2 < best_hut_d2 {
                    best_hut = hut;
                    best_hut_d2 = d2;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if !best_hut.is_none() {
        let hut_cell = get(best_hut, Prop::Cell).map(Cell).unwrap_or(Cell(0));
        if send_order(me(), &Order::capture_building(&[engineer], best_hut)).is_ok() {
            st(&BRIDGE_REPAIR_FRAME, frame);
            st(&BRIDGE_TARGET, best_hut.0);
            st(&BRIDGE_TARGET_FRAME, frame);
            st(&BRIDGE_ENGINEER, engineer.0);
            eng_reserve(engineer.0, 1);
            st(&ENG_TASK_BRIDGE, ld(&ENG_TASK_BRIDGE) + 1);
            st(&BRIDGE_REPAIRS, ld(&BRIDGE_REPAIRS) + 1);
            if urgent {
                st(&BRIDGE_URGENT, ld(&BRIDGE_URGENT) + 1);
            }
            Line::new()
                .text("ironmarshal: engineer bridge repair dispatch count ")
                .num(ld(&BRIDGE_REPAIRS))
                .text(" hut ")
                .num(1)
                .text(" at ")
                .num(i64::from(hut_cell.x()))
                .text(",")
                .num(i64::from(hut_cell.y()))
                .log();
        }
    }
}
