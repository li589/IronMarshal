//! Active navy: shipyard construction, fleet production and shore sorties.
//!
//! The shipyard is only queued on maps with open water near the yard (the
//! same open-water proof used by placement), late enough that it never
//! starves the opening economy. Naval production runs on the separate Naval
//! factory queue and keeps a small fleet; hurt ships break off to the yard
//! while the healthy remainder attacks a visible building or fresh intel.

use crate::*;

/// Shipyard gate: after radar, three refineries, a war factory and a real
/// land army; open water must be seen near the yard.
pub(crate) fn kd_navy_build(house: House, yard_cell: Cell, frame: i64) -> bool {
    if !KD_NAVY_ON
        || ty(SHIPYARD).is_none()
        || count_standing(RADAR) == 0
        || count_standing(SHIPYARD) > 0
        || count_standing(REFINERY) < 3
        || count_standing(WAR_FACTORY) == 0
        || frame < 28500
        || frame - ld(&NAVY_BUILD_AT) < 1800
        || ld(&THREAT_NEAR) >= 4
        || army_size() < 12
        || get(house, Prop::Factory_Building_Queued).unwrap_or(0) != 0
        || get(house, Prop::Factory_Building_Type).unwrap_or(0) != 0
    {
        return false;
    }
    if frame - ld(&WATER_CHECK_FRAME) >= 1800 {
        st(&WATER_CHECK_FRAME, frame);
        let mut find = Find::cells()
            .near(yard_cell, 28 * 256)
            .seen_by(me())
            .where_prop(Prop::Passable_Float, Op::Eq, 1);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let (mut water, mut far) = (0i64, 0i64);
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                water += 1;
                if distance2(Cell(raw), yard_cell) > 400 {
                    far += 1;
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if water < 24 || far < 8 {
            st(&SHIPYARD_WATER_REJECTS, ld(&SHIPYARD_WATER_REJECTS) + 1);
        }
        st(&WATER_NEAR, if water >= 24 && far >= 8 { water } else { 0 });
    }
    if ld(&WATER_NEAR) >= 8 {
        st(&NAVY_BUILD_AT, frame);
        if send_order(house, &Order::queue_production(ty(SHIPYARD))).is_ok() {
            Line::new()
                .text("ironmarshal: shipyard queued water ")
                .num(ld(&WATER_NEAR))
                .log();
            return true;
        }
    }
    false
}

/// Naval factory queue: take ready ships and keep a small screen + capital
/// pair while the land army and economy are established.
pub(crate) fn kd_navy_train(house: House, frame: i64) {
    if !KD_NAVY_ON || ty(NAVAL).is_none() {
        return;
    }
    if get(house, Prop::Factory_Naval_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_NAVAL));
    }
    if count_standing(SHIPYARD) == 0
        || frame < 30000
        || count_standing(REFINERY) < 3
        || count_standing(WAR_FACTORY) == 0
        || army_size() < 12
    {
        return;
    }
    if frame - ld(&KD_NAVY_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }
    let q = get(house, Prop::Factory_Naval_Queued).unwrap_or(0);
    let t = get(house, Prop::Factory_Naval_Type).unwrap_or(0);
    if q != 0 || t != 0 {
        return;
    }
    let naval = count_standing(NAVAL);
    let same_type = ty(NAVAL2).0 == ty(NAVAL).0;
    let capital = if same_type { 0 } else { count_standing(NAVAL2) };
    if naval + capital >= decision::NAVAL_FLEET_CAP {
        return;
    }
    let slot = if decision::naval_capital_wanted(naval, capital, same_type) {
        NAVAL2
    } else {
        NAVAL
    };
    let ct = ty(slot);
    if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
        st(&KD_NAVY_AT, frame);
        st(&NAVAL_QUEUED, ld(&NAVAL_QUEUED) + 1);
        if slot == NAVAL2 {
            st(&S5_NAVAL_CAPITAL, ld(&S5_NAVAL_CAPITAL) + 1);
        }
    }
}

/// Fleet sortie: hurt ships return to the shipyard, the healthy remainder
/// attack-moves the best visible building or fresh intel cell.
pub(crate) fn kd_naval_sortie(yard_cell: Cell, frame: i64) {
    if !KD_NAVY_ON || frame - ld(&NAVAL_SORTIE_FRAME) < 2700 {
        return;
    }
    let mut ships = [Techno(NO_HANDLE); 16];
    let mut len = collect(NAVAL, &mut ships, 0);
    let same_type = ty(NAVAL2).0 == ty(NAVAL).0;
    if !same_type {
        len = collect(NAVAL2, &mut ships, len);
    }
    if len < 3 {
        return;
    }
    let mut healthy = [Techno(NO_HANDLE); 16];
    let mut hn = 0usize;
    let mut hurt = [Techno(NO_HANDLE); 16];
    let mut hurt_n = 0usize;
    for &ship in &ships[..len] {
        if get(ship, Prop::HealthPercent).unwrap_or(100) < 30 {
            if hurt_n < hurt.len() {
                hurt[hurt_n] = ship;
                hurt_n += 1;
            }
        } else if hn < healthy.len() {
            healthy[hn] = ship;
            hn += 1;
        }
    }
    if hurt_n > 0 {
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(SHIPYARD, &mut yards, 0);
        if ylen > 0 {
            if let Ok(ycell) = get(yards[0], Prop::Cell).map(Cell) {
                if send_order(me(), &Order::move_to(&hurt[..hurt_n], ycell)).is_ok() {
                    st(&S5_NAVAL_RETREAT, ld(&S5_NAVAL_RETREAT) + hurt_n as i64);
                }
            }
        }
    }
    if hn == 0 {
        return;
    }
    let target = if let Some((_, cell)) = crate::world_model::targets::kd_pick_enemy_building(yard_cell) {
        cell
    } else if ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) <= 18000 {
        Cell(ld(&INTEL_CELL))
    } else if ld(&KD_LAST_ENEMY_BLD) != 0 && frame - ld(&KD_LAST_ENEMY_AT) <= 9000 {
        Cell(ld(&KD_LAST_ENEMY_BLD))
    } else if ld(&ENEMY_PEAK_CELL) != 0 && frame - ld(&ENEMY_PEAK_FRAME) <= 18000 {
        Cell(ld(&ENEMY_PEAK_CELL))
    } else if ld(&WAVE_TARGET_CELL) != 0 && frame - ld(&WAVE_FRAME) < 2700 {
        Cell(ld(&WAVE_TARGET_CELL))
    } else {
        return;
    };
    let mut ready = [Techno(NO_HANDLE); 16];
    let mut rn = 0usize;
    for &ship in &healthy[..hn] {
        if lease_can_claim(ship, OrderOwner::Strike, frame) {
            ready[rn] = ship;
            rn += 1;
        }
    }
    if rn == 0 {
        return;
    }
    if send_order(me(), &Order::attack_move(&ready[..rn], target)).is_ok() {
        lease_claim(&ready[..rn], OrderOwner::Strike, frame, 600);
        st(&NAVAL_SORTIE_FRAME, frame);
        st(&NAVAL_SORTIES, ld(&NAVAL_SORTIES) + 1);
        let ship_cell = get(ready[0], Prop::Cell).map(Cell).unwrap_or(Cell(0));
        Line::new()
            .text("ironmarshal: naval sortie ships ")
            .num(rn as i64)
            .text(" count ")
            .num(ld(&NAVAL_SORTIES))
            .text(" from ")
            .num(i64::from(ship_cell.x()))
            .text(",")
            .num(i64::from(ship_cell.y()))
            .text(" to ")
            .num(i64::from(target.x()))
            .text(",")
            .num(i64::from(target.y()))
            .log();
    }
}
