//! Kirov Doctrine ("基洛夫学说"): clean strategy distilled from the measured
//! winning recipe of the built-in VERA AI (which beats Brutal Original AI
//! in ~32.7k ticks with 0 buildings lost, 4v4 in ~32.1k ticks).
//!
//! Recipe measured via `--ai-report-dir` on VERA AI vs Brutal:
//! - Engineers capture neutral tech oil wells early (`CAOILD` x3-4) and
//!   scout dogs (DOG x12) reveal the map -> steady passive oil income
//!   plus 12 harvesters across 4-6 refineries (credits pile into 5 figures,
//!   never starved at 0-20).
//! - Build order reaches radar + LAB to unlock Kirov (`ZEP`, `AIRCRAFT`
//!   slot), then mass-produces Kirovs with multiple war factories.
//! - Kirovs fly over static tower walls (prism/tesla + bunkers that stop
//!   ground waves) and demolish enemy YARD -> war factory -> refinery ->
//!   power -> remaining structures.
//!
//! Engineering notes for this engine:
//! - `queue_production` executes asynchronously (input delay ~15 ticks),
//!   so naive polling of `Factory.Vehicle.Queued` re-submits and floods
//!   the queue to 30. All war-factory production uses strict single-item
//!   JIT (only order when queue is observed completely empty and >=120f
//!   since the last order).
//! - Airship `ZEP` routes to the land Vehicle factory queue; we pull both
//!   `take_product(KIND_VEHICLE)` and `take_product(KIND_AIRCRAFT)` when
//!   ready so nothing sits ready on the factory.
//! - Fair play: `bot_audit` all zero; enemy reads via `Visible` only.

use crate::*;

pub(crate) static KD_BQUEUE_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_LAST_SLOT: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_LAST_SLOT_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SKIP_UNTIL: [AtomicI64; SLOTS] = [const { AtomicI64::new(0) }; SLOTS];
pub(crate) static KD_BREADY_SINCE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_DREADY_SINCE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_VQ_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_INF_Q_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_ENG_Q_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_OIL_SCAN_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_HOME_ORDER_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SW_ARMY_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_LAST_ENEMY_BLD: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SCOUT_IDX: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_ZEP_OR_DER: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RAIDS: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_AQ_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_GROUND_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_BAR_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_NAPSIS_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_YARD_POS: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_DEPLOY_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_DEPLOY_TRIES: AtomicI64 = AtomicI64::new(0);

fn kd_is_oil(bt: i64) -> bool {
    let oil_t = ld(&TECH_TYPES[0]);
    oil_t != 0 && bt == oil_t
}

fn kd_napsis_ty() -> TypeRef {
    TypeRef::techno_type("NAPSIS").unwrap_or(TypeRef(0))
}

fn kd_has_napsis() -> bool {
    let t = kd_napsis_ty();
    !t.is_none() && !owned(me(), t).is_none()
}

/// Non-Soviet barracks JIT: take ready infantry out (critical so finished
/// engineers/dogs never wedge the queue), and submit at most one unit
/// when Infantry queue is observed empty and >=120f since last order.
fn kd_barracks_other(frame: i64) {
    if get(me(), Prop::Factory_Infantry_Ready).unwrap_or(0) != 0 {
        let _ = me().order(&Order::take_product(KIND_INFANTRY));
    }
    if count_standing(BARRACKS) == 0 { return; }
    let house = me();
    let q = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    let t = get(house, Prop::Factory_Infantry_Type).unwrap_or(0);
    if q != 0 || t != 0 || frame - ld(&KD_BAR_AT) < 120 { return; }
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
        if !ct.is_none() && house.order(&Order::queue_production(ct)).is_ok() {
            st(&KD_BAR_AT, frame);
        }
    }
}

/// Oil-claim dispatch only (production handled by kd_barracks_other).
fn kd_oil_claims_only(yard_cell: Cell, frame: i64) {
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
            let _ = house.order(&Order::capture_building(&[eng], oil_objs[i]));
        }
    }
    let _ = yard_cell;
}

fn kd_oil_raids(yard_cell: Cell, frame: i64) {
    if frame - ld(&KD_OIL_SCAN_AT) < 300 {
        return;
    }
    st(&KD_OIL_SCAN_AT, frame);
    let house = me();

    // Top up engineers (target 3) through barracks, well clear of infantry queue.
    let eng_n = count_standing(ENGINEER);
    let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    if eng_n < 3
        && !ty(ENGINEER).is_none()
        && count_standing(BARRACKS) > 0
        && iq == 0
        && frame - ld(&KD_ENG_Q_AT) >= 600
    {
        if house.order(&Order::queue_production(ty(ENGINEER))).is_ok() {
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
            if house.order(&Order::capture_building(&[eng], oil_objs[i])).is_ok() {
                // Keep local loops from resending same well in same pass.
            }
        }
    }
    let _ = yard_cell;
}

fn kd_scout_dogs(yard_cell: Cell, frame: i64) {
    let house = me();
    let dog_ty = ty(SCOUT_UNIT);
    let dogs_n = count_standing(SCOUT_UNIT);
    let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
    // Keep ~6 scout dogs for map fog reveal (cheap, never touches heavy queue).
    if dogs_n < 6
        && !dog_ty.is_none()
        && count_standing(BARRACKS) > 0
        && iq == 0
        && frame - ld(&KD_INF_Q_AT) >= 900
    {
        if house.order(&Order::queue_production(dog_ty)).is_ok() {
            st(&KD_INF_Q_AT, frame);
        }
    }
    if frame % 300 >= 15 || dogs_n == 0 || dog_ty.is_none() {
        return;
    }
    let mut dogs = [Techno(NO_HANDLE); 12];
    let dn = collect(SCOUT_UNIT, &mut dogs, 0).min(12);
    let mut idx = ld(&KD_SCOUT_IDX);
    for &dog in &dogs[..dn] {
        let m = get(dog, Prop::Mission).unwrap_or(-1);
        // Reassign idle dogs or dogs sitting at home to public waypoints.
        let near_home = get(dog, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) <= 225);
        if (m == Mission::Guard as i64 || m == Mission::Stop as i64 || m == Mission::AreaGuard as i64 || near_home)
            && frame - ld(&KD_HOME_ORDER_AT) >= 0
        {
            // Pick a waypoint >20 cells from yard.
            for _ in 0..8 {
                let n = (idx.rem_euclid(8)) as u32;
                idx += 1;
                if let Ok(wp) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                    if distance2(wp, yard_cell) > 400 {
                        let _ = house.order(&Order::move_to(&[dog], wp));
                        break;
                    }
                }
            }
        }
    }
    st(&KD_SCOUT_IDX, idx);
}

/// Non-Soviet war-factory + vehicle-queue production (Allied & Yuri).
/// Keeps main ground armor and faction AA coming off the land queue,
/// avoids Yuri SMIN -> new refinery -> infinite SMIN loop, and leaves
/// category-1 air (if any) on the land queue while category-2 air runs
/// on the separate Aircraft queue in `kd_air_queue_other`.
fn kd_train_other(frame: i64) {
    let house = me();
    if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
        let _ = house.order(&Order::take_product(KIND_VEHICLE));
    }
    if count_standing(WAR_FACTORY) == 0 || ty(VEHICLE).is_none() {
        return;
    }
    let side = ld(&SIDE);
    let air_cat = if ty(AIRCRAFT).is_none() {
        2
    } else {
        get(ty(AIRCRAFT), Prop::Category).unwrap_or(2)
    };
    let vq = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
    let vt = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
    if vq != 0 || vt != 0 || frame - ld(&KD_VQ_AT) < 120 {
        return;
    }
    let refineries = count_standing(REFINERY);
    let cur_harv = count_standing(HARVESTER);
    let harv_need = if side == 2 {
        // Yuri SMIN unpacks into refinery: keep <=3 extra SMIN only if refs low.
        refineries < 3 && !ty(HARVESTER).is_none()
    } else {
        let want_h = (refineries * 3).min(10).max(3);
        cur_harv < want_h && !ty(HARVESTER).is_none()
    };
    let main_t = count_standing(VEHICLE);
    let target_tanks = if side == 1 { 8 } else { 5 };
    let cur_aa = if ty(ANTI_AIR).is_none() { 99 } else { count_standing(ANTI_AIR) };
    let lab_on = count_standing(LAB) > 0;
    let zep_n = if air_cat == 1 && !ty(AIRCRAFT).is_none() { count_standing(AIRCRAFT) } else { 0 };
    let v2_n = if ty(VEHICLE2).is_none() { 99 } else { count_standing(VEHICLE2) };

    let chosen = if harv_need {
        HARVESTER
    } else if main_t < target_tanks {
        VEHICLE
    } else if air_cat == 1 && zep_n < 22 && (side == 1 || lab_on) {
        // Yuri DISK requires YAWEAP + YATECH (lab), not radar.
        AIRCRAFT
    } else if side == 1 && lab_on && v2_n < 16 && !ty(VEHICLE2).is_none() {
        // Allied Prism tank SREF requires GAWEAP + GATECH.
        VEHICLE2
    } else if cur_aa < 2 && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else {
        VEHICLE
    };
    let ct = ty(chosen);
    if !ct.is_none() && house.order(&Order::queue_production(ct)).is_ok() {
        st(&KD_VQ_AT, frame);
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
        let _ = house.order(&Order::take_product(KIND_AIRCRAFT));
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
    let cap = if side == 1 { (radar_n * 4).min(4) } else { 16 };
    if count_standing(AIRCRAFT) >= cap {
        return;
    }
    let aq = get(house, Prop::Factory_Aircraft_Queued).unwrap_or(0);
    let at = get(house, Prop::Factory_Aircraft_Type).unwrap_or(0);
    if aq != 0 || at != 0 || frame - ld(&KD_AQ_AT) < 120 {
        return;
    }
    // Only queue once a decent ground armor core exists so air never steals
    // the early survival cash.
    if count_standing(VEHICLE) >= 8 {
        if house.order(&Order::queue_production(ty(AIRCRAFT))).is_ok() {
            st(&KD_AQ_AT, frame);
        }
    }
}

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
                    if me().order(&Order::attack(&ready_z[..iz], target_b)).is_ok() {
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
    let ground_delay = if side == 2 { 1200 } else { 2400 };
    if enough && frame - ld(&KD_GROUND_AT) >= ground_delay && ld(&THREAT_NEAR) < 8 {
        let tn_send = tn.min(24);
        let send = tn_send - (tn_send / 4).max(1);
        if let Some((target_b, _)) = kd_pick_enemy_building(yard_cell) {
            if me().order(&Order::attack(&tanks[..send], target_b)).is_ok() {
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

fn kd_build(yard_cell: Cell, frame: i64) {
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

    if get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0 {
        if ld(&KD_DREADY_SINCE) < 0 {
            st(&KD_DREADY_SINCE, frame);
        }
        let product = TypeRef(get(house, Prop::Factory_Defense_Type).unwrap_or(0));
        if frame - ld(&KD_DREADY_SINCE) > 1500 {
            let _ = house.order(&Order::cancel_production(product));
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
            let _ = house.order(&Order::cancel_production(product));
            st(&KD_BREADY_SINCE, -1);
        } else {
            place(product, yard_cell);
            return;
        }
    } else {
        st(&KD_BREADY_SINCE, -1);
    }

    let bq = get(house, Prop::Factory_Building_Queued).unwrap_or(0);
    let dq = get(house, Prop::Factory_Defense_Queued).unwrap_or(0);
    let bt = get(house, Prop::Factory_Building_Type).unwrap_or(0);
    let po = get(house, Prop::PowerOutput).unwrap_or(0);
    let pd = get(house, Prop::PowerDrain).unwrap_or(0);
    let low_power = get(house, Prop::LowPower).unwrap_or(0) != 0;
    let pow_n = count_standing(POWER);

    // Power closed loop: positive margin always first.
    if (low_power || po < pd + 30) && pow_n < 14 && !ty(POWER).is_none() {
        if bq > 0 {
            if bt != 0 && bt != ty(POWER).0 && frame - ld(&KD_BQUEUE_AT) >= 120 {
                let _ = house.order(&Order::cancel_production(TypeRef(bt)));
                st(&KD_BQUEUE_AT, frame);
            }
        } else if frame - ld(&KD_BQUEUE_AT) >= 240 {
            if house.order(&Order::queue_production(ty(POWER))).is_ok() {
                st(&KD_BQUEUE_AT, frame);
            }
        }
        return;
    }

    if bq != 0 || frame - ld(&KD_BQUEUE_AT) < 240 {
        return;
    }

    // Coherent build order reaching radar + lab early (Kirov prereqs), then
    // multiple war factories for Kirov speed and refineries for economy.
    // Soviet entry order kept byte-identical to KD1 winning recipe; Allied
    // and Yuri get faction defense-first orders.
    let radar_n = count_standing(RADAR);
    let side = ld(&SIDE);
    let order: [(usize, i64); 22] = if side == 1 {
        [
            (POWER, 1), (REFINERY, 1), (BARRACKS, 1), (WAR_FACTORY, 1), (POWER, 2), (RADAR, 1),
            (DEFENSE, 2), (LAB, 1), (REFINERY, 2), (WAR_FACTORY, 2), (DEPOT, 1), (RADAR, 4),
            (DEFENSE, 4), (POWER, 3), (WAR_FACTORY, 3), (REFINERY, 3), (WAR_FACTORY, 4),
            (REFINERY, 4), (POWER, 4), (WAR_FACTORY, 5), (POWER, 5), (REFINERY, 5),
        ]
    } else if side == 2 {
        // Slot 99 = NAPSIS psychic beacon: member of retail PrerequisiteRadar
        // group (unlike YAGRND) and buildable by YuriCountry, unlocking YATECH lab.
        [
            (POWER, 1), (REFINERY, 1), (BARRACKS, 1), (WAR_FACTORY, 1), (POWER, 2), (RADAR, 1),
            (99, 1), (LAB, 1), (WAR_FACTORY, 2), (POWER, 3), (REFINERY, 3), (WAR_FACTORY, 3),
            (REFINERY, 4), (WAR_FACTORY, 4), (POWER, 4), (WAR_FACTORY, 5), (POWER, 4),
            (POWER, 4), (POWER, 4), (POWER, 4), (POWER, 4), (POWER, 4),
        ]
    } else {
        [
            (POWER, 1), (REFINERY, 1), (BARRACKS, 1), (WAR_FACTORY, 1), (POWER, 2), (REFINERY, 2),
            (WAR_FACTORY, 2), (RADAR, 1), (POWER, 3), (DEFENSE, 2), (REFINERY, 3), (LAB, 1),
            (WAR_FACTORY, 3), (REFINERY, 4), (WAR_FACTORY, 4), (DEFENSE, 3), (REFINERY, 5),
            (WAR_FACTORY, 5), (WAR_FACTORY, 6), (REFINERY, 6), (POWER, 5), (WAR_FACTORY, 7),
        ]
    };
    for &(slot, target) in &order {
        if target == 0 {
            continue;
        }
        if slot == 99 {
            if side == 2 && !kd_has_napsis() && frame >= ld(&KD_NAPSIS_AT) {
                let nt = kd_napsis_ty();
                if !nt.is_none() {
                    st(&KD_NAPSIS_AT, frame + 900);
                    if house.order(&Order::queue_production(nt)).is_ok() {
                        st(&KD_BQUEUE_AT, frame);
                        return;
                    }
                }
            }
            continue;
        }
        if count_standing(slot) >= target {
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
            if house.order(&Order::queue_production(ty(slot))).is_ok() {
                st(&KD_BQUEUE_AT, frame);
                st(&KD_LAST_SLOT, slot as i64);
                st(&KD_LAST_SLOT_AT, frame);
            }
            return;
        }
        if house.order(&Order::queue_production(ty(slot))).is_ok() {
            st(&KD_BQUEUE_AT, frame);
            st(&KD_LAST_SLOT, slot as i64);
            st(&KD_LAST_SLOT_AT, frame);
            return;
        }
    }
}

fn kd_train(frame: i64) {
    if ld(&SIDE) != 0 {
        kd_train_other(frame);
        kd_air_queue_other(frame);
        return;
    }
    let house = me();
    // Pull ready products from BOTH vehicle and aircraft factories (ZEP
    // uses the land vehicle queue in stock rules).
    if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
        let _ = house.order(&Order::take_product(KIND_VEHICLE));
    }
    if get(house, Prop::Factory_Aircraft_Ready).unwrap_or(0) != 0 {
        let _ = house.order(&Order::take_product(KIND_AIRCRAFT));
    }
    if count_standing(WAR_FACTORY) == 0 || ty(VEHICLE).is_none() {
        return;
    }

    // Strict single-item JIT: never stack orders during input delay.
    let vq = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
    let vt = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
    if vq != 0 || vt != 0 || frame - ld(&KD_VQ_AT) < 120 {
        return;
    }

    let refineries = count_standing(REFINERY);
    let cur_harv = count_standing(HARVESTER);
    let want_harv = (refineries * 3).min(12).max(3);
    let kirov_unlocked = count_standing(LAB) > 0 && count_standing(RADAR) > 0 && !ty(AIRCRAFT).is_none();
    let zep_n = if kirov_unlocked { count_standing(AIRCRAFT) } else { 0 };
    let cur_aa = count_standing(ANTI_AIR);
    let main_t = count_standing(VEHICLE);

    let chosen = if refineries > 0 && cur_harv < want_harv && !ty(HARVESTER).is_none() {
        HARVESTER
    } else if kirov_unlocked && zep_n < 24 {
        // Kirov doctrine: once unlocked, war factories mass Kirovs.
        AIRCRAFT
    } else if main_t < 8 {
        // Small home defense armor until Kirovs are online.
        VEHICLE
    } else if cur_aa < 2 && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else {
        // All prerequisites met and army stocked: still build Kirovs if possible.
        if kirov_unlocked { AIRCRAFT } else { VEHICLE }
    };
    let ct = ty(chosen);
    if !ct.is_none() && house.order(&Order::queue_production(ct)).is_ok() {
        st(&KD_VQ_AT, frame);
        if chosen == ANTI_AIR {
            st(&QUEUED_AA, ld(&QUEUED_AA) + 1);
        } else if chosen == VEHICLE {
            st(&QUEUED_VEHICLES, ld(&QUEUED_VEHICLES) + 1);
        }
    }
}

fn kd_pick_enemy_building(from: Cell) -> Option<(Techno, Cell)> {
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<(Techno, Cell, i64)> = None;
    for _ in 0..3 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let b = Techno(raw);
            let Ok(cell) = get(b, Prop::Cell).map(Cell) else {
                continue;
            };
            let bt = get(b, Prop::Type).unwrap_or(0);
            let mut w = 4i64;
            for side in 0..SIDES.len() {
                for (slot, ws) in [
                    (YARD, 12i64),
                    (SUPER1, 11),
                    (SUPER2, 11),
                    (WAR_FACTORY, 10),
                    (REFINERY, 9),
                    (POWER, 8),
                    (RADAR, 6),
                    (BARRACKS, 5),
                    (LAB, 4),
                    (DEFENSE, 2),
                    (AA_DEFENSE, 2),
                ] {
                    if ld(&TYPES[side][slot]) != 0 && ld(&TYPES[side][slot]) == bt {
                        w = ws;
                    }
                }
            }
            let score = w * 100_000 - distance2(cell, from) * 8;
            if best.map_or(true, |(_, _, bs)| score > bs) {
                best = Some((b, cell, score));
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best.map(|(b, c, _)| (b, c))
}

fn kd_air_strikes(yard_cell: Cell, frame: i64) {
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
            if me().order(&Order::attack(&idle_z[..iz], target_b)).is_ok() {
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

fn kd_home_defense(yard_cell: Cell, frame: i64) {
    if frame % 45 >= 15 {
        return;
    }
    scan_enemy_composition(yard_cell);
    let threat = ld(&THREAT_NEAR);
    if threat < 4 {
        return;
    }
    if frame - ld(&KD_HOME_ORDER_AT) < 450 {
        return;
    }
    st(&KD_HOME_ORDER_AT, frame);
    // Ground defenders (armor + infantry, never Kirovs) rally to the yard.
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect(VEHICLE, &mut units, 0);
    n = collect(INFANTRY, &mut units, n);
    n = collect(INFANTRY2, &mut units, n);
    n = collect(ANTI_AIR, &mut units, n);
    if n > 0 {
        let _ = order_attack_move(&units[..n.min(80)], yard_cell);
    }
}

pub(crate) fn kirov_doc_tick(yard_cell: Cell) {
    let frame = i64::from(frame());
    if ld(&SIDE) != 0 {
        kd_barracks_other(frame);
        kd_oil_claims_only(yard_cell, frame);
    } else {
        kd_oil_raids(yard_cell, frame);
        kd_scout_dogs(yard_cell, frame);
    }
    kd_train(frame);
    kd_build(yard_cell, frame);
    kd_home_defense(yard_cell, frame);
    kd_air_strikes(yard_cell, frame);
}

/// Recovery when the construction yard is temporarily not on-map (packed
/// MCV or lost yard): handles MCV deploy or replacement MCV queueing
/// directly inside kirov_doc so control never falls into legacy zombie or
/// crisis-relocation branches (which abandon/sell base buildings).
fn kd_no_yard_recovery(frame: i64) {
    let house = me();
    let anchor = if ld(&KD_YARD_POS) != 0 {
        Cell(ld(&KD_YARD_POS))
    } else {
        // Use first standing structure's cell as defense anchor.
        let mut b: Option<Techno> = None;
        for s in [REFINERY, WAR_FACTORY, BARRACKS, POWER, RADAR] {
            let t = owned(house, ty(s));
            if !t.is_none() {
                b = Some(t);
                break;
            }
        }
        b.and_then(|t| get(t, Prop::Cell).map(Cell).ok()).unwrap_or(Cell::at(100, 100))
    };

    // Pull any ready factory product so queues keep flowing.
    if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
        let _ = house.order(&Order::take_product(KIND_VEHICLE));
    }
    if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0 {
        let bt = TypeRef(get(house, Prop::Factory_Building_Type).unwrap_or(0));
        place(bt, anchor);
    }

    // Try to queue the support depot needed for MCV production if war stands.
    if count_standing(WAR_FACTORY) > 0 && count_standing(DEPOT) == 0
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
        && frame - ld(&KD_BQUEUE_AT) >= 300 && !ty(DEPOT).is_none()
    {
        if house.order(&Order::queue_production(ty(DEPOT))).is_ok() {
            st(&KD_BQUEUE_AT, frame);
        }
    }

    // MCV on map: reuse mature original deploy() (handles footprint scatter
    // and adjacent moves). No MCV: JIT replacement MCV plus ongoing tank and
    // infantry defense production so factories never sit idle.
    let mcv = owned(house, ty(MCV));
    if !mcv.is_none() {
        deploy();
    }
    if count_standing(WAR_FACTORY) > 0 {
        let vq = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
        let vt = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
        if vq == 0 && vt == 0 && frame - ld(&KD_VQ_AT) >= 120 && !ty(VEHICLE).is_none() {
            // Queue MCV first if none on map and cooldown since last MCV attempt >= 2700f,
            // otherwise build main tanks to fight and rebuild.
            let mcv_due = mcv.is_none()
                && count_standing(MCV) == 0
                && frame - ld(&EXPAND_QUEUED_FRAME) >= 2400
                && !ty(MCV).is_none();
            let slot = if mcv_due { MCV } else { VEHICLE };
            if house.order(&Order::queue_production(ty(slot))).is_ok() {
                st(&KD_VQ_AT, frame);
                if slot == MCV {
                    st(&EXPAND_QUEUED_FRAME, frame);
                }
            }
        }
    }
    if count_standing(BARRACKS) > 0 {
        let iq = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
        if iq == 0 && count_standing(INFANTRY) < 12 && !ty(INFANTRY).is_none() && frame - ld(&KD_INF_Q_AT) >= 300 {
            if house.order(&Order::queue_production(ty(INFANTRY))).is_ok() {
                st(&KD_INF_Q_AT, frame);
            }
        }
    }

    // Defend surviving structures and MCV with remaining ground units.
    let mut units = [Techno(NO_HANDLE); 96];
    let mut n = collect(VEHICLE, &mut units, 0);
    n = collect(INFANTRY, &mut units, n);
    if !mcv.is_none() {
        if frame - ld(&KD_HOME_ORDER_AT) >= 600 {
            st(&KD_HOME_ORDER_AT, frame);
            if let Ok(mc) = get(mcv, Prop::Cell).map(Cell) {
                let _ = order_attack_move(&units[..n.min(80)], mc);
            }
        }
    } else {
        kd_home_defense(anchor, frame);
    }
}

pub(crate) fn kirov_doc_entry(yard: Techno) {
    if yard.is_none() {
        kd_no_yard_recovery(i64::from(frame()));
        return;
    }
    if let Ok(yc) = get(yard, Prop::Cell).map(Cell) {
        st(&KD_YARD_POS, yc.0);
        kirov_doc_tick(yc);
    }
}
