//! Active yard-loss recovery and the retained crisis policy.

use crate::*;
use crate::tactical::defense::kd_home_defense;

/// Recovery when the construction yard is temporarily not on-map (packed
/// MCV or lost yard): handles MCV deploy or replacement MCV queueing
/// directly inside kirov_doc so control never falls into legacy zombie or
/// crisis-relocation branches (which abandon/sell base buildings).
pub(crate) fn kd_no_yard_recovery(frame: i64) {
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
        let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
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
        if send_order(house, &Order::queue_production(ty(DEPOT))).is_ok() {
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
        if vq == 0 && vt == 0 && frame - ld(&KD_VQ_AT) >= crate::policy::JIT_SETTLE_FRAMES && !ty(VEHICLE).is_none() {
            // Queue MCV first if none on map and cooldown since last MCV attempt >= 2700f,
            // otherwise build main tanks to fight and rebuild.
            let mcv_due = mcv.is_none()
                && count_standing(MCV) == 0
                && frame - ld(&EXPAND_QUEUED_FRAME) >= 2400
                && !ty(MCV).is_none();
            let slot = if mcv_due { MCV } else { VEHICLE };
            if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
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
            if send_order(house, &Order::queue_production(ty(INFANTRY))).is_ok() {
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
                // Guard the MCV from an 8-cell ring: units ordered onto the
                // MCV cell stand on the yard deploy footprint and block both
                // the deploy and the retry moves forever (yuri relocation:
                // 20000 frames of refused deploy with 50 units on the MCV).
                let offsets = [
                    (8i64, 0i64),
                    (-8, 0),
                    (0, 8),
                    (0, -8),
                    (8, 8),
                    (-8, -8),
                    (8, -8),
                    (-8, 8),
                ];
                for (i, &unit) in units[..n.min(80)].iter().enumerate() {
                    let (dx, dy) = offsets[i % 8];
                    let ring = Cell::at(
                        (i64::from(mc.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(mc.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = send_order(me(), &Order::attack_move(&[unit], ring));
                }
            }
        }
    } else {
        kd_home_defense(anchor, frame);
    }
}

pub(crate) fn crisis_dest(yard_cell: Cell, peak: Cell) -> Option<(Cell, bool)> {
    // Team-play: relocate toward the ally building cluster when
    // one is visible -- the ally's standing defense covers the
    // rebuild, and the team keeps a contiguous front instead of
    // four isolated yards picked off one by one.
    let ally_anchor = {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        // Densest ally building as anchor (centroid of three
        // separate bases is empty ground between them).
        let mut cells = [0i64; 96];
        let mut n = 0usize;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if n < cells.len() {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        cells[n] = cell.0;
                        n += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if n >= 4 {
            let mut best = cells[0];
            let mut best_n = 0i64;
            for i in 0..n {
                let near = cells[..n]
                    .iter()
                    .filter(|&&c| distance2(Cell(cells[i]), Cell(c)) <= 625)
                    .count() as i64;
                if near > best_n {
                    best_n = near;
                    best = cells[i];
                }
            }
            Some(Cell(best))
        } else {
            None
        }
    };
    let mut find = Find::cells()
        .near(yard_cell, 80 * 256)
        .seen_by(me())
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    // Collect the sampled ore cells first so each candidate can
    // be scored by local ore density (pure arithmetic on the
    // already-fetched sample, no extra host calls): a lone ore
    // cell at maximum peak distance used to beat a rich field
    // slightly closer in, and the rebuilt base starved.
    let mut ore_cells = [0i64; 128];
    let mut ore_n = 0usize;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            if ore_n < ore_cells.len() {
                ore_cells[ore_n] = raw;
                ore_n += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    // Two-pass scoring (ops throttle): ore density is a wasm-
    // fuel loop over the whole sample, so it is only computed
    // for the eight best base-score candidates, not all 128
    // (full-sample density spiked ops_max to 484946 on Death7).
    let mut top = [(i64::MIN, 0i64, false); 8];
    {
        for &raw in &ore_cells[..ore_n] {
            let cell = Cell(raw);
            let dest = Cell::at(
                (i64::from(cell.x()) + 5).clamp(2, 249) as u16,
                (i64::from(cell.y()) + 5).clamp(2, 249) as u16,
            );
            let yard_d2 = distance2(dest, yard_cell);
            if yard_d2 < 1225 || yard_d2 > 3600 {
                continue;
            }
            let peak_d2 = if peak.0 != 0 {
                distance2(dest, peak)
            } else {
                10000
            };
            if peak_d2
                < if ld(&SIDE) == 1 && ld(&ALLY_SEEN_MAX) == 0 && ld(&RELOCATIONS) >= 3 {
                    3600
                } else {
                    2025
                }
            {
                continue;
            }
            let ally_bonus = match ally_anchor {
                Some(anchor) => {
                    let ad2 = distance2(dest, anchor);
                    if (225..=2025).contains(&ad2) {
                        9000
                    } else if ad2 <= 3600 {
                        2000
                    } else {
                        0
                    }
                }
                None => 0,
            };
            let pingpong = if DEST_ANTI_PINGPONG_ON
                && ld(&SIDE) == 1
                && ld(&ALLY_SEEN_MAX) == 0
                && ld(&RELOCATIONS) >= 2
                && ld(&PREV_YARD_CELL) != 0
                && distance2(dest, Cell(ld(&PREV_YARD_CELL))) < 625
            {
                8000
            } else {
                0
            };
            // Enemy memory read: destinations near remembered
            // enemy buildings are penalized (fog-safe relocation).
            let mem_pen = if STAGE3_MEM_ON {
                mem_power_near(dest, i64::from(frame())) * 100
            } else {
                0
            };
            if mem_pen > 0 {
                st(&MEM_USED, ld(&MEM_USED) + 1);
            }
            let score = peak_d2.min(6400) * 2 + yard_d2 + ally_bonus - pingpong - mem_pen;
            if score > top[7].0 {
                top[7] = (score, dest.0, ally_bonus > 0);
                let mut i = 7;
                while i > 0 && top[i].0 > top[i - 1].0 {
                    top.swap(i, i - 1);
                    i -= 1;
                }
            }
        }
    }
    let mut scored = [(i64::MIN, 0i64, false); 8];
    let mut scored_n = 0usize;
    for &(base, dest_raw, ally) in &top {
        if base == i64::MIN {
            continue;
        }
        let dest = Cell(dest_raw);
        let mut density = 0i64;
        for &c in &ore_cells[..ore_n] {
            if distance2(dest, Cell(c)) <= 144 {
                density += 1;
                if density >= 20 {
                    break;
                }
            }
        }
        scored[scored_n] = (base + density.min(20) * 30, dest_raw, ally);
        scored_n += 1;
    }
    // Sort descending by score (insertion, n <= 8).
    for i in 1..scored_n {
        let mut j = i;
        while j > 0 && scored[j].0 > scored[j - 1].0 {
            scored.swap(j, j - 1);
            j -= 1;
        }
    }
    // Deployability validation: the ore+5 destination repeatedly
    // landed on ground the MCV cannot deploy on (amazon dest
    // 85,22 / 80,22: deploy retry tries 21+, yard never stands,
    // seat dies with credits unspent). Prefer the best candidate
    // with a seen Placeable yard anchor within 6 cells and move
    // the destination onto that anchor; fall back to the raw
    // best when no candidate validates (unseen ground).
    for &(_, dest_raw, ally) in &scored[..scored_n] {
        let dest = Cell(dest_raw);
        let mut find = Find::cells()
            .near(dest, 8 * 256)
            .of_type(ty(YARD))
            .seen_by(me())
            .where_prop(Prop::Placeable, Op::Eq, 1);
        let mut page = [NO_HANDLE; 32];
        let mut anchor: Option<Cell> = None;
        let mut anchor_d2 = i64::MAX;
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                let cell = Cell(raw);
                let d2 = distance2(cell, dest);
                if d2 <= 36 && d2 < anchor_d2 {
                    anchor_d2 = d2;
                    anchor = Some(cell);
                }
            }
        }
        if let Some(cell) = anchor {
            st(&DEST_PLACEABLE, ld(&DEST_PLACEABLE) + 1);
            Line::new()
                .text("ironmarshal: crisis dest placeable ")
                .num(i64::from(dest.x()))
                .text(",")
                .num(i64::from(dest.y()))
                .text(" -> ")
                .num(i64::from(cell.x()))
                .text(",")
                .num(i64::from(cell.y()))
                .text(" ok/none ")
                .num(ld(&DEST_PLACEABLE))
                .text("/")
                .num(ld(&DEST_UNVALIDATED))
                .log();
            return Some((cell, ally));
        }
    }
    if scored_n > 0 {
        st(&DEST_UNVALIDATED, ld(&DEST_UNVALIDATED) + 1);
        let (_, dest_raw, ally) = scored[0];
        return Some((Cell(dest_raw), ally));
    }
    None
}

/// Standing count of a slot within 25 cells of a cell (post-move
/// rebuild checks: old-site buildings must not satisfy the new
/// site's power/refinery/AA needs).
pub(crate) fn count_near(slot: usize, cell: Cell) -> i64 {
    let mut found = [Techno(NO_HANDLE); 16];
    let n = collect(slot, &mut found, 0);
    found[..n]
        .iter()
        .filter(|&&b| {
            get(b, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, cell) <= 625)
        })
        .count() as i64
}

/// M5d crisis evaluation: influence-map threat vs local defense.
/// Returns true when relocation was ordered (strategy stops here).
/// `proactive` enables the ETA-based early evacuation (the legacy
/// scheduler); the active doctrine only packs when the yard is actually
/// being overrun (doomed / overwhelmed / air group / building damage),
/// because its lean early army reads a normal first wave as an overmatch
/// and an early pack abandons a healthy base (Death1 4v4: seats packed at
/// 6466 with yard_hp 100 and all four lost at 27430).
pub(crate) fn crisis(yard_cell: Cell, frame: i64, army: i64, proactive: bool) -> bool {
    let ops_before = i64::from(budget_left());
    if ld(&RELOCATE_CELL) != 0 {
        // Already relocating (two-phase pack delay): do not
        // re-trigger, reset the destination, or scatter again.
        return true;
    }
    st(&CRISIS_EVALS, ld(&CRISIS_EVALS) + 1);
    // Engine bottleneck read (read-only named props; -1 = absent).
    if let Ok(prop) = Prop::named("IronMarshalContested") {
        st(&BOTTLENECK_CONTESTED, get(me(), prop).unwrap_or(-1));
    }
    if let Ok(prop) = Prop::named("IronMarshalBottleneckWait") {
        st(&BOTTLENECK_WAIT, get(me(), prop).unwrap_or(0));
    }
    // Early warning rings: ground power within 45 cells, air power
    // within 70. The near rings (30/45) fired too late for the MCV
    // to pack, travel 20+ cells and redeploy before the group
    // arrived (seed13 air crisis: triggered, deployed, still wiped).
    let enemy_power = ld(&ENEMY_POWER_FAR).max(ld(&ENEMY_POWER_NEAR));
    let air_power = ld(&ENEMY_AIR_POWER_FAR).max(ld(&ENEMY_AIR_POWER_NEAR));
    let air_near = ld(&ENEMY_AIR_FAR).max(ld(&ENEMY_AIR_NEAR));
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis eval frame ")
            .num(frame)
            .text(" enemy_power ")
            .num(enemy_power)
            .text(" contested ")
            .num(ld(&BOTTLENECK_CONTESTED))
            .text(" wait ")
            .num(ld(&BOTTLENECK_WAIT))
            .text(" air_power ")
            .num(air_power)
            .text(" air_near ")
            .num(air_near)
            .text(" relocations ")
            .num(ld(&RELOCATIONS))
            .log();
    }
    // Building-damage sampler (150-frame cadence, one owned-
    // building query): cumulative damage + 900-frame loss rate,
    // the perception channel behind damage_crisis_relocate.
    if ld(&SIDE) == 1 && frame % 150 < 45 {
        let mut find = Find::objects()
            .owned_by(me())
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64)
            .where_prop(on_map(), Op::Eq, 1);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let (mut hp_sum, mut bldg_n) = (0i64, 0i64);
        loop {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                // Yard-local only: after a relocation the abandoned
                // old base keeps taking damage for thousands of
                // frames and must not read as a fresh crisis at
                // the new site (allied-dmg80: loss900 pinned at
                // 100-441 from the old base, second relocation
                // fired back west into the enemy).
                if get(Techno(raw), Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 900)
                {
                    hp_sum += get(Techno(raw), Prop::HealthPercent).unwrap_or(0);
                    bldg_n += 1;
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        let missing = bldg_n * 100 - hp_sum;
        if frame - ld(&DAMAGE_SAMPLE_FRAME) > 300 {
            // Sampling gap (relocation / no yard): reset the ring
            // so pre-gap damage cannot read as a fresh loss rate.
            for slot in DAMAGE_RING.iter() {
                st(slot, -1);
            }
            st(&DAMAGE_PREV_MISSING, -1);
            st(&BLDG_COUNT_PREV, -1);
        }
        if ld(&DAMAGE_PREV_MISSING) >= 0 {
            let mut delta = (missing - ld(&DAMAGE_PREV_MISSING)).max(0);
            if ld(&BLDG_COUNT_PREV) > bldg_n {
                delta += (ld(&BLDG_COUNT_PREV) - bldg_n) * 100;
            }
            st(&DAMAGE_CUM, ld(&DAMAGE_CUM) + delta);
        }
        let idx = ((frame / 150) % 8) as usize;
        let old = ld(&DAMAGE_RING[(idx + 2) % 8]);
        st(
            &DAMAGE_LOSS_900,
            if old < 0 { 0 } else { ld(&DAMAGE_CUM) - old },
        );
        st(&DAMAGE_RING[idx], ld(&DAMAGE_CUM));
        st(&DAMAGE_PREV_MISSING, missing);
        st(&BLDG_COUNT_PREV, bldg_n);
        st(&DAMAGE_SAMPLE_FRAME, frame);
        if ld(&DAMAGE_LOSS_900) > 0 {
            st(&CRISIS_DAMAGE_EVALS, ld(&CRISIS_DAMAGE_EVALS) + 1);
        }
    }
    // Cap-3 variant: decision gates hard-cap at 2 relocations;
    // the adapter enforces the real cap below, so feed the gates
    // a clamped count when the allied third relocation is on.
    let reloc_gate = if RELOC_CAP3_ON && ld(&SIDE) == 1 && ld(&ALLY_SEEN_MAX) == 0 {
        ld(&RELOCATIONS).min(1)
    } else {
        ld(&RELOCATIONS)
    };
    let damage_crisis = decision::damage_crisis_relocate(
        ld(&DAMAGE_LOSS_900),
        enemy_power,
        ld(&THREAT_NEAR),
        frame,
        reloc_gate,
        ld(&SIDE),
    );
    // Perception probe: every 3000 frames (Allied only), log every crisis input
    // channel (visible enemy, scan truncation, building damage
    // rate, intel memory age) regardless of the power gate, so a
    // base wiped under a zero enemy_power read is diagnosable.
    if ld(&SIDE) == 1 && frame % 3000 < 45 {
        let yard_hp_probe = {
            let yard = owned(me(), ty(YARD));
            get(yard, Prop::HealthPercent).unwrap_or(-1)
        };
        Line::new()
            .text("ironmarshal: probe frame ")
            .num(frame)
            .text(" epow_far/near/total ")
            .num(ld(&ENEMY_POWER_FAR))
            .text("/")
            .num(ld(&ENEMY_POWER_NEAR))
            .text("/")
            .num(ld(&ENEMY_POWER_TOTAL))
            .text(" threat ")
            .num(ld(&THREAT_NEAR))
            .text(" e_inf/veh/air ")
            .num(ld(&ENEMY_INF))
            .text("/")
            .num(ld(&ENEMY_VEH))
            .text("/")
            .num(ld(&ENEMY_AIR))
            .text(" scan/trunc ")
            .num(ld(&SCAN_OBJECTS))
            .text("/")
            .num(ld(&SCAN_TRUNCATED))
            .text(" mindist/near45 ")
            .num(ld(&ENEMY_MIN_DIST))
            .text("/")
            .num(ld(&ENEMY_NEAR_COUNT))
            .log();
        Line::new()
            .text("ironmarshal: probe2 frame ")
            .num(frame)
            .text(" yard_hp ")
            .num(yard_hp_probe)
            .text(" dmg_loss900/cum ")
            .num(ld(&DAMAGE_LOSS_900))
            .text("/")
            .num(ld(&DAMAGE_CUM))
            .text(" dmg_trig ")
            .num(ld(&CRISIS_DAMAGE_TRIGGERS))
            .text(" peak_age ")
            .num(frame - ld(&ENEMY_PEAK_FRAME))
            .text(" intel_age ")
            .num(frame - ld(&INTEL_FRAME))
            .text(" yard ")
            .num(i64::from(yard_cell.x()))
            .text(",")
            .num(i64::from(yard_cell.y()))
            .text(" peak ")
            .num(i64::from(Cell(ld(&ENEMY_PEAK_CELL)).x()))
            .text(",")
            .num(i64::from(Cell(ld(&ENEMY_PEAK_CELL)).y()))
            .text(" army/money ")
            .num(army)
            .text("/")
            .num(get(me(), Prop::Money).unwrap_or(0))
            .log();
    }
    let forced_pack = FORCED_PACK_ON
        && ld(&SIDE) == 1
        && ld(&RELOCATIONS) == 2
        && count_standing(DEPOT) > 0
        && army <= 16
        && army >= 8;
    if forced_pack && ld(&FORCED_PACKS) == 0 {
        st(&FORCED_PACKS, 1);
        Line::new()
            .text("ironmarshal: forced pack army ")
            .num(army)
            .text(" frame ")
            .num(frame)
            .log();
    }
    if enemy_power < 32 && air_power < 32 && !damage_crisis && !forced_pack {
        return false;
    }
    if air_power >= 32 {
        st(&CRISIS_AIR_EVALS, ld(&CRISIS_AIR_EVALS) + 1);
    }
    if enemy_power >= 32 {
        st(&CRISIS_GROUND_EVALS, ld(&CRISIS_GROUND_EVALS) + 1);
    }
    // Own defense: army power near yard + standing defenses.
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut units);
    let mut defense_power = count_standing(DEFENSE) * 8;
    let mut reserve_dist = 0i64;
    for &unit in &units[..len] {
        if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
            let d2 = distance2(cell, yard_cell);
            if d2 <= 900 {
                // Cost-based like the enemy scan: the old flat
                // 9/unit counted 11 conscripts as a tank company
                // (1v3 hard: defense read 153 vs enemy 34 at frame
                // 9015, then collapsed to 27 by the 10606 trigger).
                let unit_type = get(unit, Prop::Type).unwrap_or(0);
                // -1 type refs are invalid calls that stop the bot
                // (seed13 stop_tick 31291); guard before deref.
                let cost = if unit_type > 0 {
                    get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                } else {
                    700
                };
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                defense_power += decision::unit_power(cost, hp, 100);
            } else {
                reserve_dist = reserve_dist.max(isqrt(d2));
            }
        }
    }
    // Destination scoring is deferred until the verdict below
    // actually orders a relocation (ops throttle, destination-
    // ops round): crisis_dest costs eight find pages and used
    // to run on every crisis eval with enemy power >= 32, most
    // of which end in "hold". The verdict only needs to know a
    // destination can exist; the opposite-peak fallback makes
    // one exist whenever the peak is known, and when it is not
    // the deferred scan still runs before packing. Outcome is
    // unchanged, the scan just stops being paid per eval.
    let yard_hp = {
        let yard = owned(me(), ty(YARD));
        get(yard, Prop::HealthPercent).unwrap_or(100)
    };
    let expected_loss = 30 + count_standing(REFINERY) * 20 + count_standing(WAR_FACTORY) * 20;
    // Combined-arms crisis: tanks cannot shoot Kirovs. Against an
    // air group the relevant defense is AA vehicles + defense
    // structures only; if that cannot hold, relocate early with the
    // AA arm as escort instead of watching the yard burn.
    // AA arm near the yard only: AA riding with a distant wave
    // does not defend the yard against Kirovs. Side-specific:
    // Soviet Flak Track + Flak Trooper, Allied IFV + Guardian GI,
    // Yuri Gatling Tank (Brutes are assault infantry, not AA).
    let side = ld(&SIDE);
    let anti_air_t = ty(ANTI_AIR).0;
    let infantry2_t = ty(INFANTRY2).0;
    let vehicle_t = ty(VEHICLE).0;
    let mut aa_near = 0i64;
    for &unit in &units[..len] {
        let unit_type = get(unit, Prop::Type).unwrap_or(0);
        if unit_type == 0 {
            continue;
        }
        if !get(unit, Prop::Cell)
            .map(Cell)
            .is_ok_and(|c| distance2(c, yard_cell) <= 900)
        {
            continue;
        }
        let is_aa = if side == 2 {
            vehicle_t != 0 && unit_type == vehicle_t
        } else {
            (anti_air_t != 0 && unit_type == anti_air_t)
                || (infantry2_t != 0 && unit_type == infantry2_t)
        };
        if is_aa {
            let weight = if side == 2 {
                6
            } else if unit_type == anti_air_t {
                6
            } else {
                2
            };
            aa_near += weight;
        }
    }
    let aa_defense = aa_near
        + count_near(AA_DEFENSE, yard_cell) * 10
        + count_near(DEFENSE, yard_cell) * 4;
    let air_crisis =
        decision::air_crisis_relocate(air_near, air_power, aa_defense, frame, reloc_gate);
    let ground_peak = if ld(&ENEMY_PEAK_FAR_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_FAR_CELL))
    } else {
        Cell(ld(&ENEMY_PEAK_CELL))
    };
    let air_peak = Cell(ld(&ENEMY_AIR_PEAK_FAR_CELL));
    let peak = if air_crisis && air_peak.0 != 0 {
        air_peak
    } else {
        ground_peak
    };
    let enemy_dist = if peak.0 != 0 {
        isqrt(distance2(peak, yard_cell))
    } else {
        20
    };
    let enemy_eta = decision::eta_frames(enemy_dist, 100);
    let reserve_eta = decision::eta_frames(reserve_dist, 100) + ld(&BOTTLENECK_WAIT).max(0) * 15;
    // Army home and overwhelmed, either enemy on the yard (peak
    // within 25, yard taking fire) or two-plus enemy houses
    // converging within 55: recall cannot save the yard, so pack
    // while the escort is intact and the repack cell is still
    // clear (1v3 hard: baseline trigger at 10606 with defense
    // already 27 and enemy on the footprint, MCV never unlimboed).
    // One staging army farther out must not trigger this
    // (bot-hardening2 ablation above).
    let overwhelmed_home = reserve_dist <= 35
        && ((enemy_dist <= 25 && yard_hp < 90)
            || (proactive && ld(&ENEMY_HOUSES_NEAR) >= 2 && enemy_dist <= 55));
    let doomed = decision::doomed_yard_relocate(
        enemy_power,
        defense_power,
        yard_hp,
        enemy_dist,
        frame,
        reloc_gate,
    );
    // Active doctrine (proactive == false): pack only when the yard is
    // actually being lost. Its lean army reads a normal 4v4 wave as a
    // four-to-one overmatch (defense*4 < enemy) while the yard is at full
    // HP, and the legacy doomed/overwhelmed gates then evacuate a healthy
    // base on every approach (Death1 4v4: seats packed at 6466-33166 with
    // yard_hp 100, relocated up to 4 times and all four lost at 42440
    // instead of the 60000 draw). yard_under_fire is the honest signal.
    let yard_under_fire = yard_hp < 50
        && enemy_dist <= 25
        && enemy_power >= 24
        && enemy_power > defense_power * 2;
    let relocate = air_crisis
        || damage_crisis
        || forced_pack
        || overwhelmed_home
        || if proactive {
            doomed
                || decision::crisis_relocate(
                    enemy_power,
                    defense_power,
                    enemy_eta,
                    reserve_eta,
                    expected_loss,
                    30,
                    true,
                    frame,
                    reloc_gate,
                    overwhelmed_home,
                    ld(&ENEMY_HOUSES_NEAR) >= 3 && enemy_dist <= 25,
                )
        } else {
            yard_under_fire
        };
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis eval enemy_power ")
            .num(enemy_power)
            .text(" defense ")
            .num(defense_power)
            .text(" yard_hp ")
            .num(yard_hp)
            .text(" contested ")
            .num(ld(&BOTTLENECK_CONTESTED))
            .text(" wait ")
            .num(ld(&BOTTLENECK_WAIT))
            .text(" sectors ")
            .num(decision::sector_count(120, army, count_standing(REFINERY)))
            .log();
    }
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: crisis verdict frame ")
            .num(frame)
            .text(" relocate ")
            .num(i64::from(relocate))
            .text(" air ")
            .num(i64::from(air_crisis))
            .text(" doomed ")
            .num(i64::from(doomed))
            .text(" dmg ")
            .num(i64::from(damage_crisis))
            .text(" loss900 ")
            .num(ld(&DAMAGE_LOSS_900))
            .text(" defense ")
            .num(defense_power)
            .text(" yard_hp ")
            .num(yard_hp)
            .text(" aa_def ")
            .num(aa_defense)
            .text(" enemy_dist ")
            .num(enemy_dist)
            .text(" reserve_dist ")
            .num(reserve_dist)
            .text(" houses ")
            .num(ld(&ENEMY_HOUSES_NEAR))
            .log();
    }
    // No escort, no pack-up: with almost no army left the MCV
    // travels unescorted and dies on the road, while the standing
    // yard at least keeps producing a defense (disadvantage loop:
    // pack, lose MCV, no economy at all). A doomed yard or one
    // under half HP still packs -- staying is certain death then.
    if relocate && army < 8 && !doomed && !air_crisis && yard_hp >= 50 {
        st(&CRISIS_NOPACK, ld(&CRISIS_NOPACK) + 1);
        if frame % 3000 < 45 {
            Line::new()
                .text("ironmarshal: crisis no-pack army ")
                .num(army)
                .text(" yard_hp ")
                .num(yard_hp)
                .log();
        }
        return false;
    }
    // Relocation-quality cooldown: a second pack-up within 9000
    // frames of arriving at the new site churns the economy
    // before it recovers (4v4 Death1: every seat re-relocated
    // 4500-6000 frames after the first, cap exhausted by ~20k).
    // A truly doomed yard (doomed gate / yard under half HP)
    // still escapes immediately, as does a building-damage
    // crisis: the new site is already being demolished, so
    // waiting out the cooldown only packs a dying yard
    // (amazon Allied: loss900 106 at 21615 blocked until
    // 22695, MCV killed packing).
    if ld(&RELOCATIONS) >= 1
        && frame - ld(&RELOCATE_ARRIVED_FRAME) < 9000
        && !doomed
        && !damage_crisis
        && !forced_pack
        && !air_crisis
        && yard_hp >= 50
    {
        st(&CRISIS_COOLDOWN_BLOCK, ld(&CRISIS_COOLDOWN_BLOCK) + 1);
        return false;
    }
    let reloc_cap = if RELOC_CAP3_ON && ld(&SIDE) == 1 && ld(&ALLY_SEEN_MAX) == 0 {
        4
    } else {
        2
    };
    if !relocate || ld(&RELOCATIONS) >= reloc_cap {
        return false;
    }
    // Lab-in-queue pack delay (relocation-timing round): the
    // Allied lab queued at ~20611 in the brutal cell and the
    // second relocation packed the yard at 22666 with yard_hp
    // still 100 and defense 120 vs enemy 84 -- the damage
    // channel fired on building loss while the yard itself was
    // untouched, and GATECH/Prism/Mirage never stood. While a
    // lab is in the building queue and the yard is healthy, hold
    // the pack until the lab stands or 3600f pass since queueing;
    // a doomed/air crisis or a yard under 70 HP still packs now.
    if LAB_PACK_DELAY_ON
        && ld(&SIDE) == 1
        && count_standing(LAB) == 0
        && frame - ld(&LAB_QUEUE_FRAME) < 3600
        && (!STAGE2_LAB_VALIDATE_ON
            || get(me(), Prop::Factory_Building_Type).unwrap_or(0) == ty(LAB).0
            || frame - ld(&LAB_QUEUE_FRAME) < 60)
        && yard_hp >= 70
        && !doomed
        && !air_crisis
    {
        st(&PACK_DELAYS, ld(&PACK_DELAYS) + 1);
        if get(me(), Prop::Factory_Building_Type).unwrap_or(0) == ty(LAB).0 {
            st(&PACK_DELAY_VALID, ld(&PACK_DELAY_VALID) + 1);
        }
        if frame % 3000 < 45 {
            Line::new()
                .text("ironmarshal: crisis pack delayed lab queue age ")
                .num(frame - ld(&LAB_QUEUE_FRAME))
                .text(" delays ")
                .num(ld(&PACK_DELAYS))
                .text(" yard_hp ")
                .num(yard_hp)
                .log();
        }
        return false;
    }
    // Safe destination: seen ore away from the enemy peak,
    // scored by safety, ally cover and ore density; fall back
    // to a cell opposite the peak so an air crisis still packs.
    let dest = crisis_dest(yard_cell, peak).or_else(|| {
        if peak.0 == 0 {
            return None;
        }
        let dx = i64::from(yard_cell.x()) - i64::from(peak.x());
        let dy = i64::from(yard_cell.y()) - i64::from(peak.y());
        let len = isqrt(dx * dx + dy * dy).max(1);
        Some((
            Cell::at(
                (i64::from(yard_cell.x()) + dx * 40 / len).clamp(2, 249) as u16,
                (i64::from(yard_cell.y()) + dy * 40 / len).clamp(2, 249) as u16,
            ),
            false,
        ))
    });
    if dest.is_none() {
        st(&CRISIS_DEST_NONE, ld(&CRISIS_DEST_NONE) + 1);
        return false;
    }
    let (dest, ally_dest) = dest.unwrap();
    if ally_dest {
        st(&ALLY_RELOC, ld(&ALLY_RELOC) + 1);
    }
    // Sell stop-loss: economy/production buildings around the doomed
    // yard are sold for rebuild funds (and so their standing counts
    // stop satisfying the build order at the new site); AA/defense
    // structures stay to cover the MCV's exit. Then pack the yard.
    // Ground crisis keeps its buildings: they absorb fire and keep
    // producing while the MCV leaves (1v3 expert: selling everything
    // removed the buffer and the house died 54 frames later). Only
    // an air group makes the old site unsalvageable on a timer.
    let mut sell_list = [Techno(NO_HANDLE); 24];
    let mut sell_len = 0usize;
    // Ground crisis keeps its buildings as the fire buffer
    // (selling the economy shell ablated bot-hardening2: defeated
    // 10825 vs 11882, MCV still never unlimboed).
    for slot in if air_crisis {
        [POWER, BARRACKS, REFINERY, WAR_FACTORY, RADAR, LAB, DEPOT].as_slice()
    } else {
        [].as_slice()
    } {
        let slot = *slot;
        let mut found = [Techno(NO_HANDLE); 8];
        let n = collect(slot, &mut found, 0);
        for &building in &found[..n] {
            if sell_len < sell_list.len()
                && get(building, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 900)
            {
                sell_list[sell_len] = building;
                sell_len += 1;
            }
        }
    }
    if sell_len > 0 && send_order(me(), &Order::sell(&sell_list[..sell_len])).is_ok() {
        st(&CRISIS_SOLD, ld(&CRISIS_SOLD) + sell_len as i64);
        Line::new()
            .text("ironmarshal: crisis stop-loss sold buildings ")
            .num(sell_len as i64)
            .text(" total ")
            .num(ld(&CRISIS_SOLD))
            .log();
    }
    // Two-phase pack: scatter the escort off the yard footprint
    // first, undeploy the yard 450 frames later (tick). Packing
    // with units standing on the repack cell (yard +1,+1) can
    // refuse the MCV unlimbo (refused unit stays in limbo and
    // the refund is paid instead).
    for (i, &unit) in units[..len].iter().enumerate() {
        let offsets = [(16i64, 0i64), (-16, 0), (0, 16), (0, -16)];
        let (dx, dy) = offsets[i % 4];
        let ring = Cell::at(
            (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
            (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
        );
        let _ = send_order(me(), &Order::move_to(&[unit], ring));
    }
    st(&PREV_YARD_CELL, yard_cell.0);
    st(&RELOCATE_CELL, dest.0);
    st(&RELOCATE_YARD_SOLD, 0);
    st(&RELOCATE_SINCE, frame);
    st(&RELOCATIONS, ld(&RELOCATIONS) + 1);
    if damage_crisis {
        st(&CRISIS_DAMAGE_TRIGGERS, ld(&CRISIS_DAMAGE_TRIGGERS) + 1);
    }
    // Escort re-forms on the MCV in relocate_move once it exists.
    Line::new()
        .text("ironmarshal: crisis relocate count ")
        .num(ld(&RELOCATIONS))
        .text(" enemy_power ")
        .num(enemy_power)
        .text(" air_power ")
        .num(air_power)
        .text(" defense ")
        .num(defense_power)
        .text(" aa_defense ")
        .num(aa_defense)
        .text(" dest ")
        .num(i64::from(dest.x()))
        .text(",")
        .num(i64::from(dest.y()))
        .text(" ops ")
        .num(ops_before - i64::from(budget_left()))
        .log();
    true
}

/// Move the packed MCV to the relocation cell; true while travelling.
pub(crate) fn relocate_move() -> bool {
    let frame = i64::from(frame());
    let dest = Cell(ld(&RELOCATE_CELL));
    let mcv = owned(me(), ty(MCV));
    if mcv.is_none() {
        // MCV not out yet (pack-up in progress) or lost: wait for
        // the selling mission to convert, then deploy. The pack
        // order goes out 450 frames after the trigger and the
        // reverse buildup takes several hundred more.
        gate_inc(14);
        if frame - ld(&RELOCATE_SINCE) > 1800 {
            st(&RELOCATE_CELL, 0);
            Line::new()
                .text("ironmarshal: crisis mcv missing, relocation aborted yards ")
                .num(count_standing(YARD))
                .text(" mcvs ")
                .num(count_standing(MCV))
                .log();
            return false;
        }
        return true;
    }
    // Escort stays with the MCV (guard), reissued periodically; the
    // old whole-army attack-move to the destination left the MCV
    // alone on the road.
    if frame - ld(&RELOCATE_ESCORT_FRAME) >= 300 {
        st(&RELOCATE_ESCORT_FRAME, frame);
        let mut units = [Techno(NO_HANDLE); 96];
        let len = collect_army(&mut units);
        if len > 0 {
            // Pursuit intercept: enemies already on the MCV get an
            // attack-move onto its cell (AA arm included, so Kirovs
            // chasing the MCV fly into the escort); otherwise the
            // whole army guards the MCV and travels with it.
            if get(mcv, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
                if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                    let _ = order_attack_move(&units[..len], cell);
                }
            } else {
                // Escort leads to the destination instead of
                // guarding the MCV: guard clusters the whole army
                // on the MCV cell and blocks its exit (1v3: MCV
                // out at 47,97 hp100, never moved, died in place).
                let _ = order_attack_move(&units[..len], dest);
            }
        }
    }
    // Packed but not running (Logan: yard packed correctly, MCV
    // stood and took fire): track the MCV cell; unchanged for
    // 450 frames while far from dest = escort/body block. Scatter
    // nearby army to a ring and offset-move the MCV.
    if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
        if ld(&MCV_STUCK_CELL) != cell.0 {
            st(&MCV_STUCK_CELL, cell.0);
            st(&MCV_STUCK_SINCE, frame);
        } else if frame - ld(&MCV_STUCK_SINCE) >= if MCV_FAST_ON { 900 } else { 2700 }
            && distance2(cell, dest) > 36
            && cell.x() > 0
            && cell.y() > 0
        {
            st(&MCV_STUCK_SINCE, frame);
            st(&MCV_UNSTICK, ld(&MCV_UNSTICK) + 1);
            let mut units = [Techno(NO_HANDLE); 96];
            let ulen = collect_army(&mut units);
            let offsets = [(10i64, 0i64), (-10, 0), (0, 10), (0, -10)];
            for (i, &unit) in units[..ulen].iter().enumerate() {
                if get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, cell) <= 9)
                {
                    let (dx, dy) = offsets[i % 4];
                    let ring = Cell::at(
                        (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = send_order(me(), &Order::attack_move(&[unit], ring));
                }
            }
            Line::new()
                .text("ironmarshal: crisis mcv unstick count ")
                .num(ld(&MCV_UNSTICK))
                .log();
        }
    }
    let arrived = get(mcv, Prop::Cell)
        .map(Cell)
        .is_ok_and(|cell| distance2(cell, dest) <= 36);
    if arrived || frame - ld(&RELOCATE_SINCE) > 4500 {
        st(&RELOCATE_CELL, 0);
        st(&RELOCATE_ARRIVED_FRAME, frame);
        st(&DEPLOY_TRIES, 0);
        Line::new()
            .text("ironmarshal: crisis mcv arrived, deploying")
            .log();
        return false;
    }
    let _ = send_order(me(), &Order::move_to(&[mcv], dest));
    true
}
