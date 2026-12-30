//! Bounded, visible-only enemy composition and threat sampling.

use crate::*;

/// Visible enemy composition counts for counter-production
/// (fair play: `Visible` only).
pub(crate) fn scan_enemy_composition(yard_cell: Cell) {
    let mut find = visible_enemies(me());
    let now = i64::from(frame());
    let mut contacts = crate::world_model::military::load();
    let mut contacts_dirty = crate::world_model::military::expire_in(&mut contacts, now) > 0;
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut air, mut inf, mut veh) = (0i64, 0i64, 0i64);
    let (mut harv, mut refinery_cell) = (0i64, 0i64);
    let (mut power_near, mut power_intel, mut peak_cell, mut peak_power) = (0i64, 0i64, 0i64, 0i64);
    let mut power_total = 0i64;
    let (mut air_power_near, mut air_near) = (0i64, 0i64);
    let (mut power_far, mut air_power_far, mut air_far) = (0i64, 0i64, 0i64);
    let (mut peak_far_cell, mut peak_far_power) = (0i64, 0i64);
    let mut threat = 0i64;
    let (mut scanned, mut truncated, mut min_dist, mut near_count) = (0i64, 0i64, -1i64, 0i64);
    let mut enemy_owners = [0i64; 8];
    let mut enemy_owner_count = 0usize;
    let intel = Cell(ld(&INTEL_CELL));
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        scanned += count as i64;
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let unit_type = get(unit, Prop::Type).unwrap_or(0);
            let is_harvester =
                (0..SIDES.len()).any(|side| ld(&TYPES[side][HARVESTER]) == unit_type);
            let is_refinery = (0..SIDES.len()).any(|side| ld(&TYPES[side][REFINERY]) == unit_type);
            if is_harvester {
                harv += 1;
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            if is_refinery {
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            let category = get(unit, Prop::Category).unwrap_or(-1);
            match category {
                c if c == Category::Aircraft as i64 => air += 1,
                c if c == Category::Infantry as i64 => inf += 1,
                c if c == Category::Vehicle as i64 => veh += 1,
                _ => {}
            }
            if category == Category::Infantry as i64
                || category == Category::Vehicle as i64
                || category == Category::Aircraft as i64
            {
                let cost = if unit_type > 0 {
                    get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                } else {
                    700
                };
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                let power = decision::unit_power(cost, hp, 100);
                power_total += power;
                if let Ok(owner) = get(unit, Prop::Owner) {
                    let kind = if category == Category::Aircraft as i64 {
                        Some(crate::world_model::estimator::AIR)
                    } else if category == Category::Infantry as i64 {
                        Some(crate::world_model::estimator::INFANTRY)
                    } else if category == Category::Vehicle as i64 {
                        Some(crate::world_model::estimator::GROUND)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        if crate::world_model::military::observe_in(
                            &mut contacts,
                            crate::world_model::estimator::Contact {
                                handle: raw,
                                cell: get(unit, Prop::Cell).unwrap_or(0),
                                owner,
                                kind,
                                power,
                                seen_frame: now,
                            },
                            now,
                        ) != crate::world_model::estimator::Upsert::Invalid
                        {
                            contacts_dirty = true;
                        }
                    }
                }
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    if ld(&SIDE) == 1 {
                        let d = isqrt(distance2(cell, yard_cell));
                        if min_dist < 0 || d < min_dist {
                            min_dist = d;
                        }
                        if d <= 45 {
                            near_count += 1;
                        }
                    }
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 2025 {
                        air_power_near += power;
                        air_near += 1;
                    }
                    // Crisis early warning: air groups tracked to 70
                    // cells, ground power to 45. Ground at 70 ablated
                    // bot-hardening2: staging armies counted as a
                    // crisis and seed1/13/ally1/7 relocated into
                    // death (MCV lost, buildings 5/0/0).
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 4900 {
                        air_power_far += power;
                        air_far += 1;
                    }
                    if distance2(cell, yard_cell) <= 2025 {
                        power_far += power;
                        if let Ok(owner) = get(unit, Prop::Owner) {
                            if owner > 0
                                && !enemy_owners[..enemy_owner_count].contains(&owner)
                                && enemy_owner_count < enemy_owners.len()
                            {
                                enemy_owners[enemy_owner_count] = owner;
                                enemy_owner_count += 1;
                            }
                        }
                        if power > peak_far_power {
                            peak_far_power = power;
                            peak_far_cell = cell.0;
                        }
                    }
                    if distance2(cell, yard_cell) <= 900 {
                        power_near += power;
                        if power > peak_power {
                            peak_power = power;
                            peak_cell = cell.0;
                        }
                    }
                    // Threat for Defend mode: ground combat units
                    // within 28 cells (early recall; the old 20-cell
                    // radius noticed the counterattack too late).
                    if (category == Category::Infantry as i64
                        || category == Category::Vehicle as i64)
                        && distance2(cell, yard_cell) <= 784
                    {
                        threat += 1;
                    }
                    if ld(&INTEL_CELL) != 0 && distance2(cell, intel) <= 225 {
                        power_intel += power;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
        if scanned >= 128 {
            truncated = 1;
        }
    }
    st(&SCAN_OBJECTS, scanned);
    st(&SCAN_TRUNCATED, truncated);
    if truncated != 0 {
        st(&SCAN_TRUNC_EVALS, ld(&SCAN_TRUNC_EVALS) + 1);
    }
    st(&ENEMY_MIN_DIST, min_dist);
    st(&ENEMY_NEAR_COUNT, near_count);
    st(&THREAT_NEAR, threat);
    if threat > 0 || power_near > 0 {
        st(&LAST_THREAT_FRAME, i64::from(frame()));
    }
    st(&ENEMY_HOUSES_NEAR, enemy_owner_count as i64);
    st(&ENEMY_POWER_NEAR, power_near);
    st(&ENEMY_AIR_POWER_NEAR, air_power_near);
    st(&ENEMY_AIR_NEAR, air_near);
    st(&ENEMY_POWER_FAR, power_far);
    st(&ENEMY_AIR_POWER_FAR, air_power_far);
    st(&ENEMY_AIR_FAR, air_far);
    if peak_far_cell != 0 {
        st(&ENEMY_PEAK_FAR_CELL, peak_far_cell);
    }
    st(&ENEMY_POWER_TOTAL, power_total);
    st(&ENEMY_POWER_INTEL, power_intel);
    if peak_cell != 0 {
        st(&ENEMY_PEAK_CELL, peak_cell);
        st(&ENEMY_PEAK_FRAME, i64::from(frame()));
    }
    st(&ENEMY_AIR, air);
    if air > 0 {
        st(&AIR_INTEL_FRAME, i64::from(frame()));
        st(&AIR_INTEL_COUNT, air);
    }
    st(&ENEMY_INF, inf);
    st(&ENEMY_VEH, veh);
    // Refinery-preferred stable intel ablated mixed (amazon
    // buildings 26->21, BayOPigs spent +6902): the moving
    // harvester proxy apparently steers waves/harass better than
    // a fixed base anchor. Keep the original cell selection;
    // decay downstream is the retained intel fix.
    if refinery_cell != 0 {
        st(&INTEL_CELL, refinery_cell);
        st(&INTEL_FRAME, i64::from(frame()));
        st(&INTEL_HARVESTERS, harv);
        st(&INTEL_REFINERY, 1);
    }
    if contacts_dirty {
        crate::world_model::military::store_all(&contacts);
    }
}
