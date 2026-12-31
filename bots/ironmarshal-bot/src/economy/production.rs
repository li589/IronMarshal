//! Active factory queues and construction: one item per settled queue.

use crate::*;

/// Decision-fix ablation switches (all default on).
/// Soviet barracks product take: without it the first ready dog wedges the
/// barracks for the whole match (no engineers, no scouts).
pub(crate) const KD_TAKE_SOV_INF: bool = true;
/// Yuri keeps three SMIN total: the old refineries<3 rule left five
/// refineries with one SMIN, and three per refinery overbuilt ten.
pub(crate) const KD_YURI_HARV: bool = true;
/// Soviet war-factory order: keep the tank core and mobile AA alive before
/// and after Kirov unlock (the old order stopped replacing both).
pub(crate) const KD_SOV_TRAIN_ORDER: bool = true;
/// Soviet barracks queues: scout dogs wanted and engineers wanted (zero
/// disables). Six scout dogs flipped Death1 4v4 DRAW -> LOSS 36140.
pub(crate) const KD_SCOUT_DOGS: i64 = 0;
pub(crate) const KD_OIL_ENGINEERS: i64 = 3;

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
    if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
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
    if vq != 0 || vt != 0 || frame - ld(&KD_VQ_AT) < crate::policy::JIT_SETTLE_FRAMES {
        return;
    }
    let refineries = count_standing(REFINERY);
    let cur_harv = count_standing(HARVESTER);
    // Every side keeps up to three harvesters per refinery (Yuri's SMIN is
    // its harvester: the old refineries<3 rule left five refineries with a
    // single SMIN and a dead economy).
    let want_h = (refineries * 3).min(10).max(3);
    let harv_need = if side == 2 {
        // Yuri SMIN deploys into a refinery structure; each one is a full
        // slave mine. Three total matches the other sides' early economy
        // without turning the war factory into an SMIN-only queue.
        let want_smin = if KD_YURI_HARV { 3 } else { refineries };
        cur_harv < want_smin && !ty(HARVESTER).is_none()
    } else {
        cur_harv < want_h && !ty(HARVESTER).is_none()
    };
    let main_t = count_standing(VEHICLE);
    let target_tanks = if side == 1 { 8 } else if crate::tactical::strike::KD_WAVE_MIN_ON { 8 } else { 5 };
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
    if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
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

    if get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0 {
        if ld(&KD_DREADY_SINCE) < 0 {
            st(&KD_DREADY_SINCE, frame);
        }
        let product = TypeRef(get(house, Prop::Factory_Defense_Type).unwrap_or(0));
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
                let _ = send_order(house, &Order::cancel_production(TypeRef(bt)));
                st(&KD_BQUEUE_AT, frame);
            }
        } else if frame - ld(&KD_BQUEUE_AT) >= 240 {
            if send_order(house, &Order::queue_production(ty(POWER))).is_ok() {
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
                    if send_order(house, &Order::queue_production(nt)).is_ok() {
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
            if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
                st(&KD_BQUEUE_AT, frame);
                st(&KD_LAST_SLOT, slot as i64);
                st(&KD_LAST_SLOT_AT, frame);
            }
            return;
        }
        if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
            st(&KD_BQUEUE_AT, frame);
            st(&KD_LAST_SLOT, slot as i64);
            st(&KD_LAST_SLOT_AT, frame);
            return;
        }
    }
}

pub(crate) fn kd_train(frame: i64) {
    if ld(&SIDE) != 0 {
        kd_train_other(frame);
        kd_air_queue_other(frame);
        return;
    }
    let house = me();
    // Pull ready products from BOTH vehicle and aircraft factories (ZEP
    // uses the land vehicle queue in stock rules).
    if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
    }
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

    let refineries = count_standing(REFINERY);
    let cur_harv = count_standing(HARVESTER);
    let want_harv = (refineries * 3).min(12).max(3);
    let kirov_unlocked = count_standing(LAB) > 0 && count_standing(RADAR) > 0 && !ty(AIRCRAFT).is_none();
    let zep_n = if kirov_unlocked { count_standing(AIRCRAFT) } else { 0 };
    let cur_aa = count_standing(ANTI_AIR);
    let main_t = count_standing(VEHICLE);

    let chosen = if KD_SOV_TRAIN_ORDER {
        if refineries > 0 && cur_harv < want_harv && !ty(HARVESTER).is_none() {
            HARVESTER
        } else if main_t < 8 {
            // Keep the home armor core alive (it used to stop being replaced
            // the moment Kirovs unlocked, leaving the ground army at zero).
            VEHICLE
        } else if cur_aa < 2 && !ty(ANTI_AIR).is_none() {
            // Mobile AA before Kirovs: the old order made this branch unreachable.
            ANTI_AIR
        } else if kirov_unlocked && zep_n < 24 {
            // Kirov doctrine: once unlocked, war factories mass Kirovs.
            AIRCRAFT
        } else {
            VEHICLE
        }
    } else if refineries > 0 && cur_harv < want_harv && !ty(HARVESTER).is_none() {
        HARVESTER
    } else if kirov_unlocked && zep_n < 24 {
        AIRCRAFT
    } else if main_t < 8 {
        VEHICLE
    } else if cur_aa < 2 && !ty(ANTI_AIR).is_none() {
        ANTI_AIR
    } else if kirov_unlocked {
        AIRCRAFT
    } else {
        VEHICLE
    };
    let ct = ty(chosen);
    if !ct.is_none() && send_order(house, &Order::queue_production(ct)).is_ok() {
        st(&KD_VQ_AT, frame);
        if chosen == ANTI_AIR {
            st(&QUEUED_AA, ld(&QUEUED_AA) + 1);
        } else if chosen == VEHICLE {
            st(&QUEUED_VEHICLES, ld(&QUEUED_VEHICLES) + 1);
        }
    }
}
