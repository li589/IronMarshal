//! Crisis handling: relocation destination scoring, crisis
//! evaluation, and MCV relocation movement.

use crate::*;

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
            if peak_d2 < 2025 {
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
            let score = peak_d2.min(6400) * 2 + yard_d2 + ally_bonus;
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
    let mut best: Option<(Cell, bool)> = None;
    let mut best_score = i64::MIN;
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
        let score = base + density.min(20) * 30;
        if score > best_score {
            best_score = score;
            best = Some((dest, ally));
        }
    }
    best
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
pub(crate) fn crisis(yard_cell: Cell, frame: i64, army: i64) -> bool {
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
    if enemy_power < 32 && air_power < 32 {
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
    let peak = if ld(&ENEMY_PEAK_FAR_CELL) != 0 {
        Cell(ld(&ENEMY_PEAK_FAR_CELL))
    } else {
        Cell(ld(&ENEMY_PEAK_CELL))
    };
    let enemy_dist = if peak.0 != 0 {
        isqrt(distance2(peak, yard_cell))
    } else {
        20
    };
    let enemy_eta = decision::eta_frames(enemy_dist, 100);
    let reserve_eta = decision::eta_frames(reserve_dist, 100) + ld(&BOTTLENECK_WAIT).max(0) * 15;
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
    // does not defend the yard against Kirovs.
    let mut aa_near = 0i64;
    for &unit in &units[..len] {
        let unit_type = get(unit, Prop::Type).unwrap_or(0);
        if (unit_type == ty(ANTI_AIR).0 || unit_type == ty(INFANTRY2).0)
            && get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, yard_cell) <= 900)
        {
            aa_near += if unit_type == ty(ANTI_AIR).0 { 6 } else { 2 };
        }
    }
    let aa_defense = aa_near + count_standing(AA_DEFENSE) * 10 + count_standing(DEFENSE) * 4;
    let air_crisis =
        decision::air_crisis_relocate(air_near, air_power, aa_defense, frame, ld(&RELOCATIONS));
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
            || (ld(&ENEMY_HOUSES_NEAR) >= 2 && enemy_dist <= 55));
    let doomed = decision::doomed_yard_relocate(
        enemy_power,
        defense_power,
        yard_hp,
        enemy_dist,
        frame,
        ld(&RELOCATIONS),
    );
    let relocate = air_crisis
        || doomed
        || decision::crisis_relocate(
            enemy_power,
            defense_power,
            enemy_eta,
            reserve_eta,
            expected_loss,
            30,
            true,
            frame,
            ld(&RELOCATIONS),
            overwhelmed_home,
            ld(&ENEMY_HOUSES_NEAR) >= 3 && enemy_dist <= 25,
        );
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
            .text("ironmarshal: crisis verdict relocate ")
            .num(i64::from(relocate))
            .text(" air_crisis ")
            .num(i64::from(air_crisis))
            .text(" doomed ")
            .num(i64::from(doomed))
            .text(" defense ")
            .num(defense_power)
            .text(" yard_hp ")
            .num(yard_hp)
            .text(" aa_defense ")
            .num(aa_defense)
            .text(" dest ")
            .num(i64::from(peak.0 != 0))
            .text(" air_evals ")
            .num(ld(&CRISIS_AIR_EVALS))
            .text(" ground_evals ")
            .num(ld(&CRISIS_GROUND_EVALS))
            .text(" enemy_dist ")
            .num(enemy_dist)
            .text(" reserve_dist ")
            .num(reserve_dist)
            .text(" enemy_houses ")
            .num(ld(&ENEMY_HOUSES_NEAR))
            .log();
    }
    // No escort, no pack-up: with almost no army left the MCV
    // travels unescorted and dies on the road, while the standing
    // yard at least keeps producing a defense (disadvantage loop:
    // pack, lose MCV, no economy at all). A doomed yard or one
    // under half HP still packs -- staying is certain death then.
    if relocate && army < 8 && !doomed && yard_hp >= 50 {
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
    // still escapes immediately.
    if ld(&RELOCATIONS) >= 1
        && frame - ld(&RELOCATE_ARRIVED_FRAME) < 9000
        && !doomed
        && yard_hp >= 50
    {
        return false;
    }
    if !relocate || ld(&RELOCATIONS) >= 2 {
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
    if sell_len > 0 && me().order(&Order::sell(&sell_list[..sell_len])).is_ok() {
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
        let _ = me().order(&Order::move_to(&[unit], ring));
    }
    st(&RELOCATE_CELL, dest.0);
    st(&RELOCATE_YARD_SOLD, 0);
    st(&RELOCATE_SINCE, frame);
    st(&RELOCATIONS, ld(&RELOCATIONS) + 1);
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
    let _ = me().order(&Order::move_to(&[mcv], dest));
    true
}
