//! Bounded, visible-only enemy composition and threat sampling.

use crate::*;
use crate::world_model::targets::building_weight;

/// Object properties read in one batched host call per visible enemy.
/// Category/Layer/Cost/building weight are type facts cached across scans.
const SCAN_PROPS: [i32; 5] = [
    Prop::Type.0,
    Prop::HealthPercent.0,
    Prop::Owner.0,
    Prop::Cell.0,
    Prop::Layer.0,
];

const MAX_CANDIDATES: usize = 160;
const SCAN_TYPE_CACHE: usize = 128;
const SCAN_TYPE_MASK: usize = SCAN_TYPE_CACHE - 1;
static SCAN_TYPE_KEY: [AtomicI64; SCAN_TYPE_CACHE] = [const { AtomicI64::new(0) }; SCAN_TYPE_CACHE];
static SCAN_TYPE_CAT: [AtomicI64; SCAN_TYPE_CACHE] = [const { AtomicI64::new(0) }; SCAN_TYPE_CACHE];
static SCAN_TYPE_COST: [AtomicI64; SCAN_TYPE_CACHE] = [const { AtomicI64::new(0) }; SCAN_TYPE_CACHE];
static SCAN_TYPE_WEIGHT: [AtomicI64; SCAN_TYPE_CACHE] = [const { AtomicI64::new(0) }; SCAN_TYPE_CACHE];

pub(crate) fn reset_scan_type_cache() {
    for i in 0..SCAN_TYPE_CACHE {
        st(&SCAN_TYPE_KEY[i], 0);
    }
}

fn scan_type_slot(unit_type: i64) -> Option<usize> {
    let mut slot = ((unit_type as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 57) as usize
        & SCAN_TYPE_MASK;
    for _ in 0..SCAN_TYPE_CACHE {
        let key = ld(&SCAN_TYPE_KEY[slot]);
        if key == 0 || key == unit_type {
            return Some(slot);
        }
        slot = (slot + 1) & SCAN_TYPE_MASK;
    }
    None
}

/// Visible enemy composition counts for counter-production
/// (fair play: `Visible` only). Flying units are told apart by their display
/// layer: a Kirov is a `Category::Vehicle` type with `ConsideredAircraft=yes`,
/// so its category alone reads as a ground vehicle. Known enemy houses are
/// scanned by owner so the walk never touches projectiles; the first scan of
/// a match falls back to the world search and records the owners it meets.
pub(crate) fn scan_enemy_composition(yard_cell: Cell) {
    let now = i64::from(frame());
    let mut contacts = crate::world_model::military::load();
    let mut contacts_dirty = crate::world_model::military::expire_in(&mut contacts, now) > 0;
    let mut page = [NO_HANDLE; 32];
    let mut cand = [NO_HANDLE; MAX_CANDIDATES];
    let mut cn = 0usize;
    // Open-addressed handle set for candidate dedup (the near pass and the
    // house pages overlap; a linear contains scan cost ~100k ops).
    let mut seen = [0i64; 512];
    let push = |cand: &mut [i64], cn: &mut usize, seen: &mut [i64; 512], raw: i64| {
        let mut slot = ((raw as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55) as usize & 511;
        loop {
            if seen[slot] == raw {
                return;
            }
            if seen[slot] == 0 {
                seen[slot] = raw;
                break;
            }
            slot = (slot + 1) & 511;
        }
        if *cn < cand.len() {
            cand[*cn] = raw;
            *cn += 1;
        }
    };
    // Near-yard first: attackers around the base must never be pushed out of
    // the candidate cap by far-away objects revealed by scouts (dogs at the
    // enemy base filled the 160 slots and THREAT_NEAR read 0).
    {
        let mut find = visible_enemies(me()).near(yard_cell, 45 * 256);
        let mut after = 0;
        for _ in 0..3 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if cn < cand.len() {
                    push(&mut cand, &mut cn, &mut seen, raw);
                }
            }
            if next == 0 || cn >= cand.len() {
                break;
            }
            after = next;
        }
    }
    // Enemy houses come from the house query: it is a handful of houses,
    // so the owner scan covers every enemy house, not only the ones that
    // came near the yard.
    let mut houses = [0i64; 8];
    let mut hn = 0usize;
    {
        let mut find = Find::houses()
            .seen_by(me())
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
            .where_prop(Prop::IsDefeated, Op::Eq, 0);
        let mut hpage = [NO_HANDLE; 16];
        if let Ok((count, _)) = find.page(&mut hpage, 0) {
            for &raw in &hpage[..count] {
                if raw != me().0 && hn < houses.len() {
                    houses[hn] = raw;
                    hn += 1;
                }
            }
        }
    }
    let known = hn;
    if known > 0 {
        // Round-robin pages across the enemy houses so every house is
        // represented before any one of them fills the candidate cap.
        let mut after = [0i64; 8];
        let mut active = [true; 8];
        let levels = if hn == 1 { 4 } else { 2 };
        for _level in 0..levels {
            for h in 0..hn {
                if !active[h] {
                    continue;
                }
                let mut find = visible_enemies(me()).owned_by(House(houses[h]));
                let Ok((count, next)) = find.page(&mut page, after[h]) else {
                    active[h] = false;
                    continue;
                };
                for &raw in &page[..count] {
                    if cn < cand.len() {
                        push(&mut cand, &mut cn, &mut seen, raw);
                    }
                }
                if next == 0 {
                    active[h] = false;
                } else {
                    after[h] = next;
                }
                if cn >= cand.len() {
                    break;
                }
            }
            if cn >= cand.len() || !active[..hn].iter().any(|&a| a) {
                break;
            }
        }
    } else {
        let mut find = visible_enemies(me());
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if cn < cand.len() {
                    push(&mut cand, &mut cn, &mut seen, raw);
                }
            }
            if next == 0 || cn >= cand.len() {
                break;
            }
            after = next;
        }
    }
    let scanned = cn as i64;
    let truncated = i64::from(cn >= MAX_CANDIDATES);
    for i in 0..crate::runtime::state::ENEMY_HOUSES.len() {
        st(&ENEMY_HOUSES[i], if i < hn { houses[i] } else { 0 });
    }
    st(&ENEMY_HOUSE_N, hn as i64);

    // Own refineries and harvesters are the ore sites a raid can collapse.
    let mut sites = [0i64; 16];
    let mut site_n = 0usize;
    let mut site_units = [Techno(NO_HANDLE); 16];
    let mut sn = collect(REFINERY, &mut site_units, 0);
    sn = collect(HARVESTER, &mut site_units, sn.min(16));
    for &unit in &site_units[..sn.min(16)] {
        if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
            sites[site_n] = cell.0;
            site_n += 1;
        }
    }
    let (mut ore_threat, mut ore_threat_cell, mut ore_threat_enemy, mut ore_threat_d2) =
        (0i64, 0i64, 0i64, i64::MAX);

    // Best visible hostile buildings for the target picker.
    let mut bld_handles = [0i64; crate::world_model::targets::BUILDING_SLOTS];
    let mut bld_cells = [0i64; crate::world_model::targets::BUILDING_SLOTS];
    let mut bld_weights = [0i64; crate::world_model::targets::BUILDING_SLOTS];
    let mut bld_n = 0usize;

    let (mut air, mut inf, mut veh) = (0i64, 0i64, 0i64);
    let (mut harv, mut refinery_cell) = (0i64, 0i64);
    let (mut power_near, mut power_intel, mut peak_cell, mut peak_power) = (0i64, 0i64, 0i64, 0i64);
    let mut power_total = 0i64;
    let (mut air_power_near, mut air_near, mut air_peak_handle) = (0i64, 0i64, 0i64);
    let mut air_peak_power = 0i64;
    let (mut power_far, mut air_power_far, mut air_far) = (0i64, 0i64, 0i64);
    let (mut peak_far_cell, mut peak_far_power) = (0i64, 0i64);
    let (mut air_peak_far_cell, mut air_peak_far_power) = (0i64, 0i64);
    let (mut ground_peak_handle, mut ground_peak_power) = (0i64, 0i64);
    let mut threat = 0i64;
    let (mut min_dist, mut near_count) = (-1i64, 0i64);
    let mut near_owners = [0i64; 8];
    let mut near_owner_count = 0usize;
    let intel = Cell(ld(&INTEL_CELL));
    let side_is_allied = ld(&SIDE) == 1;
    let mut harv_types = [0i64; SIDES.len()];
    let mut ref_types = [0i64; SIDES.len()];
    for side in 0..SIDES.len() {
        harv_types[side] = ld(&TYPES[side][HARVESTER]);
        ref_types[side] = ld(&TYPES[side][REFINERY]);
    }
    let mut rows = [0i64; 64 * SCAN_PROPS.len()];
    let mut start = 0usize;
    while start < cn {
        let end = (start + 64).min(cn);
        let n = end - start;
        let out = &mut rows[..n * SCAN_PROPS.len()];
        let _ = vera20k_sdk::get_many(&cand[start..end], &SCAN_PROPS, out);
        for i in 0..n {
            let raw = cand[start + i];
            let row = &out[i * SCAN_PROPS.len()..i * SCAN_PROPS.len() + SCAN_PROPS.len()];
            let (unit_type, hp, owner, cell_raw, layer) =
                (row[0], row[1], row[2], row[3], row[4]);
            if unit_type == 0 && owner == 0 {
                continue;
            }
        let (category, cost_cached, weight_cached) = match unit_type > 0 {
            true => match scan_type_slot(unit_type) {
                Some(slot) if ld(&SCAN_TYPE_KEY[slot]) != 0 => (
                    ld(&SCAN_TYPE_CAT[slot]),
                    ld(&SCAN_TYPE_COST[slot]),
                    ld(&SCAN_TYPE_WEIGHT[slot]),
                ),
                cached => {
                    let cat = get(TypeRef(unit_type), Prop::Category).unwrap_or(0);
                    let cost = if cat == Category::Infantry as i64
                        || cat == Category::Vehicle as i64
                        || cat == Category::Aircraft as i64
                    {
                        get(TypeRef(unit_type), Prop::Cost).unwrap_or(700)
                    } else {
                        700
                    };
                    let w = if cat == Category::Building as i64 {
                        building_weight(unit_type)
                    } else {
                        0
                    };
                    if let Some(slot) = cached {
                        st(&SCAN_TYPE_KEY[slot], unit_type);
                        st(&SCAN_TYPE_CAT[slot], cat);
                        st(&SCAN_TYPE_COST[slot], cost);
                        st(&SCAN_TYPE_WEIGHT[slot], w);
                    }
                    (cat, cost, w)
                }
            },
            false => (0, 700, 0),
        };
        let flying = layer >= Layer::Air as i64;
        let is_harvester = harv_types.contains(&unit_type) && unit_type != 0;
        let is_refinery = ref_types.contains(&unit_type) && unit_type != 0;
        if is_harvester {
            harv += 1;
            refinery_cell = cell_raw;
        }
        if is_refinery {
            refinery_cell = cell_raw;
        }
        let is_infantry = category == Category::Infantry as i64;
        let is_vehicle = category == Category::Vehicle as i64;
        let is_aircraft = category == Category::Aircraft as i64;
        let is_building = category == Category::Building as i64;
        if flying || is_aircraft {
            air += 1;
        } else if is_infantry {
            inf += 1;
        } else if is_vehicle {
            veh += 1;
        } else if is_building {
            let w = weight_cached;
            let mut at = bld_n.min(bld_handles.len());
            if at == bld_handles.len() {
                if w <= bld_weights[bld_handles.len() - 1] {
                    continue;
                }
                at = bld_handles.len() - 1;
            } else {
                bld_n += 1;
            }
            while at > 0 && bld_weights[at - 1] < w {
                bld_handles[at] = bld_handles[at - 1];
                bld_cells[at] = bld_cells[at - 1];
                bld_weights[at] = bld_weights[at - 1];
                at -= 1;
            }
            bld_handles[at] = raw;
            bld_cells[at] = cell_raw;
            bld_weights[at] = w;
        }
        if is_infantry || is_vehicle || is_aircraft || flying {
            let cell = Cell(cell_raw);
            let yard_d2 = distance2(cell, yard_cell);
            let cost = cost_cached;
            let power = decision::unit_power(cost, hp, 100);
            power_total += power;
            if owner > 0 {
                let kind = if flying || is_aircraft {
                    Some(crate::world_model::estimator::AIR)
                } else if is_infantry {
                    Some(crate::world_model::estimator::INFANTRY)
                } else {
                    Some(crate::world_model::estimator::GROUND)
                };
                if let Some(kind) = kind && yard_d2 <= 2500 {
                    if crate::world_model::military::observe_in(
                        &mut contacts,
                        crate::world_model::estimator::Contact {
                            handle: raw,
                            cell: cell_raw,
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
            if side_is_allied {
                let d = isqrt(yard_d2);
                if min_dist < 0 || d < min_dist {
                    min_dist = d;
                }
                if d <= 45 {
                    near_count += 1;
                }
            }
            if flying && yard_d2 <= 2025 {
                air_power_near += power;
                air_near += 1;
                if power > air_peak_power {
                    air_peak_power = power;
                    air_peak_handle = raw;
                }
            }
            // Crisis early warning: air groups tracked to 70
            // cells, ground power to 45. Ground at 70 ablated
            // bot-hardening2: staging armies counted as a
            // crisis and seed1/13/ally1/7 relocated into
            // death (MCV lost, buildings 5/0/0).
            if flying && yard_d2 <= 4900 {
                air_power_far += power;
                air_far += 1;
                if power > air_peak_far_power {
                    air_peak_far_power = power;
                    air_peak_far_cell = cell_raw;
                }
            }
            if yard_d2 <= 2025 {
                power_far += power;
                if owner > 0
                    && !near_owners[..near_owner_count].contains(&owner)
                    && near_owner_count < near_owners.len()
                {
                    near_owners[near_owner_count] = owner;
                    near_owner_count += 1;
                }
                if power > peak_far_power {
                    peak_far_power = power;
                    peak_far_cell = cell_raw;
                }
                if !flying && power > ground_peak_power {
                    ground_peak_power = power;
                    ground_peak_handle = raw;
                }
            }
            if yard_d2 <= 900 {
                power_near += power;
                if power > peak_power {
                    peak_power = power;
                    peak_cell = cell_raw;
                }
            }
            // Threat for Defend mode: ground combat units
            // within 28 cells (early recall; the old 20-cell
            // radius noticed the counterattack too late).
            if !flying && (is_infantry || is_vehicle) && yard_d2 <= 784 {
                threat += 1;
            }
            if intel.0 != 0 && distance2(cell, intel) <= 225 {
                power_intel += power;
            }
            if !flying && (is_infantry || is_vehicle) && site_n > 0 && yard_d2 <= 2500 {
                let mut near_site = false;
                for &site in &sites[..site_n] {
                    let d2 = distance2(cell, Cell(site));
                    if d2 <= crate::operations::squad::SITE_RADIUS2 {
                        near_site = true;
                        if d2 < ore_threat_d2 {
                            ore_threat_d2 = d2;
                            ore_threat_cell = site;
                            ore_threat_enemy = raw;
                        }
                    }
                }
                if near_site {
                    ore_threat += 1;
                }
            }
        }
        }
        start = end;
    }
    for i in 0..crate::world_model::targets::BUILDING_SLOTS {
        st(&ENEMY_BLD_SLOTS[i * 3], if i < bld_n { bld_handles[i] } else { 0 });
        st(&ENEMY_BLD_SLOTS[i * 3 + 1], if i < bld_n { bld_cells[i] } else { 0 });
        st(&ENEMY_BLD_SLOTS[i * 3 + 2], if i < bld_n { bld_weights[i] } else { 0 });
    }
    st(&ENEMY_BLD_N, bld_n as i64);
    st(&ORE_THREAT, ore_threat);
    st(&ORE_THREAT_CELL, ore_threat_cell);
    st(&ORE_THREAT_ENEMY, ore_threat_enemy);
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
    st(&ENEMY_HOUSES_NEAR, near_owner_count as i64);
    st(&ENEMY_POWER_NEAR, power_near);
    st(&ENEMY_AIR_POWER_NEAR, air_power_near);
    st(&ENEMY_AIR_NEAR, air_near);
    if air_peak_handle != 0 {
        st(&ENEMY_AIR_PEAK_HANDLE, air_peak_handle);
    }
    if ground_peak_handle != 0 {
        st(&ENEMY_GROUND_PEAK_HANDLE, ground_peak_handle);
    }
    st(&ENEMY_POWER_FAR, power_far);
    st(&ENEMY_AIR_POWER_FAR, air_power_far);
    st(&ENEMY_AIR_FAR, air_far);
    if air_peak_far_cell != 0 {
        st(&ENEMY_AIR_PEAK_FAR_CELL, air_peak_far_cell);
    }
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
