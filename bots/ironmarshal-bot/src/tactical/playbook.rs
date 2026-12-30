//! Tactics: defensive micro, superweapons, multi-front sector
//! scheduling, ambush / dual-front / weijiu / harass / air playbook,
//! and hero / kite / lure.

use crate::*;

// ------------------------------------------------------- Tactical (M5c)

/// Building valuation for focus fire: production, power and defense
/// first, then economy, then everything else. Type comparison against
/// all three sides' known types; only called on visible buildings.
pub(crate) fn building_kind_bonus(building: Techno) -> i64 {
    let Ok(ty) = get(building, Prop::Type) else {
        return 0;
    };
    for side in 0..SIDES.len() {
        for (slot, bonus) in [
            (WAR_FACTORY, 6),
            (BARRACKS, 5),
            (POWER, 5),
            (DEFENSE, 4),
            (REFINERY, 3),
            (LAB, 3),
            (RADAR, 2),
            (YARD, 2),
        ] {
            if ld(&TYPES[side][slot]) == ty {
                return bonus;
            }
        }
    }
    0
}

pub(crate) fn is_retreating(unit: Techno, frame: i64) -> bool {
    RETREATING
        .iter()
        .zip(RETREAT_UNTIL.iter())
        .any(|(handle, until)| ld(handle) == unit.0 && frame < ld(until))
}

pub(crate) fn mark_retreating(unit: Techno, frame: i64) {
    for (handle, until) in RETREATING.iter().zip(RETREAT_UNTIL.iter()) {
        if ld(handle) == unit.0 || ld(handle) == 0 || frame >= ld(until) {
            st(handle, unit.0);
            st(until, frame + 1800);
            return;
        }
    }
}

pub(crate) fn clear_retreating(unit: Techno) {
    for handle in RETREATING.iter() {
        if ld(handle) == unit.0 {
            st(handle, 0);
        }
    }
}

/// Defend-only tactical micro, evaluated every strategy visit
/// (30 frames): low-health vehicles break off to the yard, and the
/// healthy army focus-fires wounded visible attackers. Attack waves
/// are deliberately NOT microed: amazon ablations (formation split,
/// focus chasing, low-health/wave retreat, kiting, AA following) all
/// broke the M5b deathball trade and lost a won game, while defend
/// micro won earlier with a better exchange. Returns true when an
/// order was issued (defend fallback skipped). Fair play: `Visible`.
pub(crate) fn micro(yard_cell: Cell, frame: i64, _current: Mode) -> bool {
    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    if len == 0 {
        return false;
    }
    // 1. Low-health break-off (vehicles; infantry trades cheaply).
    let mut healthy = [Techno(NO_HANDLE); 96];
    let mut healthy_len = 0usize;
    let mut broke_off = false;
    for &unit in &army[..len] {
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        if hp >= decision::RECOVER_HP {
            clear_retreating(unit);
        }
        let category = get(unit, Prop::Category).unwrap_or(-1);
        let far = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|cell| distance2(cell, yard_cell) > 64);
        if category == Category::Vehicle as i64
            && hp < decision::RETREAT_HP
            && far
            && get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0
            && !is_retreating(unit, frame)
        {
            mark_retreating(unit, frame);
            let _ = send_order(me(), &Order::move_to(&[unit], yard_cell));
            broke_off = true;
            continue;
        }
        if !is_retreating(unit, frame) && !in_squad(&AMBUSH, unit) && !is_hero_squad(unit) {
            healthy[healthy_len] = unit;
            healthy_len += 1;
        }
    }
    if healthy_len == 0 {
        return broke_off;
    }
    // Army centroid of healthy units away from home (the wave), else all.
    let (mut cx, mut cy, mut far_count) = (0i64, 0i64, 0i64);
    for &unit in &healthy[..healthy_len] {
        if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
            if distance2(cell, yard_cell) > 625 {
                cx += i64::from(cell.x());
                cy += i64::from(cell.y());
                far_count += 1;
            }
        }
    }
    let centroid = if far_count > 0 {
        Cell::at((cx / far_count) as u16, (cy / far_count) as u16)
    } else {
        yard_cell
    };
    // Scan visible enemies near the centroid: focus candidate + count.
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut focus: Option<(Techno, Cell)> = None;
    let mut focus_is_building = false;
    let mut focus_hp = 100i64;
    let mut focus_utility = i64::MIN;
    for _ in 0..6 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let enemy = Techno(raw);
            let category = get(enemy, Prop::Category).unwrap_or(-1);
            let Ok(cell) = get(enemy, Prop::Cell).map(Cell) else {
                continue;
            };
            let dist2 = distance2(cell, centroid);
            if dist2 > 20 * 20 {
                continue;
            }
            let (category_bonus, kind_bonus) = match category {
                c if c == Category::Vehicle as i64 => (2, 0),
                c if c == Category::Infantry as i64 => (1, 0),
                c if c == Category::Aircraft as i64 => (4, 0),
                c if c == Category::Building as i64 => (0, building_kind_bonus(enemy)),
                _ => continue,
            };
            let hp = get(enemy, Prop::HealthPercent).unwrap_or(100);
            let utility = decision::focus_utility(category_bonus, kind_bonus, hp, dist2);
            if utility > focus_utility {
                focus_utility = utility;
                focus = Some((enemy, cell));
                focus_is_building = category == Category::Building as i64;
                focus_hp = hp;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    // Focus fire: reissue only on target change or slow refresh, so
    // units are not re-pathed every visit.
    let mut acted = broke_off;
    // Focus only pays when it finishes a wounded shooter or burns a
    // building no defender is covering; otherwise attack-move's own
    // target acquisition trades better than chasing.
    let focus_worth = !focus_is_building && focus_hp < 60;
    if let Some((target, target_cell)) = focus.filter(|_| focus_worth) {
        if target.0 != ld(&FOCUS) || frame - ld(&FOCUS_FRAME) >= 450 {
            let mut shooters = [Techno(NO_HANDLE); 96];
            let mut shooters_len = 0usize;
            for &unit in &healthy[..healthy_len] {
                let near = get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|cell| distance2(cell, target_cell) <= 18 * 18);
                if near {
                    shooters[shooters_len] = unit;
                    shooters_len += 1;
                }
            }
            if shooters_len >= 3 {
                if send_order(me(), &Order::attack(&shooters[..shooters_len], target))
                    .is_ok()
                {
                    st(&FOCUS, target.0);
                    st(&FOCUS_FRAME, frame);
                    acted = true;
                }
            }
        } else {
            acted = true;
        }
    }
    acted
}

// ------------------------------------------------------- Playbook (M5e-1)

pub(crate) fn in_squad<const N: usize>(squad: &[AtomicI64; N], unit: Techno) -> bool {
    unit.0 != 0 && squad.iter().any(|h| ld(h) == unit.0)
}

pub(crate) fn squad_alive<const N: usize>(squad: &[AtomicI64; N]) -> i64 {
    squad
        .iter()
        .filter(|h| {
            ld(h) != 0
                && !Techno(ld(h)).is_none()
                && get(Techno(ld(h)), Prop::HealthPercent).unwrap_or(0) > 0
        })
        .count() as i64
}

/// Superweapon firing: query own granted supers (Ready prop),
/// pick a target by kind, launch through order kind 19.
/// Offensive supers go to the freshest enemy intel / far influence
/// peak, never within 30 cells of the own yard (Visible-derived
/// intel only). Iron Curtain covers the yard under threat.
/// Chronosphere is two-stage: sphere on the own yard/army cell,
/// warp to enemy intel on a later visit.
pub(crate) fn superweapon(yard_cell: Cell, frame: i64) {
    // Throttle the granted-supers scan to every 900 frames: run
    // every strategy visit it eats the ops budget playbook jobs
    // gate on and shifts amazon outcomes (seed1 spent 76820 ->
    // 57946 with an unthrottled scan, no launches involved).
    if frame - ld(&SW_CHECK_FRAME) < 900 || frame - ld(&SW_LAST_FRAME) < 900 {
        return;
    }
    st(&SW_CHECK_FRAME, frame);
    let side = ld(&SIDE).max(0) as usize;
    let intel = Cell(ld(&INTEL_CELL));
    let intel_fresh = ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) < 12000;
    let offensive = if intel_fresh {
        intel
    } else if ld(&ENEMY_PEAK_FAR_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_FAR_CELL))
    } else {
        Cell(0)
    };
    // Chrono stage 2 first: a pending warp outranks a fresh launch.
    if frame - ld(&SW_CHRONO_SINCE) < 2700 && offensive.0 != 0 {
        let warp = TypeRef(ld(&SW_TYPES[side][2]));
        if !warp.is_none()
            && send_order(me(), &Order::launch_super_weapon(warp, offensive))
                .is_ok()
        {
            st(&SW_CHRONO_SINCE, -100000);
            st(&SW_LAST_FRAME, frame);
            st(&SW_LAUNCHES, ld(&SW_LAUNCHES) + 1);
            Line::new()
                .text("ironmarshal: superweapon chrono warp to ")
                .num(i64::from(offensive.x()))
                .text(",")
                .num(i64::from(offensive.y()))
                .log();
            return;
        }
    }
    let mut find = Find::super_weapons().owned_by(me());
    let mut page = [NO_HANDLE; 16];
    let Ok((count, _)) = find.page(&mut page, 0) else {
        return;
    };
    for &raw in &page[..count] {
        let sw = Techno(raw);
        if get(sw, Prop::Ready).unwrap_or(0) == 0 {
            continue;
        }
        let ty_ref = TypeRef(get(sw, Prop::Type).unwrap_or(0));
        let slot = (0..2).find(|&i| ld(&SW_TYPES[side][i]) == ty_ref.0);
        let Some(slot) = slot else { continue };
        st(&SW_READY_SEEN, ld(&SW_READY_SEEN) + 1);
        // slot 1 of Soviet/Allied is the support super (iron
        // curtain / chronosphere); Yuri slot 1 is offensive.
        let support = slot == 1 && side != 2;
        let target = if support {
            if ld(&THREAT_NEAR) < 3 && side == 0 {
                continue; // iron curtain: hold until threatened
            }
            yard_cell
        } else {
            if offensive.0 == 0 || distance2(offensive, yard_cell) <= 900 {
                continue; // no safe offensive target yet
            }
            offensive
        };
        if send_order(me(), &Order::launch_super_weapon(ty_ref, target))
            .is_ok()
        {
            st(&SW_LAST_FRAME, frame);
            st(&SW_LAUNCHES, ld(&SW_LAUNCHES) + 1);
            if support && side == 1 {
                st(&SW_CHRONO_SINCE, frame);
            }
            Line::new()
                .text("ironmarshal: superweapon launch slot ")
                .num(slot as i64)
                .text(" charge ")
                .num(get(sw, Prop::ChargePercent).unwrap_or(-1))
                .text(" target ")
                .num(i64::from(target.x()))
                .text(",")
                .num(i64::from(target.y()))
                .log();
            return;
        }
    }
}

/// Map span from public start waypoints (diameter), cached.
pub(crate) fn map_span() -> i64 {
    let cached = ld(&MAP_SPAN);
    if cached > 0 {
        return cached;
    }
    let mut cells = [0i64; 8];
    let mut n = 0usize;
    for i in 0..8 {
        if let Ok(cell) = get(Waypoint::number(i), Prop::Cell).map(Cell) {
            cells[n] = cell.0;
            n += 1;
        }
    }
    let mut span = 0i64;
    for i in 0..n {
        for j in i + 1..n {
            span = span.max(isqrt(distance2(Cell(cells[i]), Cell(cells[j]))));
        }
    }
    if span <= 0 {
        span = 120;
    }
    st(&MAP_SPAN, span);
    span
}

pub(crate) fn sectors_now(army: i64) -> i64 {
    let sectors = decision::sector_count(map_span(), army, count_standing(REFINERY));
    st(&MF_SECTORS, sectors);
    sectors
}

/// Simultaneous offensive lines: main wave (recent), harass, dual
/// flank, air strike. Updates the peak counter for bench evidence.
pub(crate) fn active_fronts(frame: i64) -> i64 {
    let mut fronts = 0i64;
    if ld(&WAVES) > 0 && frame - ld(&WAVE_FRAME) < 2700 {
        fronts += 1;
    }
    if ld(&HARASS_START) > 0 {
        fronts += 1;
    }
    if ld(&DUAL_START) > 0 {
        fronts += 1;
    }
    if ld(&AIR_SINCE) > 0 {
        fronts += 1;
    }
    if fronts > ld(&MF_PEAK) {
        st(&MF_PEAK, fronts);
    }
    fronts
}

pub(crate) fn front_slot_open(frame: i64, army: i64) -> bool {
    st(&MF_EVALS, ld(&MF_EVALS) + 1);
    active_fronts(frame) < decision::front_cap(army, sectors_now(army))
}

pub(crate) fn playbook(yard_cell: Cell, frame: i64, current: Mode) {
    if !tier().playbook {
        return;
    }
    let _ = active_fronts(frame);
    // Ops throttle: playbook groups rotate over three strategy
    // visits (90 frames); every squad exit/trigger check still
    // runs at least that often, and no visit pays for all eight
    // playbook scans at once.
    match (frame / 30) % 3 {
        0 => {
            if HARASS_ON {
                harass(yard_cell, frame, current);
            }
            if AIR_ON {
                air_strike(yard_cell, frame, current);
            }
        }
        1 => {
            if AMBUSH_ON {
                ambush(yard_cell, frame, current);
            }
            if DUAL_ON {
                dual_exit_check(yard_cell, frame);
            }
            if WEIJIU_ON {
                weijiu(yard_cell, frame, current);
            }
        }
        _ => {
            if HERO_ON {
                hero(yard_cell, frame, current);
            }
            if KITE_ON {
                kite(yard_cell, frame, current);
            }
            if LURE_ON {
                lure(yard_cell, frame, current);
            }
        }
    }
}

/// M5e-2 defensive ambush: a squad waits on the flank of the enemy
/// approach (IM peak cell), triggers when the enemy enters range.
/// Defend-period play; never splits an attack wave.
pub(crate) fn ambush(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&AMBUSH_START) > 0 {
        let alive = squad_alive(&AMBUSH);
        let cell = Cell(ld(&AMBUSH_CELL));
        let peak = Cell(ld(&ENEMY_PEAK_CELL));
        let enemy_near_squad =
            ld(&ENEMY_PEAK_CELL) != 0 && ld(&ENEMY_POWER_NEAR) > 0 && distance2(peak, cell) <= 144;
        let bypassed = ld(&ENEMY_POWER_NEAR) > 0
            && distance2(peak, yard_cell) <= 225
            && distance2(peak, cell) > 225;
        let triggered = enemy_near_squad
            || AMBUSH
                .iter()
                .any(|h| ld(h) != 0 && get(Techno(ld(h)), Prop::NearbyEnemyCount).unwrap_or(0) > 0);
        if triggered && !bypassed {
            let mut squad = [Techno(NO_HANDLE); 12];
            let mut n = 0usize;
            for h in AMBUSH.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let target = if ld(&ENEMY_PEAK_CELL) != 0 {
                    peak
                } else {
                    cell
                };
                let _ = send_order(me(), &Order::attack_move(&squad[..n], target));
            }
            st(&AMBUSH_START, 0);
            st(&AMBUSH_UNTIL, frame + decision::AMBUSH_COOLDOWN);
            st(&AMBUSH_TRIGGERS, ld(&AMBUSH_TRIGGERS) + 1);
            Line::new()
                .text("ironmarshal: ambush trigger alive ")
                .num(alive)
                .text(" triggers ")
                .num(ld(&AMBUSH_TRIGGERS))
                .log();
            return;
        }
        if current == Mode::Attack
            || decision::ambush_should_exit(
                frame - ld(&AMBUSH_SINCE),
                ld(&AMBUSH_START),
                alive,
                bypassed,
            )
        {
            let mut squad = [Techno(NO_HANDLE); 12];
            let mut n = 0usize;
            for h in AMBUSH.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let _ = send_order(me(), &Order::move_to(&squad[..n], yard_cell));
            }
            st(&AMBUSH_START, 0);
            st(&AMBUSH_UNTIL, frame + decision::AMBUSH_COOLDOWN);
            st(&AMBUSH_EXITS, ld(&AMBUSH_EXITS) + 1);
            Line::new()
                .text("ironmarshal: ambush exit alive ")
                .num(alive)
                .text(" bypassed ")
                .num(i64::from(bypassed))
                .text(" exits ")
                .num(ld(&AMBUSH_EXITS))
                .log();
        }
        return;
    }
    // Start gate: enemy approaching (visible power near, peak known)
    // but not yet a full defend emergency handled by micro alone.
    if current == Mode::Attack
        || frame < ld(&AMBUSH_UNTIL)
        || ld(&AMBUSH_COUNT) >= decision::AMBUSH_MAX_PER_MATCH
        || ld(&ENEMY_PEAK_CELL) == 0
        || ld(&ENEMY_POWER_NEAR) <= 0
    {
        return;
    }
    let army = army_size();
    let occupied = harass_alive() + squad_alive(&ESCORT) + i64::from(ld(&LURE_UNIT) != 0);
    let squad_size = (army * 30 / 100).min(decision::AMBUSH_MAX_UNITS);
    let squad_power = decision::unit_power(900, 100, 100) * squad_size;
    if !decision::ambush_eligible(
        army,
        squad_size,
        occupied,
        0,
        squad_power,
        ld(&ENEMY_POWER_NEAR),
    ) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect(VEHICLE, &mut units, 0);
    let mut squad = [Techno(NO_HANDLE); 12];
    let mut n = 0usize;
    for &unit in &units[..len] {
        if n >= squad_size as usize {
            break;
        }
        if !in_squad(&HARASS, unit) {
            squad[n] = unit;
            n += 1;
        }
    }
    if (n as i64) < squad_size {
        return;
    }
    // Ambush cell: two thirds from yard to enemy peak, offset flank.
    let peak = Cell(ld(&ENEMY_PEAK_CELL));
    let ax = (i64::from(yard_cell.x()) * 1 + i64::from(peak.x()) * 2) / 3;
    let ay = (i64::from(yard_cell.y()) * 1 + i64::from(peak.y()) * 2) / 3;
    let cell = Cell::at((ax + 4).clamp(1, 250) as u16, (ay - 4).clamp(1, 250) as u16);
    if send_order(me(), &Order::move_to(&squad[..n], cell)).is_ok() {
        for (i, h) in AMBUSH.iter().enumerate() {
            st(h, if i < n { squad[i].0 } else { 0 });
        }
        st(&AMBUSH_START, squad_size);
        st(&AMBUSH_SINCE, frame);
        st(&AMBUSH_CELL, cell.0);
        st(&AMBUSH_COUNT, ld(&AMBUSH_COUNT) + 1);
        Line::new()
            .text("ironmarshal: ambush start count ")
            .num(ld(&AMBUSH_COUNT))
            .text(" units ")
            .num(squad_size)
            .text(" enemy_power ")
            .num(ld(&ENEMY_POWER_NEAR))
            .log();
    }
}

/// M5e-2 dual-route flank exit check (launch is in attack_wave).
pub(crate) fn dual_exit_check(yard_cell: Cell, frame: i64) {
    if ld(&DUAL_START) <= 0 {
        return;
    }
    let alive = squad_alive(&DUAL);
    let flank_power = decision::unit_power(900, 100, 100) * alive;
    // Enemy power near flank approximated by intel influence when the
    // flank target is the intel cell.
    let enemy_near = decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME));
    if decision::dual_should_exit(
        frame - ld(&DUAL_SINCE),
        ld(&DUAL_START),
        alive,
        flank_power,
        enemy_near,
    ) {
        let mut squad = [Techno(NO_HANDLE); 16];
        let mut n = 0usize;
        for h in DUAL.iter() {
            if ld(h) != 0 {
                squad[n] = Techno(ld(h));
                n += 1;
                st(h, 0);
            }
        }
        if n > 0 {
            // Intact flank converges on the main target (second
            // prong closes); mauled flank retreats home.
            if alive * 2 > ld(&DUAL_START) && ld(&DUAL_MAIN_CELL) != 0 {
                let _ = send_order(me(), &Order::attack_move(&squad[..n], Cell(ld(&DUAL_MAIN_CELL))));
            } else {
                let _ = send_order(me(), &Order::move_to(&squad[..n], yard_cell));
            }
        }
        st(&DUAL_START, 0);
        st(&DUAL_UNTIL, frame + decision::DUAL_COOLDOWN);
        st(&DUAL_EXITS, ld(&DUAL_EXITS) + 1);
        Line::new()
            .text("ironmarshal: dual exit alive ")
            .num(alive)
            .text(" exits ")
            .num(ld(&DUAL_EXITS))
            .log();
    }
}

/// M5e-2 besiege-to-rescue: while a wave is out and the base is
/// pressed, keep the wave on the enemy base when exchange utility
/// beats recall by 1.3x and the yard is not at risk. Active state
/// makes defend() order only near-yard units (reserve), so the wave
/// is not recalled.
pub(crate) fn weijiu(yard_cell: Cell, frame: i64, current: Mode) {
    let yard = owned(me(), ty(YARD));
    let yard_hp = get(yard, Prop::HealthPercent).unwrap_or(100);
    if ld(&WEIJIU_SINCE) > 0 {
        let threat_cleared = ld(&ENEMY_POWER_NEAR) <= 0;
        if decision::weijiu_should_exit(frame - ld(&WEIJIU_SINCE), yard_hp, threat_cleared) {
            if threat_cleared && yard_hp >= 40 {
                st(&WEIJIU_SUCCESS, ld(&WEIJIU_SUCCESS) + 1);
            }
            st(&WEIJIU_SINCE, 0);
            st(&WEIJIU_UNTIL, frame + decision::WEIJIU_COOLDOWN);
            st(&WEIJIU_EXITS, ld(&WEIJIU_EXITS) + 1);
            Line::new()
                .text("ironmarshal: weijiu exit success ")
                .num(ld(&WEIJIU_SUCCESS))
                .text(" exits ")
                .num(ld(&WEIJIU_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&WEIJIU_UNTIL)
        || ld(&WEIJIU_COUNT) >= decision::WEIJIU_MAX_PER_MATCH
        || frame - ld(&WAVE_FRAME) > 2700
        || ld(&WAVES) == 0
    {
        return;
    }
    // Wave units far from yard = exchange force; near units = reserve.
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut units);
    let mut far = 0i64;
    for &unit in &units[..len] {
        if get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) > 900)
        {
            far += 1;
        }
    }
    if far < 8 {
        return;
    }
    let exchange = decision::unit_power(900, 100, 100) * far;
    let defend_benefit = ld(&ENEMY_POWER_NEAR).max(1);
    let mcv_at_risk = yard_hp < 60 || ld(&ENEMY_POWER_NEAR) > exchange;
    if !decision::weijiu_eligible(
        exchange,
        defend_benefit,
        mcv_at_risk,
        frame - ld(&INTEL_FRAME),
    ) {
        return;
    }
    st(&WEIJIU_SINCE, frame);
    st(&WEIJIU_COUNT, ld(&WEIJIU_COUNT) + 1);
    Line::new()
        .text("ironmarshal: weijiu start count ")
        .num(ld(&WEIJIU_COUNT))
        .text(" far ")
        .num(far)
        .text(" enemy_power ")
        .num(ld(&ENEMY_POWER_NEAR))
        .log();
}

pub(crate) fn harass_alive() -> i64 {
    HARASS
        .iter()
        .filter(|h| {
            ld(h) != 0
                && !Techno(ld(h)).is_none()
                && get(Techno(ld(h)), Prop::HealthPercent).unwrap_or(0) > 0
        })
        .count() as i64
}

pub(crate) fn harass(yard_cell: Cell, frame: i64, current: Mode) {
    let active = ld(&HARASS_START) > 0;
    if active {
        let alive = harass_alive();
        // Visible guard strength near the intel cell.
        let target = Cell(ld(&INTEL_CELL));
        let mut guard = 0i64;
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
        let mut page = [NO_HANDLE; 32];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                let unit = Techno(raw);
                let cat = get(unit, Prop::Category).unwrap_or(-1);
                if (cat == Category::Vehicle as i64 || cat == Category::Infantry as i64)
                    && get(unit, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, target) <= 144)
                {
                    guard += 1;
                }
            }
        }
        let near_target = HARASS.iter().any(|h| {
            ld(h) != 0
                && get(Techno(ld(h)), Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, target) <= 400)
        });
        let effective_guard = if near_target || frame - ld(&HARASS_SINCE) > 300 {
            guard
        } else {
            0
        };
        if (current == Mode::Defend && ld(&THREAT_NEAR) >= 12)
            || decision::harass_should_exit(
                frame - ld(&HARASS_SINCE),
                ld(&HARASS_START),
                alive,
                effective_guard,
            )
        {
            let mut squad = [Techno(NO_HANDLE); 6];
            let mut n = 0usize;
            for h in HARASS.iter() {
                if ld(h) != 0 {
                    squad[n] = Techno(ld(h));
                    n += 1;
                    st(h, 0);
                }
            }
            if n > 0 {
                let _ = send_order(me(), &Order::move_to(&squad[..n], yard_cell));
            }
            st(&HARASS_START, 0);
            st(&HARASS_UNTIL, frame + decision::HARASS_COOLDOWN);
            st(&HARASS_EXITS, ld(&HARASS_EXITS) + 1);
            Line::new()
                .text("ironmarshal: harass exit alive ")
                .num(alive)
                .text(" guard ")
                .num(guard)
                .text(" exits ")
                .num(ld(&HARASS_EXITS))
                .log();
        }
        return;
    }
    if current == Mode::Defend
        || (frame - ld(&WAVE_FRAME) > 2700 && ld(&DUAL_START) <= 0 && ld(&AIR_SINCE) <= 0)
        || frame < ld(&HARASS_UNTIL)
        || ld(&HARASS_COUNT) >= decision::HARASS_MAX_PER_MATCH
        || ld(&INTEL_CELL) == 0
    {
        return;
    }
    let army = army_size();
    let squad_size = (army / 5).min(decision::HARASS_MAX_UNITS);
    // Expected values in credits: harvester ~1400 + mining pause;
    // squad loss priced at main-vehicle cost with guard discount.
    let kill_value = ld(&INTEL_HARVESTERS).max(2) * 1800;
    let loss_value = squad_size * 900 / 2;
    if !decision::harass_eligible(
        tier(),
        army,
        squad_size,
        frame - ld(&INTEL_FRAME),
        ld(&INTEL_HARVESTERS),
        ld(&INTEL_REFINERY) != 0,
        kill_value,
        loss_value,
    ) {
        return;
    }
    if !front_slot_open(frame, army)
        || !decision::occupation_ok(
            army,
            squad_alive(&DUAL) + squad_alive(&AMBUSH) + squad_alive(&ESCORT),
            squad_size,
            tier().reserve_percent,
        )
    {
        return;
    }
    if IM_HARASS_ON {
        let squad_power = decision::unit_power(900, 100, 100) * squad_size;
        let influence = decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME));
        if !tier().harass_im_ok(squad_power, influence) {
            return;
        }
    }
    let mut army_units = [Techno(NO_HANDLE); 96];
    let len = collect(VEHICLE, &mut army_units, 0);
    // Pick the vehicles nearest the yard (reserve side), never the
    // wave front: stealing deathball units was a hidden cost of the
    // old first-collected pick.
    let mut picked = [Techno(NO_HANDLE); 6];
    let mut picked_len = 0usize;
    let mut used = [false; 128];
    while (picked_len as i64) < squad_size {
        let mut best: Option<usize> = None;
        let mut best_d = i64::MAX;
        for i in 0..len {
            if used[i]
                || in_squad(&DUAL, army_units[i])
                || in_squad(&AMBUSH, army_units[i])
                || is_hero_squad(army_units[i])
            {
                continue;
            }
            let d = get(army_units[i], Prop::Cell)
                .map(Cell)
                .map(|c| distance2(c, yard_cell))
                .unwrap_or(i64::MAX);
            if d < best_d {
                best_d = d;
                best = Some(i);
            }
        }
        let Some(i) = best else { break };
        used[i] = true;
        picked[picked_len] = army_units[i];
        picked_len += 1;
    }
    if (picked_len as i64) < squad_size {
        return;
    }
    let n = squad_size as usize;
    for (i, h) in HARASS.iter().enumerate() {
        st(h, if i < n { picked[i].0 } else { 0 });
    }
    let target = Cell(ld(&INTEL_CELL));
    if send_order(me(), &Order::attack_move(&picked[..n], target))
        .is_ok()
    {
        st(&HARASS_START, squad_size);
        st(&HARASS_SINCE, frame);
        st(&HARASS_COUNT, ld(&HARASS_COUNT) + 1);
        Line::new()
            .text("ironmarshal: harass start count ")
            .num(ld(&HARASS_COUNT))
            .text(" units ")
            .num(squad_size)
            .text(" target ")
            .num(i64::from(target.x()))
            .text(",")
            .num(i64::from(target.y()))
            .text(" sector ")
            .num(decision::sector_of(
                i64::from(target.x()) - i64::from(yard_cell.x()),
                i64::from(target.y()) - i64::from(yard_cell.y()),
                ld(&MF_SECTORS),
            ))
            .text(" fronts ")
            .num(active_fronts(frame))
            .log();
    } else {
        for h in HARASS.iter() {
            st(h, 0);
        }
    }
}

pub(crate) fn air_strike(yard_cell: Cell, frame: i64, current: Mode) {
    let fast_air = SIDES[ld(&SIDE).max(0) as usize].fast_air;
    let mut wing = [Techno(NO_HANDLE); 8];
    let len = collect(AIRCRAFT, &mut wing, 0);
    if len == 0 {
        return;
    }
    let active = ld(&AIR_SINCE) > 0;
    if active {
        // Slow air (Kirov) carries unlimited bombs: Ammo reads 0
        // forever (v1 probe ammo_max 0 with 8 Kirovs standing),
        // which would abort every sortie on the first check.
        let ammo: i64 = if fast_air {
            wing[..len]
                .iter()
                .map(|u| get(*u, Prop::Ammo).unwrap_or(0))
                .sum()
        } else {
            1
        };
        let hp: i64 = wing[..len]
            .iter()
            .map(|u| get(*u, Prop::HealthPercent).unwrap_or(0))
            .sum();
        let start_hp = ld(&AIR_START_HP).max(1);
        let hp_loss = (start_hp - hp).max(0) * 100 / start_hp;
        let target_alive = ld(&AIR_TARGET) == 0
            || get(Techno(ld(&AIR_TARGET)), Prop::HealthPercent).unwrap_or(0) > 0;
        // Slow air needs a longer sortie window to reach the
        // target at all; fast air keeps hit-and-run 900.
        // Rush-economy: Yuri Floating Disc drains power/money
        // while hovering over a building -- give it a long
        // drain window instead of hit-and-run.
        let sortie_limit = if ECON_STEAL_ON && ld(&SIDE) == 2 {
            2700
        } else if fast_air {
            900
        } else {
            2700
        };
        if frame - ld(&AIR_SINCE) >= sortie_limit
            || decision::air_should_return(ammo, hp_loss, target_alive)
        {
            let _ = send_order(me(), &Order::move_to(&wing[..len], yard_cell));
            st(&AIR_SINCE, 0);
            st(&AIR_UNTIL, frame + decision::AIR_COOLDOWN);
            Line::new()
                .text("ironmarshal: air return wing ")
                .num(len as i64)
                .text(" hp_loss ")
                .num(hp_loss)
                .log();
        }
        return;
    }
    // Probe counters: which gate actually blocks the strike.
    let ammo_now: i64 = wing[..len]
        .iter()
        .map(|u| get(*u, Prop::Ammo).unwrap_or(0))
        .sum();
    if ammo_now > ld(&AIR_AMMO_MAX) {
        st(&AIR_AMMO_MAX, ammo_now);
    }
    if (len as i64) < 2 {
        st(&AIR_BLOCK_WING, ld(&AIR_BLOCK_WING) + 1);
        return;
    }
    // Air targets a refinery cell (static), so intel twice the
    // harass validity still points at a real building. Stale
    // intel falls back to the current wave target: striking the
    // same base the ground front pins is the combined-arms
    // timing, and it keeps the launch from waiting on a fresh
    // harvester sighting that may not come inside the window.
    let intel_ok =
        ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2;
    let wave_ok = ld(&WAVE_TARGET_CELL) != 0 && frame - ld(&WAVE_FRAME) <= 2700;
    if !intel_ok && !wave_ok {
        st(&AIR_BLOCK_INTEL, ld(&AIR_BLOCK_INTEL) + 1);
        return;
    }
    if current == Mode::Defend
        || frame < ld(&AIR_UNTIL)
        || ld(&AIR_COUNT) >= decision::AIR_MAX_PER_MATCH
        // Slow air (Kirov) only as a simultaneous line while the
        // ground front pins the enemy AA -- alone it is a donation.
        || (!fast_air
            && frame - ld(&WAVE_FRAME) > 2700
            && ld(&DUAL_START) <= 0
            && ld(&HARASS_START) <= 0)
    {
        st(&AIR_BLOCK_OTHER, ld(&AIR_BLOCK_OTHER) + 1);
        return;
    }
    if !front_slot_open(frame, army_size()) {
        st(&AIR_BLOCK_FRONT, ld(&AIR_BLOCK_FRONT) + 1);
        return;
    }
    // Only launch with ammo aboard (reloaded at the airfield).
    let ammo = ammo_now;
    if fast_air && ammo <= 0 {
        st(&AIR_BLOCK_AMMO, ld(&AIR_BLOCK_AMMO) + 1);
        return;
    }
    let wing_cost = len as i64 * 1200;
    let target_value = ld(&INTEL_HARVESTERS).max(1) * 1400 + 1000;
    if !decision::air_eligible(
        len as i64,
        (frame - ld(&INTEL_FRAME)).min(decision::INTEL_VALID_FRAMES),
        target_value,
        wing_cost,
        10,
    ) {
        return;
    }
    let target = if intel_ok {
        Cell(ld(&INTEL_CELL))
    } else {
        Cell(ld(&WAVE_TARGET_CELL))
    };
    if send_order(me(), &Order::attack_move(&wing[..len], target))
        .is_ok()
    {
        st(&AIR_SINCE, frame);
        st(&AIR_COUNT, ld(&AIR_COUNT) + 1);
        if ECON_STEAL_ON && ld(&SIDE) == 2 {
            st(&S6_DISC_DRAIN, ld(&S6_DISC_DRAIN) + 1);
        }
        st(&AIR_TARGET, 0);
        st(
            &AIR_START_HP,
            wing[..len]
                .iter()
                .map(|u| get(*u, Prop::HealthPercent).unwrap_or(100))
                .sum(),
        );
        Line::new()
            .text("ironmarshal: air strike count ")
            .num(ld(&AIR_COUNT))
            .text(" wing ")
            .num(len as i64)
            .text(" sector ")
            .num(decision::sector_of(
                i64::from(target.x()) - i64::from(yard_cell.x()),
                i64::from(target.y()) - i64::from(yard_cell.y()),
                ld(&MF_SECTORS),
            ))
            .text(" fronts ")
            .num(active_fronts(frame))
            .log();
    }
}

/// Crisis destination: seen ore 35+ cells from the yard and 45+
/// from the enemy peak, scored by peak distance first (safety),
/// then yard distance (head start), capped so the MCV does not
/// cross the whole map. The old nearest-ore pick landed 20 cells
/// out, still inside the Kirov group's next leg.
pub(crate) fn isqrt(value: i64) -> i64 {
    let mut root = 0i64;
    while (root + 1) * (root + 1) <= value {
        root += 1;
    }
    root
}

pub(crate) fn scout_target(army: &[Techno], own: Cell, frame: i64) -> Option<Cell> {
    let current = ld(&SCOUT_TARGET);
    if current != 0 {
        let cell = Cell(current);
        let reached = army.iter().any(|&unit| {
            get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|at| distance2(at, cell) <= ARRIVED * ARRIVED)
        });
        if !reached && frame - ld(&SCOUT_SINCE) < SCOUT_TIMEOUT {
            return Some(cell);
        }
    }
    let next = next_start(own)?;
    st(&SCOUT_TARGET, next.0);
    st(&SCOUT_SINCE, frame);
    Some(next)
}

/// Start positions are public map knowledge (waypoints 0..7).
pub(crate) fn next_start(own: Cell) -> Option<Cell> {
    for _ in 0..8 {
        let n = ld(&SCOUT) % 8;
        st(&SCOUT, n + 1);
        let Ok(cell) = get(Waypoint::number(n as u32), Prop::Cell).map(Cell) else {
            continue;
        };
        if distance2(cell, own) > 20 * 20 {
            return Some(cell);
        }
    }
    None
}

// ------------------------------------------------------- Playbook (M5e-3)

pub(crate) fn hero_unit() -> Techno {
    let mut units = [Techno(NO_HANDLE); 4];
    let len = collect(HERO, &mut units, 0);
    if len > 0 { units[0] } else { Techno(NO_HANDLE) }
}

pub(crate) fn is_hero_squad(unit: Techno) -> bool {
    in_squad(&ESCORT, unit) || ld(&LURE_UNIT) == unit.0 && unit.0 != 0
}

/// Type range/speed reads (adapter values; 0 = unreadable).
pub(crate) fn type_range(unit: Techno) -> i64 {
    let ty = get(unit, Prop::Type).unwrap_or(0);
    if ty <= 0 {
        return 0;
    }
    let direct = get(Techno(ty), Prop::Range).unwrap_or(0);
    if direct > 0 {
        return direct;
    }
    let weapon = get(unit, Prop::PrimaryWeapon).unwrap_or(0);
    if weapon > 0 {
        return get(Techno(weapon), Prop::Range).unwrap_or(0);
    }
    0
}

pub(crate) fn type_speed(unit: Techno) -> i64 {
    let ty = get(unit, Prop::Type).unwrap_or(0);
    if ty <= 0 {
        return 0;
    }
    get(Techno(ty), Prop::Speed).unwrap_or(0)
}

/// M5e-3 hero squad: hero never joins the deathball; escort (<=15%
/// of army) follows, HP<40% or escort wiped means immediate retreat.
/// Sortie only at a visible building worth at least the hero cost.
/// Skill orders (C4/mind-control) have no dedicated SDK order here;
/// attack-move/attack is the skill trigger the engine applies.
pub(crate) fn hero(yard_cell: Cell, frame: i64, current: Mode) {
    let hero = hero_unit();
    if hero.is_none() {
        if ld(&HERO_SEEN) != 0 {
            st(&HERO_SEEN, 0);
            for h in ESCORT.iter() {
                st(h, 0);
            }
            st(&HERO_SINCE, 0);
            Line::new().text("ironmarshal: hero lost").log();
        }
        return;
    }
    if ld(&HERO_SEEN) == 0 {
        st(&HERO_SEEN, 1);
        Line::new()
            .text("ironmarshal: hero fielded hp ")
            .num(get(hero, Prop::HealthPercent).unwrap_or(0))
            .log();
    }
    let hp = get(hero, Prop::HealthPercent).unwrap_or(100);
    let escort_alive = squad_alive(&ESCORT);
    if ld(&HERO_SINCE) > 0 && decision::hero_should_retreat(hp, escort_alive) {
        let mut squad = [Techno(NO_HANDLE); 7];
        squad[0] = hero;
        let mut n = 1usize;
        for h in ESCORT.iter() {
            if ld(h) != 0 {
                squad[n] = Techno(ld(h));
                n += 1;
                st(h, 0);
            }
        }
        let _ = send_order(me(), &Order::move_to(&squad[..n], yard_cell));
        st(&HERO_SINCE, 0);
        st(&HERO_UNTIL, frame + decision::HERO_COOLDOWN);
        st(&HERO_RETREATS, ld(&HERO_RETREATS) + 1);
        Line::new()
            .text("ironmarshal: hero retreat hp ")
            .num(hp)
            .text(" retreats ")
            .num(ld(&HERO_RETREATS))
            .log();
        return;
    }
    if ld(&HERO_SINCE) > 0 {
        if frame - ld(&HERO_SINCE) >= 2700 {
            st(&HERO_SINCE, 0);
            st(&HERO_UNTIL, frame + decision::HERO_COOLDOWN);
            for h in ESCORT.iter() {
                st(h, 0);
            }
        }
        return;
    }
    if current == Mode::Defend
        || frame < ld(&HERO_UNTIL)
        || ld(&HERO_SORTIES) >= decision::HERO_MAX_SORTIES
        || hp < decision::HERO_RETREAT_HP
    {
        return;
    }
    let Some((building, cell)) = visible_enemy_building(yard_cell) else {
        return;
    };
    let hero_cost = get(Techno(get(hero, Prop::Type).unwrap_or(0)), Prop::Cost).unwrap_or(1500);
    let target_value = get(Techno(get(building, Prop::Type).unwrap_or(0)), Prop::Cost)
        .unwrap_or(0)
        .max(1000);
    let army = army_size();
    let escort_n = (army * decision::HERO_ESCORT_PERCENT / 100).clamp(2, 6);
    let occupied = harass_alive() + squad_alive(&AMBUSH);
    let escort_power = decision::unit_power(900, 100, 100) * escort_n;
    if !decision::hero_eligible(
        army,
        escort_n,
        occupied,
        hp,
        hero_cost,
        escort_power,
        target_value,
    ) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect(VEHICLE, &mut units, 0);
    let mut squad = [Techno(NO_HANDLE); 7];
    squad[0] = hero;
    let mut n = 1usize;
    for &unit in &units[..len] {
        if n > escort_n as usize {
            break;
        }
        if !in_squad(&HARASS, unit) && !in_squad(&AMBUSH, unit) && !in_squad(&DUAL, unit) {
            squad[n] = unit;
            n += 1;
        }
    }
    if (n as i64) < escort_n + 1 {
        return;
    }
    if send_order(me(), &Order::attack_move(&squad[..n], cell)).is_ok() {
        for (i, h) in ESCORT.iter().enumerate() {
            st(h, if i + 1 < n { squad[i + 1].0 } else { 0 });
        }
        st(&HERO_SINCE, frame);
        st(&HERO_SORTIES, ld(&HERO_SORTIES) + 1);
        Line::new()
            .text("ironmarshal: hero sortie count ")
            .num(ld(&HERO_SORTIES))
            .text(" escort ")
            .num(escort_n)
            .text(" target_value ")
            .num(target_value)
            .log();
    }
}

/// M5e-3 limited kite: defend-period only, long-range fast units
/// (advanced/anti-air vehicles) step back toward the yard while the
/// enemy closes, re-evaluated every 450 frames. Never in the wave.
pub(crate) fn kite(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&KITE_SINCE) > 0 {
        let unit = Techno(ld(&KITE_UNIT));
        let hp = get(unit, Prop::HealthPercent).unwrap_or(0);
        let hp_loss = (ld(&KITE_START_HP) - hp).max(0);
        let dist = get(unit, Prop::Cell)
            .map(Cell)
            .map(|c| isqrt(distance2(c, yard_cell)))
            .unwrap_or(0);
        if hp <= 0
            || frame - ld(&KITE_SINCE) >= decision::KITE_EVAL_FRAMES
            || decision::kite_should_stop(dist, type_range(unit).max(6), hp_loss)
        {
            st(&KITE_SINCE, 0);
            st(&KITE_UNIT, 0);
            st(&KITE_UNTIL, frame + 900);
            st(&KITE_EXITS, ld(&KITE_EXITS) + 1);
            Line::new()
                .text("ironmarshal: kite exit hp_loss ")
                .num(hp_loss)
                .text(" exits ")
                .num(ld(&KITE_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&KITE_UNTIL)
        || ld(&KITE_COUNT) >= decision::KITE_MAX_PER_MATCH
        || ld(&ENEMY_PEAK_CELL) == 0
    {
        return;
    }
    // Nearest visible enemy combat unit to the yard (range/speed ref).
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut enemy = Techno(NO_HANDLE);
    let mut enemy_d2 = i64::MAX;
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let cat = get(unit, Prop::Category).unwrap_or(-1);
            if cat != Category::Vehicle as i64 && cat != Category::Infantry as i64 {
                continue;
            }
            if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 < enemy_d2 {
                    enemy_d2 = d2;
                    enemy = unit;
                }
            }
        }
    }
    if enemy.is_none() || enemy_d2 > 20 * 20 {
        return;
    }
    let (er, es) = (type_range(enemy), type_speed(enemy));
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect(VEHICLE2, &mut units, 0);
    let len = collect(ANTI_AIR, &mut units, len);
    let adv_len = len;
    let len = collect(VEHICLE, &mut units, len);
    for (idx, &unit) in units[..len].iter().enumerate() {
        if in_squad(&AMBUSH, unit) || is_hero_squad(unit) || is_retreating(unit, frame) {
            continue;
        }
        let (or, os) = (type_range(unit), type_speed(unit));
        if ld(&KITE_PROBED) == 0 {
            st(&KITE_PROBED, 1);
            Line::new()
                .text("ironmarshal: kite probe own_range ")
                .num(or)
                .text(" enemy_range ")
                .num(er)
                .text(" own_speed ")
                .num(os)
                .text(" enemy_speed ")
                .num(es)
                .log();
        }
        // Fallback table when type reads are unavailable: advanced /
        // anti-air vehicles outrange main armor by >=2 cells.
        let (or, er, os, es) = if or == 0 || er == 0 || os == 0 || es == 0 {
            if idx < adv_len {
                (8, 5, 7, 6)
            } else {
                continue;
            }
        } else {
            (or, er, os, es)
        };
        if !decision::kite_eligible(or, er, os, es) {
            continue;
        }
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        if hp < 50 {
            continue;
        }
        // Step back: halfway to the yard, keep shooting on the way
        // via attack-move so the unit does not just flee.
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let back = Cell::at(
            ((i64::from(cell.x()) + i64::from(yard_cell.x())) / 2).clamp(1, 250) as u16,
            ((i64::from(cell.y()) + i64::from(yard_cell.y())) / 2).clamp(1, 250) as u16,
        );
        if send_order(me(), &Order::attack_move(&[unit], back)).is_ok() {
            st(&KITE_UNIT, unit.0);
            st(&KITE_SINCE, frame);
            st(&KITE_START_HP, hp);
            st(&KITE_COUNT, ld(&KITE_COUNT) + 1);
            Line::new()
                .text("ironmarshal: kite start count ")
                .num(ld(&KITE_COUNT))
                .text(" own_range ")
                .num(or)
                .text(" enemy_range ")
                .num(er)
                .log();
        }
        return;
    }
}

/// M5e-3 defensive lure: a wounded-but-mobile vehicle feigns retreat
/// into the defense pocket (merged with M5c break-off, wider HP
/// band); success when the chaser enters defense radius.
pub(crate) fn lure(yard_cell: Cell, frame: i64, current: Mode) {
    if ld(&LURE_UNIT) != 0 {
        let unit = Techno(ld(&LURE_UNIT));
        let hp = get(unit, Prop::HealthPercent).unwrap_or(0);
        let enemy_in_pocket = ld(&ENEMY_POWER_NEAR) > 0
            && ld(&ENEMY_PEAK_CELL) != 0
            && distance2(Cell(ld(&ENEMY_PEAK_CELL)), yard_cell) <= 225;
        if hp <= 0 || decision::lure_should_exit(frame - ld(&LURE_SINCE), hp, enemy_in_pocket) {
            if enemy_in_pocket && hp > 0 {
                st(&LURE_SUCCESS, ld(&LURE_SUCCESS) + 1);
            }
            st(&LURE_UNIT, 0);
            st(&LURE_UNTIL, frame + decision::LURE_COOLDOWN);
            st(&LURE_EXITS, ld(&LURE_EXITS) + 1);
            Line::new()
                .text("ironmarshal: lure exit success ")
                .num(ld(&LURE_SUCCESS))
                .text(" exits ")
                .num(ld(&LURE_EXITS))
                .log();
        }
        return;
    }
    if current != Mode::Defend
        || frame < ld(&LURE_UNTIL)
        || ld(&LURE_COUNT) >= decision::LURE_MAX_PER_MATCH
        || count_standing(DEFENSE) < decision::LURE_MIN_DEFENSES
    {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect(VEHICLE, &mut units, 0);
    let len = collect(VEHICLE2, &mut units, len);
    for &unit in &units[..len] {
        if in_squad(&AMBUSH, unit) || is_hero_squad(unit) || is_retreating(unit, frame) {
            continue;
        }
        let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
        let far = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) > 100);
        let enemy_near = get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0;
        let bait_speed = type_speed(unit);
        // Enemy speed reference: nominal main armor; fallback keeps
        // the gate meaningful when type reads are unavailable.
        let enemy_speed = if bait_speed == 0 { 0 } else { bait_speed - 1 };
        let (bait_speed, enemy_speed) = if bait_speed == 0 {
            (7, 6)
        } else {
            (bait_speed, enemy_speed)
        };
        if !far
            || !decision::lure_eligible(
                count_standing(DEFENSE),
                hp,
                bait_speed,
                enemy_speed,
                enemy_near,
            )
        {
            continue;
        }
        if send_order(me(), &Order::move_to(&[unit], yard_cell)).is_ok() {
            mark_retreating(unit, frame);
            st(&LURE_UNIT, unit.0);
            st(&LURE_SINCE, frame);
            st(&LURE_COUNT, ld(&LURE_COUNT) + 1);
            Line::new()
                .text("ironmarshal: lure start count ")
                .num(ld(&LURE_COUNT))
                .text(" bait_hp ")
                .num(hp)
                .log();
        }
        return;
    }
}

/// Stage-5 GI/GGI deploy (Allied only): deployed GI/GGI is the
/// anti-armor/AA answer, but the bot never toggled it (Logan
/// playtest). Deploy only in Defend near the yard (a deployed
/// unit in a wave is a slow target); undeploy when the mode
/// leaves Defend so the wave can move. Toggle state is read
/// from Prop::Deployed, never assumed. Cadence 300f.
pub(crate) fn gi_deploy(yard_cell: Cell, frame: i64, current: Mode) {
    if !GI_DEPLOY_ON || ld(&SIDE) != 1 || frame % 300 >= 45 {
        return;
    }
    if frame - ld(&S5_GI_FRAME) < 900 {
        return;
    }
    // GGI only: E1 deploy churn froze the defend infantry.
    let mut inf = [Techno(NO_HANDLE); 64];
    let len = collect(INFANTRY2, &mut inf, 0);
    if len == 0 {
        return;
    }
    let mut deployed = 0i64;
    let mut toggle = [Techno(NO_HANDLE); 64];
    let mut tlen = 0usize;
    for &unit in &inf[..len] {
        let is_dep = get(unit, Prop::Deployed).unwrap_or(0) != 0;
        if is_dep {
            deployed += 1;
        }
        let near = get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|cell| distance2(cell, yard_cell) <= 20 * 20);
        let want = matches!(current, Mode::Defend) && near && ld(&THREAT_NEAR) > 0;
        if want != is_dep && (want || is_dep) {
            toggle[tlen] = unit;
            tlen += 1;
        }
    }
    if deployed > ld(&S5_GI_DEPLOYED_MAX) {
        st(&S5_GI_DEPLOYED_MAX, deployed);
    }
    if tlen > 0
        && send_order(me(), &Order::toggle_infantry_deploy(&toggle[..tlen]))
            .is_ok()
    {
        st(&S5_GI_FRAME, frame);
        if matches!(current, Mode::Defend) {
            st(&S5_GI_DEPLOY, ld(&S5_GI_DEPLOY) + tlen as i64);
        } else {
            st(&S5_GI_UNDEPLOY, ld(&S5_GI_UNDEPLOY) + tlen as i64);
        }
    }
}

/// Stage-5 support standoff: V3/Mirage/Magnetron must not
/// face-tank (Logan playtest: missile vehicles point-blank).
/// A support unit with enemies nearby steps back toward the
/// yard along its own axis; attack-move re-acquires at range.
/// Cadence 300f, one order per unit, no wave split.
pub(crate) fn support_standoff(yard_cell: Cell, frame: i64) {
    if !SUPPORT_STANDOFF_ON || frame % 300 >= 45 {
        return;
    }
    let mut sup = [Techno(NO_HANDLE); 32];
    let len = collect(SUPPORT, &mut sup, 0);
    if len > 0 && len as i64 > ld(&S5_SUPPORT_SEEN) {
        st(&S5_SUPPORT_SEEN, len as i64);
    }
    for &unit in &sup[..len] {
        if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) == 0 {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        // Step 6 cells toward the yard (integer direction).
        let dx = i64::from(yard_cell.x()) - i64::from(cell.x());
        let dy = i64::from(yard_cell.y()) - i64::from(cell.y());
        let adx = dx.abs().max(1);
        let ady = dy.abs().max(1);
        let nx = (i64::from(cell.x()) + dx * 6 / adx.max(ady)).clamp(0, 511) as u16;
        let ny = (i64::from(cell.y()) + dy * 6 / adx.max(ady)).clamp(0, 511) as u16;
        if send_order(me(), &Order::move_to(&[unit], Cell::at(nx, ny)))
            .is_ok()
        {
            st(&S5_STANDOFF, ld(&S5_STANDOFF) + 1);
        }
    }
}
