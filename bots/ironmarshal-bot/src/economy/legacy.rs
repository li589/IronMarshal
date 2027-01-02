//! Economy: build order placement, harvester care, expansion,
//! blocker selling, bridge doctrine, ally aid, congestion adjustment,
//! naval sorties, and unit training queues.

use crate::*;

/// Minimum squared distance from a cell to every standing own
/// yard (one-base-per-area check). i64::MAX when no yard stands.
pub(crate) fn yard_min_dist2(cell: Cell) -> i64 {
    let mut yards = [Techno(NO_HANDLE); 4];
    let ylen = collect(YARD, &mut yards, 0);
    let mut best = i64::MAX;
    for &yard in &yards[..ylen] {
        if let Ok(ycell) = get(yard, Prop::Cell).map(Cell) {
            best = best.min(distance2(cell, ycell));
        }
    }
    best
}

/// Current defense safety cap for this seat (see
/// decision::defense_cap). Stored for the status log.
pub(crate) fn current_defense_cap(yard_cell: Cell) -> i64 {
    let intel_dist = if ld(&INTEL_CELL) != 0 && i64::from(frame()) - ld(&INTEL_FRAME) < 18000 {
        isqrt(distance2(Cell(ld(&INTEL_CELL)), yard_cell))
    } else {
        -1
    };
    let cap = decision::defense_cap(
        ld(&OPEN_NEAREST_START),
        intel_dist,
        ld(&THREAT_NEAR),
        ld(&ENEMY_POWER_NEAR),
        ld(&ENEMY_HOUSES_NEAR),
        i64::from(frame()) - ld(&LAST_THREAT_FRAME),
    );
    // Rush-economy lean defense (Logan: some static defense can
    // be fewer; troops growing dynamically are the defense).
    // Frontline 8->6, contested 4->3, safe stays 2.
    let cap = if DEF_LEAN_ON {
        match cap {
            8 => 6,
            4 => 3,
            other => other,
        }
    } else {
        cap
    };
    st(&DEF_CAP, cap);
    cap
}

// ----------------------------------------------------------------- Build

/// Standing counts in rules-table slot order.
pub(crate) fn standing_array() -> [i64; decision::RULE_SLOTS] {
    let mut standing = [0i64; decision::RULE_SLOTS];
    for (i, v) in standing.iter_mut().enumerate() {
        *v = count_standing(i);
    }
    standing
}

/// Queue a building slot with prerequisite coverage (stage 2):
/// a slot whose prereq chain is missing queues the deepest
/// missing prerequisite instead (counted), never the unreachable
/// slot itself. Returns true when an order was issued.
pub(crate) fn queue_building_checked(slot: usize) -> bool {
    let house = me();
    let mut target = slot;
    if STAGE2_REBUILD_PREREQ_ON && RULES_REDIRECT_ON {
        if let Some(missing) = decision::missing_prereq(slot, ld(&SIDE), &standing_array()) {
            if missing == MCV || ty(missing).is_none() {
                return false;
            }
            st(&REBUILD_PREREQ_SKIPS, ld(&REBUILD_PREREQ_SKIPS) + 1);
            target = missing;
        }
    }
    if ty(target).is_none() {
        return false;
    }
    let busy = if target == DEFENSE || target == AA_DEFENSE {
        get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
    } else {
        get(house, Prop::Factory_Building_Queued).unwrap_or(0)
    };
    if busy != 0 {
        return false;
    }
    if send_order(house, &Order::queue_production(ty(target))).is_ok() {
        if target == LAB && ld(&ALLY_SEEN_MAX) == 0 {
            st(&LAB_QUEUED, ld(&LAB_QUEUED) + 1);
            st(&LAB_QUEUE_FRAME, i64::from(frame()));
        }
        return true;
    }
    false
}

pub(crate) fn build(yard_cell: Cell) {
    let house = me();
    // Defense structures have their own factory queue (M5f root cause:
    // a ready defense was never placed, its queue stayed full, and
    // every later defense queue attempt was refused asynchronously).
    if get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0 {
        let product = TypeRef(get(house, Prop::Factory_Defense_Type).unwrap_or(0));
        place(product, yard_cell);
        return;
    }
    if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0 {
        let product = TypeRef(get(house, Prop::Factory_Building_Type).unwrap_or(0));
        place(product, yard_cell);
        return;
    }
    // Disadvantage-loop breaker (amazon seed7: refineries lost,
    // money 2, a queued building stalls paying forever and blocks
    // the refinery rebuild -- economy dead for 30000 frames).
    // Sell a surplus war factory to fund the refinery.
    if count_standing(REFINERY) == 0
        && count_standing(YARD) == 1
        && ld(&THREAT_NEAR) < 6
        && i64::from(frame()) > 6000
        && get(house, Prop::Money).unwrap_or(0) < 1000
        && (count_standing(WAR_FACTORY) >= 2
            || count_standing(RADAR) >= 1
            || count_standing(BARRACKS) >= 1
            || count_standing(POWER) >= 2)
    {
        // The stalled queue eats each refund, so keep selling
        // non-essentials until the refinery can be queued.
        let slot = if count_standing(WAR_FACTORY) >= 2 {
            WAR_FACTORY
        } else if count_standing(RADAR) >= 1 {
            RADAR
        } else if count_standing(BARRACKS) >= 1 {
            BARRACKS
        } else {
            POWER
        };
        let mut factories = [Techno(NO_HANDLE); 4];
        let flen = collect(slot, &mut factories, 0);
        if flen >= 1 && send_order(house, &Order::sell(&[factories[flen - 1]])).is_ok() {
            Line::new()
                .text("ironmarshal: sell surplus war factory to rebuild refinery")
                .log();
            return;
        }
    }
    // Low power jumps the build order.
    if get(house, Prop::LowPower).unwrap_or(0) != 0
        && count_standing(POWER) < 6
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
    {
        let _ = send_order(house, &Order::queue_production(ty(POWER)));
        return;
    }
    // Opening close-start branch: nearest enemy start <= 52 cells
    // means contact comes early -- one static defense ahead of the
    // normal order once barracks+refinery stand (throttled: a
    // prerequisite refusal must not spam the queue).
    if OPEN_CLOSE_ON
        && tier().playbook
        && ld(&OPEN_CLOSE) == 1
        && count_standing(DEFENSE) == 0
        && count_standing(BARRACKS) > 0
        && count_standing(REFINERY) > 0
        // Tesla/prism prerequisites include radar: queueing before
        // it stands only draws async prerequisite refusals and
        // blocks that visit's building queue (amazon probe).
        && (ld(&SIDE) == 2 || count_standing(RADAR) > 0)
        && (ld(&THREAT_NEAR) > 0 || ld(&ENEMY_POWER_NEAR) > 0 || i64::from(frame()) > 9000)
        && get(house, Prop::Factory_Defense_Queued).unwrap_or(0) == 0
        && get(house, Prop::Money).unwrap_or(0) >= 600
        && ld(&OPEN_BUNKER_QUEUED) == 0
        && i64::from(frame()) < 15000
        && i64::from(frame()) - ld(&OPEN_BUNKER_FRAME) >= 1800
    {
        st(&OPEN_BUNKER_FRAME, i64::from(frame()));
        st(&OPEN_BUNKER_QUEUED, 1);
        if send_order(house, &Order::queue_production(ty(DEFENSE))).is_ok() {
            Line::new()
                .text("ironmarshal: opening close-start defense queued")
                .log();
            return;
        }
    }
    // Stage 2 A3: depot insurance success counter (standing edge).
    {
        let depot_now = count_standing(DEPOT);
        if depot_now > ld(&DEPOT_STANDING_PREV) && ld(&DEPOT_INSURANCE_QUEUED) > 0 {
            st(&DEPOT_INSURANCE_BUILT, ld(&DEPOT_INSURANCE_BUILT) + 1);
        }
        st(&DEPOT_STANDING_PREV, depot_now);
    }
    // Crisis-survival rebuild: for a while after a relocation
    // arrival (18000 frames: deploy itself can eat ~3000 of the
    // window before the yard stands), the new site gets power ->
    // refinery -> AA defense
    // -> barracks -> war factory by near-yard counts, ahead of the
    // normal order (old-site survivors otherwise satisfy every
    // target and the new yard stands naked under the next wave).
    if ld(&RELOCATIONS) > 0 && i64::from(frame()) - ld(&RELOCATE_ARRIVED_FRAME) < 18000 {
        let air_threat = i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 12000;
        // Allied lab chain (allied-lab round): radar dies in the
        // first relocation and the rebuild list never restored
        // it, so GATECH (radar prerequisite) never stood and
        // Prism/Mirage stayed 0 all match. Allied rebuild adds
        // radar -> lab after war factory.
        // Lab-survival: Allied lab was queued at 20611 in the
        // brutal cell but the second relocation packed the yard
        // before it stood, and at the new site refinery-2 /
        // barracks queued ahead of radar/lab while 7791 credits
        // sat idle -- lab never stood, Prism/Mirage 0 all match.
        // Allied rebuild now restores power -> refinery -> radar
        // -> lab before the second refinery / war factory.
        let allied = ld(&SIDE) == 1;
        let rebuild: [(usize, i64); 9] =
            if allied && ld(&ALLY_SEEN_MAX) == 0 && ld(&RELOCATIONS) >= 3 {
                // MCV-completion: after the forced third pack the new
                // site rebuilt refineries while barracks/war factory
                // never stood and the yard died again ~30316 with
                // 7050 credits idle. Production first, economy second.
                [
                    (POWER, 2),
                    (BARRACKS, 1),
                    (DEFENSE, 2),
                    (WAR_FACTORY, 1),
                    (REFINERY, 2),
                    (AA_DEFENSE, 2),
                    (RADAR, 1),
                    (LAB, 1),
                    (DEPOT, 1),
                ]
            } else if LAB_FIRST_ON && allied {
                [
                    (POWER, 1),
                    (REFINERY, 1),
                    (AA_DEFENSE, if air_threat { 2 } else { 0 }),
                    (BARRACKS, 1),
                    (RADAR, 1),
                    (LAB, 1),
                    (DEPOT, 0),
                    (WAR_FACTORY, 2),
                    (REFINERY, 2),
                ]
            } else {
                [
                    (POWER, 1),
                    (REFINERY, 2),
                    (AA_DEFENSE, if air_threat { 2 } else { 0 }),
                    (BARRACKS, 1),
                    (RADAR, if allied { 1 } else { 0 }),
                    (LAB, if allied { 1 } else { 0 }),
                    // Rules round: depot AFTER lab in rebuild (depot
                    // before lab ablated Allied defeated 33399 twice).
                    (DEPOT, if allied && REBUILD_DEPOT_ON { 1 } else { 0 }),
                    // Zombie round: depot never stood in the Allied
                    // brutal cell (build order puts it after the lab,
                    // crisis rebuild never listed it), so when the
                    // yard died no replacement MCV could ever queue
                    // (MCV prerequisite war+depot) and zombie recovery
                    // had no route back. Rebuild restores depot after
                    // the lab, before the second war factory.
                    (WAR_FACTORY, 2),
                    (REFINERY, 2),
                ]
            };
        // Rules round depot insurance inside rebuild: once the lab
        // stands near the yard, queue depot next even if earlier
        // rebuild entries (refinery2/barracks) are still unsatisfied
        // -- the sequential loop breaks on them and depot (after
        // lab in the list) is never reached, which is exactly how
        // the Allied seat ended zombie with depot 0. Depot before
        // lab ablated harmful (33399), so lab-standing is the gate.
        if allied
            && REBUILD_DEPOT_ON
            && DEPOT_PREEMPT_ON
            && ld(&RELOCATIONS) >= 2
            && ld(&DEPOT_INSURANCE_QUEUED) == 0
            && count_standing(LAB) >= 1
            && count_standing(DEPOT) == 0
            && get(house, Prop::Factory_Building_Queued).unwrap_or(0) != 0
        {
            for _ in 0..3 {
                for cancel_slot in [POWER, REFINERY, BARRACKS, RADAR, WAR_FACTORY] {
                    if !ty(cancel_slot).is_none() {
                        let _ = send_order(house, &Order::cancel_production(ty(cancel_slot)));
                    }
                }
            }
            if send_order(house, &Order::queue_production(ty(DEPOT))).is_ok() {
                st(&DEPOT_INSURANCE_QUEUED, ld(&DEPOT_INSURANCE_QUEUED) + 1);
                Line::new()
                    .text("ironmarshal: depot preempt queued frame ")
                    .num(i64::from(frame()))
                    .log();
                return;
            }
        }
        if allied
            && REBUILD_DEPOT_ON
            && count_standing(LAB) >= 1
            && count_standing(DEPOT) == 0
            && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
            && send_order(house, &Order::queue_production(ty(DEPOT))).is_ok()
        {
            st(&DEPOT_INSURANCE_QUEUED, ld(&DEPOT_INSURANCE_QUEUED) + 1);
            Line::new()
                .text("ironmarshal: depot insurance queued (rebuild) n=")
                .num(ld(&DEPOT_INSURANCE_QUEUED))
                .log();
            return;
        }
        for (slot, target) in rebuild {
            if target == 0 || ty(slot).is_none() || count_near(slot, yard_cell) >= target {
                continue;
            }
            let busy = if slot == AA_DEFENSE {
                get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
            } else {
                get(house, Prop::Factory_Building_Queued).unwrap_or(0)
            };
            // AA defense needs radar standing; without it the queue
            // order is refused asynchronously every visit and blocks
            // barracks/war-factory rebuild behind it (seed13 slot 22
            // spam, 15879 credits idle). Throttle repeat attempts of
            // the same slot for the same reason.
            if slot == AA_DEFENSE && count_standing(RADAR) == 0 {
                continue;
            }
            // Stage 2 A4: rebuild entries whose prerequisite chain
            // is missing (e.g. DEFENSE before RADAR in the
            // third-site list) queue the missing prerequisite
            // instead of async-refusing forever.
            if STAGE2_REBUILD_PREREQ_ON {
                if let Some(missing) = decision::missing_prereq(slot, ld(&SIDE), &standing_array())
                {
                    if missing != MCV
                        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
                        && get(house, Prop::Money).unwrap_or(0) >= 600
                    {
                        st(&REBUILD_SLOT, missing as i64);
                        st(&REBUILD_FRAME, i64::from(frame()));
                        if queue_building_checked(slot) {
                            Line::new()
                                .text("ironmarshal: rebuild prereq slot ")
                                .num(slot as i64)
                                .text(" -> ")
                                .num(missing as i64)
                                .text(" skips ")
                                .num(ld(&REBUILD_PREREQ_SKIPS))
                                .log();
                        }
                        return;
                    }
                    st(&REBUILD_PREREQ_SKIPS, ld(&REBUILD_PREREQ_SKIPS) + 1);
                    continue;
                }
            }
            if ld(&REBUILD_SLOT) == slot as i64 && i64::from(frame()) - ld(&REBUILD_FRAME) < 900 {
                // Wait for this slot, do not fall through to the
                // next one: alternating power/refinery queue
                // orders every visit switch the building queue
                // and reset production progress, so nothing ever
                // completes (Death1 seat3: 62 refinery + 52
                // barracks + 16 power queue logs, money ~9600
                // idle, pow/bar/ref/war all 0 for 3000+ frames --
                // the disadvantage loop). One building at a time,
                // in priority order: power, refinery, then troops.
                break;
            }
            // Single-deep only, for the same reason: a second
            // queue order while one building is in production
            // switches/resets it instead of lining up behind it.
            let money = get(house, Prop::Money).unwrap_or(0);
            if busy == 0 && money >= 600 {
                st(&REBUILD_SLOT, slot as i64);
                st(&REBUILD_FRAME, i64::from(frame()));
                if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
                    if slot == LAB && ld(&ALLY_SEEN_MAX) == 0 {
                        st(&LAB_QUEUED, ld(&LAB_QUEUED) + 1);
                        st(&LAB_QUEUE_FRAME, i64::from(frame()));
                    }
                    Line::new()
                        .text("ironmarshal: crisis rebuild queue slot ")
                        .num(slot as i64)
                        .log();
                }
                return;
            }
            break;
        }
    }
    // Expansion follow-up anchor: a second yard used to stand
    // naked -- global counts were satisfied at home, so no power
    // or defense was queued for it and place() anchored to the
    // home yard. Queue its own power + 2 defenses.
    if count_standing(YARD) >= 2 {
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(YARD, &mut yards, 0);
        let mut expansion = yard_cell;
        let mut best_d2 = 0i64;
        for &yard in &yards[..ylen] {
            if let Ok(cell) = get(yard, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 > best_d2 {
                    best_d2 = d2;
                    expansion = cell;
                }
            }
        }
        if best_d2 > 400 {
            let money = get(house, Prop::Money).unwrap_or(0);
            if count_near(POWER, expansion) < 1
                && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
                && money >= 600
                && send_order(house, &Order::queue_production(ty(POWER))).is_ok()
            {
                Line::new()
                    .text("ironmarshal: expansion anchor power queued")
                    .log();
                return;
            }
            // Frontline expansion site gets a third tower;
            // interior/safe sites keep two (safety grading).
            let frontier = DEF_TIER_ON
                && (ld(&THREAT_NEAR) > 0
                    || ld(&ENEMY_POWER_NEAR) > 0
                    || (ld(&OPEN_NEAREST_START) > 0 && ld(&OPEN_NEAREST_START) <= 40)
                    || (ld(&INTEL_CELL) != 0
                        && distance2(Cell(ld(&INTEL_CELL)), expansion)
                            < distance2(Cell(ld(&INTEL_CELL)), yard_cell)));
            let anchor_def_target = if frontier { 3 } else { 2 };
            if count_near(DEFENSE, expansion) < anchor_def_target
                && (ld(&SIDE) == 2 || count_standing(RADAR) > 0)
                && get(house, Prop::Factory_Defense_Queued).unwrap_or(0) == 0
                && money >= 1000
                && send_order(house, &Order::queue_production(ty(DEFENSE))).is_ok()
            {
                if count_near(DEFENSE, expansion) >= 2 {
                    st(&DEF_FRONTIER_ANCHOR, ld(&DEF_FRONTIER_ANCHOR) + 1);
                }
                Line::new()
                    .text("ironmarshal: expansion anchor defense queued")
                    .log();
                return;
            }
        }
    }
    // Stage-5 gate audit: why the shipyard never queues on
    // water maps (BayOPigs shiprej stayed 0, shipyard 0).
    if tier().playbook
        && !ty(SHIPYARD).is_none()
        && count_standing(RADAR) > 0
        && count_standing(SHIPYARD) == 0
    {
        if i64::from(frame()) < 28500 {
            st(&S5_SHIP_BLK_FRAME, ld(&S5_SHIP_BLK_FRAME) + 1);
        } else if count_standing(REFINERY) < 3 {
            st(&S5_SHIP_BLK_REF, ld(&S5_SHIP_BLK_REF) + 1);
        } else if get(house, Prop::Money).unwrap_or(0) < 1000 {
            st(&S5_SHIP_BLK_MONEY, ld(&S5_SHIP_BLK_MONEY) + 1);
        }
    }
    // Playtest navy: waterside maps get a shipyard after radar.
    // Water = seen cells passable to float movement near the yard.
    if tier().playbook
        && !ty(SHIPYARD).is_none()
        && count_standing(RADAR) > 0
        && count_standing(SHIPYARD) == 0
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
        && count_standing(REFINERY) >= 3
        // Late enough not to starve expansion/lab: queuing at
        // ~13000 (first money>=1000 alignment) cost amazon
        // 28->22 buildings and BayOPigs its expansion yard.
        && i64::from(frame()) >= 28500
        // Money is pinned near zero once production runs (amazon /
        // BayOPigs status lines: 0-1500 after radar+3 refineries),
        // so the old 5000 gate made the shipyard dead code on every
        // waterside map. 1000 matches the building's own cost scale;
        // the queue pays over build time like other buildings.
        && (!NAVY_USE_ON || get(house, Prop::Money).unwrap_or(0) >= 0)
    {
        let frame = i64::from(frame());
        if frame - ld(&WATER_CHECK_FRAME) >= 1800 {
            st(&WATER_CHECK_FRAME, frame);
            let mut find = Find::cells()
                .near(yard_cell, 28 * 256)
                .seen_by(me())
                .where_prop(Prop::Passable_Float, Op::Eq, 1);
            // Connectivity proxy (Logan: shipyard inside a bridge
            // pocket, ships could not leave): a trapped pond has
            // few float cells and none far away. Require many
            // float cells including a far ring, i.e. open water
            // the fleet can actually sail out into.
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
            if send_order(house, &Order::queue_production(ty(SHIPYARD))).is_ok() {
                Line::new()
                    .text("ironmarshal: shipyard queued water ")
                    .num(ld(&WATER_NEAR))
                    .log();
                return;
            }
        }
    }
    // Superweapon buildings after the lab, economy established
    // (refineries >= 3), money gate low: production cost is paid over build time and
    // the bot pins credits near zero, so a rich gate never fires
    // (90k amazon probe: money < 2000 at every status line).
    // Playbook tiers only: the easy tier neither builds nor fires.
    // Late-game gate: queuing a 2500-credit super building at
    // lab time stalls the building queue for tens of thousands
    // of frames (amazon seed13 defeated, seed1 spent 76820 ->
    // 52649). Superweapons are a late-game lever; start them
    // once the economy/army can absorb the queue time. Expert
    // tier starts earlier (15000): its whole point is the full
    // playbook, and a normal-tier 33000 start never finished
    // paying for the building in the 90k amazon probe (queued
    // 52651, money pinned at 0, super1/2 stayed 0/0). No money/
    // army gate on retries: a single queued attempt can be
    // refused asynchronously, and money>=800/army>=18 rarely
    // re-align for the retry (expert 90k probe: one attempt at
    // 16771, never landed). Frame+lab+refinery is the gate.
    // 4v4: team seats are crushed before the normal-tier 33000
    // frame gate + refinery>=3 ever align (swq 0, sw_launches 0,
    // enemy buildings_lost ~0 in Death1/7). Team-early variant:
    // frame>=18000, refineries>=2, offensive slot only.
    let sw_team_early = SW_TEAM_EARLY_ON && ld(&ALLY_SEEN_MAX) > 0;
    if tier().playbook
        && i64::from(frame())
            >= if sw_team_early {
                18000
            } else if ld(&TIER) >= 2 {
                15000
            } else {
                33000
            }
        && count_standing(LAB) > 0
        && count_standing(REFINERY) >= if sw_team_early { 2 } else { 3 }
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
    {
        // Throttle attempts: Factory_Building_Queued reads 0 while
        // the super building itself is in production, so an
        // unthrottled check re-queues it every visit and spams
        // async QUEUE_FULL refusals (90k probe).
        if i64::from(frame()) - ld(&SW_QUEUE_FRAME) < 1800 {
            // fall through to the normal build order
        } else {
            for slot in if sw_team_early && i64::from(frame()) < 33000 {
                [SUPER1, SUPER1]
            } else {
                [SUPER1, SUPER2]
            } {
                if !ty(slot).is_none() && count_standing(slot) == 0 {
                    st(&SW_QUEUE_FRAME, i64::from(frame()));
                    if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
                        st(&SW_BUILDING_QUEUED, ld(&SW_BUILDING_QUEUED) + 1);
                        Line::new()
                            .text("ironmarshal: superweapon building queued slot ")
                            .num(slot as i64)
                            .log();
                        return;
                    }
                    break;
                }
            }
        }
    }
    // Combined arms: AA defense structures only when remembered
    // enemy air is real (bench ablation: unconditional AA cannons
    // delayed lab/economy and lost the amazon cell; Kirov groups in
    // live 4v4 are exactly the remembered-air case).
    // AA gun cap stays 2: a hard cap of one ablated Death1
    // 60000 two-alive -> 43794 all-defeated, and the
    // conditional cap (1 once AA troops >= 4) still cost
    // Death1 -> 49274 with the bypass ablated innocent
    // (identical with bypass off). The kept AA delta is the
    // floor bypass below; gun skips are counted at the cap.
    let aa_gun_cap = 2;
    if tier().playbook
        && !ty(AA_DEFENSE).is_none()
        && count_standing(RADAR) > 0
        && i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 9000
        && ld(&AIR_INTEL_COUNT) >= 4
        && get(house, Prop::Factory_Defense_Queued).unwrap_or(0) == 0
        && get(house, Prop::Money).unwrap_or(0) >= 1500
    {
        if count_standing(AA_DEFENSE) < aa_gun_cap {
            let _ = send_order(house, &Order::queue_production(ty(AA_DEFENSE)));
            return;
        }
        st(&AA_GUN_SKIPS, ld(&AA_GUN_SKIPS) + 1);
    }
    // Depot/MCV insurance (rules round): MCV prerequisite is
    // war+depot (decision::prereqs_of); if the yard dies with no
    // depot standing, no replacement MCV can ever queue and the
    // seat is a zombie with no route back. Queue the depot from
    // surplus (money/army gates in decision::depot_insurance_wanted)
    // ahead of the build order, which puts it after the lab.
    // 4v4: depot is the MCV/expansion prerequisite and seats
    // die yardless with depot 0 (zombie anchors Death1). Team
    // variant queues it from frame 12000 at lower money/army.
    let depot_team_early = DEPOT_TEAM_EARLY_ON
        && ld(&ALLY_SEEN_MAX) > 0
        && ld(&SIDE) != 2
        && count_standing(YARD) >= 1
        && count_standing(WAR_FACTORY) >= 1
        && count_standing(DEPOT) == 0
        && count_standing(MCV) == 0
        && count_standing(REFINERY) >= 2
        && i64::from(frame()) >= 12000
        && get(house, Prop::Money).unwrap_or(0) >= 600
        && army_size() >= 8
        && mode() != Mode::Defend;
    if DEPOT_INSURANCE_ON
        && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
        && (depot_team_early
            || decision::depot_insurance_wanted(
                ld(&SIDE),
                count_standing(YARD),
                count_standing(WAR_FACTORY),
                count_standing(DEPOT),
                count_standing(MCV),
                count_standing(REFINERY),
                if STAGE2_DEPOT_RELAX_ON {
                    count_standing(LAB)
                } else {
                    0
                },
                i64::from(frame()),
                get(house, Prop::Money).unwrap_or(0),
                army_size(),
                mode() == Mode::Defend,
            ))
        && send_order(house, &Order::queue_production(ty(DEPOT))).is_ok()
    {
        st(&DEPOT_INSURANCE_QUEUED, ld(&DEPOT_INSURANCE_QUEUED) + 1);
        Line::new()
            .text("ironmarshal: depot insurance queued n=")
            .num(ld(&DEPOT_INSURANCE_QUEUED))
            .log();
        return;
    }
    let order = build_order();
    let mut counts = [0i64; 19];
    let mut targets = [0i64; 19];
    for (i, &(slot, target)) in order.iter().enumerate() {
        counts[i] = count_standing(slot);
        targets[i] = target;
    }
    let frame = i64::from(frame());
    let mut entry = decision::next_build(&counts, &targets);
    // Skip an entry whose prerequisites are not met yet (queue keeps
    // being refused): try the next unsatisfied entry for a while.
    if entry == Some(ld(&SKIP_ENTRY) as usize) && frame < ld(&SKIP_UNTIL) {
        entry = (0..order.len()).find(|&i| i as i64 != ld(&SKIP_ENTRY) && counts[i] < targets[i]);
    }
    let Some(entry) = entry else {
        // Build order exhausted: convert surplus money into more
        // economy/production instead of letting it sit.
        let kind = tier().surplus_build(
            get(house, Prop::Money).unwrap_or(0),
            count_standing(REFINERY),
            count_standing(WAR_FACTORY),
            count_standing(DEFENSE),
            if DEF_TIER_ON {
                current_defense_cap(yard_cell)
            } else {
                10
            },
        );
        let slot = match kind {
            1 => REFINERY,
            2 => WAR_FACTORY,
            3 => BARRACKS,
            4 => DEFENSE,
            5 => POWER,
            _ => return,
        };
        if slot == POWER {
            let margin = get(house, Prop::PowerOutput).unwrap_or(0)
                - get(house, Prop::PowerDrain).unwrap_or(0);
            if !decision::power_plant_wanted(false, margin, count_standing(POWER)) {
                return;
            }
        }
        let busy = if slot == DEFENSE || slot == AA_DEFENSE {
            get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
        } else {
            get(house, Prop::Factory_Building_Queued).unwrap_or(0)
        };
        if busy == 0 {
            let _ = send_order(house, &Order::queue_production(ty(slot)));
        }
        return;
    };
    let (slot, slot_target) = order[entry];
    // Safety grading: a safe/contested seat stops queueing
    // static defense at its cap and moves to the next building
    // (economy/production, i.e. troops) instead. Frontline
    // seats keep the full build-order targets.
    if DEF_TIER_ON && slot == DEFENSE && counts[entry] >= current_defense_cap(yard_cell) {
        st(&DEF_CAP_SKIPS, ld(&DEF_CAP_SKIPS) + 1);
        if DEF_LEAN_ON {
            st(&S6_DEF_LEAN_SKIP, ld(&S6_DEF_LEAN_SKIP) + 1);
        }
        if let Some(next) =
            (entry + 1..order.len()).find(|&i| counts[i] < targets[i] && order[i].0 != DEFENSE)
        {
            let (nslot, _) = order[next];
            let nbusy = if nslot == DEFENSE || nslot == AA_DEFENSE {
                get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
            } else {
                get(house, Prop::Factory_Building_Queued).unwrap_or(0)
            };
            if nbusy == 0 {
                let _ = send_order(house, &Order::queue_production(ty(nslot)));
            }
        }
        return;
    }
    // Playtest: power plants were overbuilt. Above the margin cap the
    // POWER entry is skipped (low power still jumps the order above).
    if slot == POWER {
        let margin =
            get(house, Prop::PowerOutput).unwrap_or(0) - get(house, Prop::PowerDrain).unwrap_or(0);
        if !decision::power_plant_wanted(
            get(house, Prop::LowPower).unwrap_or(0) != 0,
            margin,
            counts[entry],
        ) {
            if let Some(next) =
                (entry + 1..order.len()).find(|&i| counts[i] < targets[i] && order[i].0 != POWER)
            {
                let (nslot, _) = order[next];
                let nbusy = if nslot == DEFENSE || nslot == AA_DEFENSE {
                    get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
                } else {
                    get(house, Prop::Factory_Building_Queued).unwrap_or(0)
                };
                if nbusy == 0 {
                    let _ = send_order(house, &Order::queue_production(ty(nslot)));
                }
            }
            return;
        }
    }
    // Bot-hardening rebuild guard: lab/radar/third-plus production
    // waits while the army is below fighting strength and money is
    // tight, so a lost wave can be rebuilt instead of watching a
    // lab finish over an empty base.
    let essential = matches!(slot, POWER | DEFENSE | AA_DEFENSE)
        || (matches!(slot, BARRACKS | REFINERY | WAR_FACTORY) && slot_target <= 2);
    // While saving for the expansion MCV, non-essential buildings
    // also wait -- otherwise the build queue drains the fund the
    // combat-queue cap is trying to pile up.
    if !essential
        && decision::expansion_saving(
            frame,
            get(house, Prop::Money).unwrap_or(0),
            count_standing(REFINERY),
            army_size(),
            count_standing(YARD),
            count_standing(MCV),
            mode() == Mode::Defend,
            count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
        )
    {
        return;
    }
    if !decision::building_queue_allowed(
        essential,
        army_size(),
        get(house, Prop::Money).unwrap_or(0),
        frame,
    ) {
        return;
    }
    let busy = if slot == DEFENSE || slot == AA_DEFENSE {
        get(house, Prop::Factory_Defense_Queued).unwrap_or(0)
    } else {
        get(house, Prop::Factory_Building_Queued).unwrap_or(0)
    };
    if busy != 0 {
        return;
    }
    // Rules-table redirect: never queue a slot whose prerequisite
    // chain is missing (the order is refused asynchronously and
    // the watchdog burns ~2700 frames discovering it). Queue the
    // deepest missing prerequisite instead.
    if RULES_REDIRECT_ON {
        let mut standing = [0i64; decision::RULE_SLOTS];
        for (i, v) in standing.iter_mut().enumerate() {
            *v = count_standing(i);
        }
        if let Some(missing) = decision::missing_prereq(slot, ld(&SIDE), &standing) {
            if missing != MCV
                && get(house, Prop::Factory_Building_Queued).unwrap_or(0) == 0
                && !ty(missing).is_none()
                && get(house, Prop::Money).unwrap_or(0) >= 600
                && send_order(house, &Order::queue_production(ty(missing))).is_ok()
            {
                st(&RULE_REDIRECTS, ld(&RULE_REDIRECTS) + 1);
                if ld(&RULE_REDIRECTS) <= 5 || ld(&RULE_REDIRECTS) % 20 == 0 {
                    Line::new()
                        .text("ironmarshal: rule redirect slot ")
                        .num(slot as i64)
                        .text(" -> prereq ")
                        .num(missing as i64)
                        .text(" n=")
                        .num(ld(&RULE_REDIRECTS))
                        .log();
                }
                return;
            }
        }
    }
    // Watchdog: queue_production is accepted synchronously but refused
    // asynchronously (prerequisite), so the refusal streak below never
    // fires and one entry can stall the whole build order (M5f root
    // cause: defense before lab, buildings stuck at 9). If the same
    // entry was queued a while ago and nothing is queued/ready, count
    // a failed attempt; after a few, skip the entry and move on.
    if ld(&QUEUE_ENTRY) == entry as i64
        && frame - ld(&QUEUE_FRAME) >= 90
        && get(house, Prop::Money).unwrap_or(0) >= 2000
    {
        let tries = ld(&QUEUE_TRIES) + 1;
        st(&QUEUE_TRIES, tries);
        st(&QUEUE_FRAME, frame);
        if tries >= 3 {
            st(&SKIP_ENTRY, entry as i64);
            st(&SKIP_UNTIL, frame + 1800);
            st(&QUEUE_TRIES, 0);
            st(&QUEUE_ENTRY, -1);
            Line::new()
                .text("ironmarshal: build watchdog skipping entry ")
                .num(entry as i64)
                .text(" refused ")
                .num(ld(&QUEUE_REFUSED))
                .log();
            return;
        }
    }
    if send_order(house, &Order::queue_production(ty(slot))).is_ok() {
        if slot == LAB && ld(&ALLY_SEEN_MAX) == 0 {
            st(&LAB_QUEUED, ld(&LAB_QUEUED) + 1);
            st(&LAB_QUEUE_FRAME, frame);
        }
        if ld(&QUEUE_ENTRY) != entry as i64 {
            st(&QUEUE_ENTRY, entry as i64);
            st(&QUEUE_TRIES, 0);
            st(&QUEUE_FRAME, frame);
        }
        return;
    }
    // Refused (money or prerequisite). Money resolves itself; a long
    // refusal streak on one entry means prerequisite: skip it briefly.
    if ld(&QUEUE_ENTRY) != entry as i64 {
        st(&QUEUE_ENTRY, entry as i64);
        st(&QUEUE_TRIES, 0);
    }
    let tries = ld(&QUEUE_TRIES) + 1;
    st(&QUEUE_TRIES, tries);
    if tries >= 20 && get(house, Prop::Money).unwrap_or(0) >= 2000 {
        st(&SKIP_ENTRY, entry as i64);
        st(&SKIP_UNTIL, frame + 900);
        st(&QUEUE_TRIES, 0);
        Line::new()
            .text("ironmarshal: skipping build entry ")
            .num(entry as i64)
            .log();
    }
}

pub(crate) fn place(building: TypeRef, yard_cell: Cell) {
    let _ = place_ex(building, yard_cell, false);
}

/// Places a ready building and returns the chosen cell (Cell(0) when no
/// candidate was sent). `resell` places a temporary refinery beside the yard
/// instead of anchoring it to the ore patch.
pub(crate) fn place_ex(building: TypeRef, yard_cell: Cell, resell: bool) -> Cell {
    // Refineries anchor to the nearest seen ore patch (expansion
    // utility: ore first, then distance); everything else rings the yard.
    // With an expansion yard standing, new refineries anchor to
    // the expansion field (farthest yard from home), not home ore.
    let refinery_anchor_yard = if building.0 == ty(REFINERY).0 && count_standing(YARD) >= 2 {
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(YARD, &mut yards, 0);
        let mut best_yard = yard_cell;
        let mut best_d2 = 0i64;
        for &yard in &yards[..ylen] {
            if let Ok(cell) = get(yard, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 > best_d2 {
                    best_d2 = d2;
                    best_yard = cell;
                }
            }
        }
        best_yard
    } else {
        yard_cell
    };
    let anchor = if building.0 == ty(REFINERY).0 && !resell {
        nearest_ore(refinery_anchor_yard).unwrap_or(refinery_anchor_yard)
    } else if (building.0 == ty(DEFENSE).0
        || building.0 == ty(AA_DEFENSE).0
        || building.0 == ty(POWER).0)
        && count_standing(YARD) >= 2
    {
        let slot = if building.0 == ty(POWER).0 {
            POWER
        } else if building.0 == ty(AA_DEFENSE).0 {
            AA_DEFENSE
        } else {
            DEFENSE
        };
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(YARD, &mut yards, 0);
        let mut best_yard = yard_cell;
        let mut best_near = i64::MAX;
        // Safety grading for towers: the frontier yard (farthest
        // from home) may hold 4 nearby, an interior yard only 2;
        // prefer an eligible frontier yard over balancing towers
        // evenly across safe ground. AA/power keep balancing.
        let mut frontier_yard = yard_cell;
        let mut frontier_d2 = 0i64;
        for &yard in &yards[..ylen] {
            if let Ok(cell) = get(yard, Prop::Cell).map(Cell) {
                let d2 = distance2(cell, yard_cell);
                if d2 > frontier_d2 {
                    frontier_d2 = d2;
                    frontier_yard = cell;
                }
            }
        }
        let graded = DEF_TIER_ON && slot == DEFENSE && frontier_d2 > 400;
        if graded && count_near(DEFENSE, frontier_yard) < 4 {
            frontier_yard
        } else {
            for &yard in &yards[..ylen] {
                if let Ok(cell) = get(yard, Prop::Cell).map(Cell) {
                    let near = count_near(slot, cell);
                    if graded && cell.0 != frontier_yard.0 && near >= 2 {
                        continue;
                    }
                    if near < best_near {
                        best_near = near;
                        best_yard = cell;
                    }
                }
            }
            best_yard
        }
    } else {
        yard_cell
    };
    // Playtest: buildings packed so tight one superweapon wiped the
    // block, and new buildings sealed production/refinery exits.
    // Wider ring + spacing penalty + exit-corridor penalty (soft:
    // a cramped start can still place, just not by preference).
    let mut own_cells = [0i64; 64];
    let mut own_prod = [0i64; 24];
    let mut wf_cells = [0i64; 8];
    let (mut own_len, mut prod_len, mut wf_len) = (0usize, 0usize, 0usize);
    for slot in [
        POWER,
        BARRACKS,
        REFINERY,
        WAR_FACTORY,
        RADAR,
        LAB,
        DEFENSE,
        AA_DEFENSE,
        YARD,
    ] {
        let mut buf = [Techno(NO_HANDLE); 16];
        let n = collect(slot, &mut buf, 0);
        for &b in &buf[..n] {
            if let Ok(cell) = get(b, Prop::Cell).map(Cell) {
                if own_len < own_cells.len() {
                    own_cells[own_len] = cell.0;
                    own_len += 1;
                }
                if matches!(slot, BARRACKS | REFINERY | WAR_FACTORY) && prod_len < own_prod.len() {
                    own_prod[prod_len] = cell.0;
                    prod_len += 1;
                }
                if slot == WAR_FACTORY && wf_len < wf_cells.len() {
                    wf_cells[wf_len] = cell.0;
                    wf_len += 1;
                }
            }
        }
    }
    // Shipyard placement: the queue gate proves open water exists
    // near the yard, but ring scoring could still drop the yard
    // in a bridge pocket on the other side. Collect far float
    // cells (>20 from the yard) once and score candidates by
    // distance to that open water, so the fleet can sail out.
    let placing_shipyard = building.0 == ty(SHIPYARD).0 && !ty(SHIPYARD).is_none();
    let mut far_water = [0i64; 32];
    let mut far_water_len = 0usize;
    if placing_shipyard {
        let mut find = Find::cells()
            .near(yard_cell, 28 * 256)
            .seen_by(me())
            .where_prop(Prop::Passable_Float, Op::Eq, 1);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if distance2(Cell(raw), yard_cell) > 400 && far_water_len < far_water.len() {
                    far_water[far_water_len] = raw;
                    far_water_len += 1;
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
    let placing_prod = building.0 == ty(BARRACKS).0
        || building.0 == ty(REFINERY).0
        || building.0 == ty(WAR_FACTORY).0;
    let target = 36 + 12 * ld(&PLACE_FAILS).min(8);
    let mut find = Find::cells()
        .near(
            anchor,
            ((24 + ld(&PLACE_NOCAND).min(16) + ld(&PLACE_FAILS).min(8)) * 256) as i32,
        )
        .of_type(building)
        .seen_by(me())
        .where_prop(Prop::Placeable, Op::Eq, 1);
    let mut cells = [NO_HANDLE; 64];
    let mut best = NO_HANDLE;
    let mut best_score = i64::MAX;
    let mut after = 0;
    // Ops throttle: 2 pages (128 candidates) score as well as 4.
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut cells, after) else {
            break;
        };
        for &raw in &cells[..count] {
            let cand = Cell(raw);
            let mut score = if placing_shipyard && far_water_len > 0 {
                far_water[..far_water_len]
                    .iter()
                    .map(|&w| distance2(cand, Cell(w)))
                    .min()
                    .unwrap_or(i64::MAX / 4)
            } else if anchor.0 != yard_cell.0 {
                distance2(cand, anchor) + distance2(cand, yard_cell) / 4
            } else {
                (distance2(cand, yard_cell) - target).abs()
            };
            let mut nearest = i64::MAX;
            for &own in &own_cells[..own_len] {
                nearest = nearest.min(distance2(cand, Cell(own)));
            }
            score += decision::spacing_penalty(nearest);
            for &prod in &own_prod[..prod_len] {
                let p = Cell(prod);
                // Candidate sealing a standing exit corridor.
                score += decision::exit_corridor_penalty(
                    i64::from(cand.x()) - i64::from(p.x()),
                    i64::from(cand.y()) - i64::from(p.y()),
                );
                // Production candidate whose own corridor is blocked.
                if placing_prod {
                    score += decision::exit_corridor_penalty(
                        i64::from(p.x()) - i64::from(cand.x()),
                        i64::from(p.y()) - i64::from(cand.y()),
                    );
                }
            }
            // RA2 war-factory exit cell is Location + (5,1); keep the
            // exit cell and the strip to its right clear so a produced
            // MCV/tank can actually drive out.
            let cx = i64::from(cand.x());
            let cy = i64::from(cand.y());
            for &wf in &wf_cells[..wf_len] {
                let wfc = Cell(wf);
                let ex = i64::from(wfc.x()) + 5;
                let ey = i64::from(wfc.y()) + 1;
                if (ex - 4..=ex).contains(&cx) && (ey - 4..=ey).contains(&cy) {
                    score += 50000;
                } else if (ex + 1..=ex + 6).contains(&cx) && (ey - 2..=ey + 2).contains(&cy) {
                    score += 4000;
                }
            }
            if score < best_score {
                best = raw;
                best_score = score;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if best != NO_HANDLE {
        if send_order(me(), &Order::place_ready_building(building, Cell(best)))
            .is_ok()
        {
            st(&PLACE_OK, ld(&PLACE_OK) + 1);
            return Cell(best);
        }
    } else {
        st(&PLACE_NOCAND, ld(&PLACE_NOCAND) + 1);
        let frame = i64::from(frame());
        if frame - ld(&PLACE_LOG_FRAME) >= 900 {
            st(&PLACE_LOG_FRAME, frame);
            Line::new()
                .text("ironmarshal: place no candidate type ")
                .num(building.0)
                .text(" fails ")
                .num(ld(&PLACE_FAILS))
                .text(" nocand ")
                .num(ld(&PLACE_NOCAND))
                .log();
        }
    }
    Cell(NO_HANDLE)
}

/// Nearest ore cell the bot has seen (fair play: `seen_by`).
pub(crate) fn nearest_ore(from: Cell) -> Option<Cell> {
    nearest_ore_radius(from, 32)
}

pub(crate) fn nearest_ore_radius(from: Cell, radius: i32) -> Option<Cell> {
    let mut find = Find::cells()
        .near(from, radius * 256)
        .seen_by(me())
        .where_prop(Prop::Ore, Op::Gt, 0);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<Cell> = None;
    let mut best_utility = i64::MIN;
    for _ in 0..3 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let cell = Cell(raw);
            let mut utility = decision::expansion_utility(1, distance2(cell, from), 0);
            // Never send harvesters to ore by the remembered enemy
            // base / enemy peak (Logan: miner digging at the enemy
            // base). Intel memory, not just current visibility --
            // but memory decays: the old intel penalty never
            // expired (a stale cell vetoed its ore forever) and the
            // peak penalty keyed off the unrelated intel timestamp.
            // Full penalty for 9000 frames, then linear to zero at
            // 18000: a faster 10800 horizon ablated worse on amazon
            // (buildings 26->21, miners back to contested ore too
            // early) though it helped BayOPigs spent. Truly stale
            // intel still stops steering miners eventually.
            let intel_age = i64::from(frame()) - ld(&INTEL_FRAME);
            if ld(&INTEL_CELL) != 0
                && intel_age < 18000
                && distance2(cell, Cell(ld(&INTEL_CELL))) <= 900
            {
                utility -= 100_000 * (18000 - intel_age.max(9000)) / 9000;
            }
            // Peak penalty keeps keying off intel freshness, not
            // peak age: peak-age keying ablated worse on amazon
            // (21 buildings) -- the peak cell is only refreshed
            // with enemies within 30 of the yard, so its own age
            // is stale exactly when miners need the warning.
            let peak_age = intel_age;
            if ld(&ENEMY_PEAK_CELL) != 0
                && peak_age < 18000
                && distance2(cell, Cell(ld(&ENEMY_PEAK_CELL))) <= 625
            {
                utility -= 50_000 * (18000 - peak_age.max(9000)) / 9000;
            }
            if utility > best_utility {
                best_utility = utility;
                best = Some(cell);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best
}

/// M5b harvester care: idle harvesters go back to ore; a harvester with
/// visible enemies close by gets a guard detachment from the reserve.
pub(crate) fn harvester_care(yard_cell: Cell, frame: i64) {
    let mut harvesters = [Techno(NO_HANDLE); 16];
    let len = collect(HARVESTER, &mut harvesters, 0);
    if len == 0 {
        return;
    }
    let mut idle = [Techno(NO_HANDLE); 8];
    let mut idle_len = 0usize;
    let mut threatened: Option<Techno> = None;
    for &unit in &harvesters[..len] {
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        let moving = get(unit, Prop::Moving).unwrap_or(0);
        if idle_len < idle.len()
            && moving == 0
            && (mission == Mission::Guard as i64
                || mission == Mission::AreaGuard as i64
                || mission == Mission::Stop as i64)
        {
            idle[idle_len] = unit;
            idle_len += 1;
        }
        if threatened.is_none() && get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
            threatened = Some(unit);
        }
    }
    if idle_len > 0 {
        if let Some(ore) = nearest_ore(yard_cell) {
            let _ = send_order(me(), &Order::harvest(&idle[..idle_len], ore));
            st(&HARV_RECOVERED, ld(&HARV_RECOVERED) + idle_len as i64);
        }
    }
    // Playtest: harvester on strike -- same cell for a long stretch
    // (blocked refinery exit / lost route). Re-dispatch to ore; a
    // harvester stuck on a bridge deck (single unit, never reaches the
    // congestion cluster threshold) is driven off the deck toward home.
    let mut stuck = [Techno(NO_HANDLE); 8];
    let mut stuck_bridge = [false; 8];
    let mut stuck_len = 0usize;
    for &unit in &harvesters[..len] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut slot = None;
        for i in 0..HARV_HANDLE.len() {
            if ld(&HARV_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&HARV_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&HARV_HANDLE[i]) != unit.0 || ld(&HARV_CELL[i]) != cell.0 {
            st(&HARV_HANDLE[i], unit.0);
            st(&HARV_CELL[i], cell.0);
            st(&HARV_SINCE[i], frame);
        } else if frame - ld(&HARV_SINCE[i]) >= decision::HARVESTER_STUCK_FRAMES
            && stuck_len < stuck.len()
        {
            let on_bridge = get(unit, Prop::OnBridge).unwrap_or(0) != 0;
            if on_bridge || get(unit, Prop::Storage).unwrap_or(0) == 0 {
                stuck[stuck_len] = unit;
                stuck_bridge[stuck_len] = on_bridge;
                stuck_len += 1;
                st(&HARV_SINCE[i], frame);
            }
        }
    }
    if stuck_len > 0 {
        let refinery = owned(me(), ty(REFINERY));
        let home = get(refinery, Prop::Cell)
            .map(Cell)
            .ok()
            .unwrap_or(yard_cell);
        let mut to_ore = [Techno(NO_HANDLE); 8];
        let mut on = 0usize;
        let mut freed = 0i64;
        for i in 0..stuck_len {
            if stuck_bridge[i] {
                let _ = send_order(me(), &Order::move_to(&[stuck[i]], home));
                freed += 1;
            } else {
                to_ore[on] = stuck[i];
                on += 1;
            }
        }
        if on > 0 {
            if let Some(ore) = nearest_ore(yard_cell) {
                let _ = send_order(me(), &Order::harvest(&to_ore[..on], ore));
                freed += on as i64;
            }
        }
        if freed > 0 {
            st(&HARV_RECOVERED, ld(&HARV_RECOVERED) + freed);
            Line::new()
                .text("ironmarshal: harvester strike recovered ")
                .num(freed)
                .text(" total ")
                .num(ld(&HARV_RECOVERED))
                .log();
        }
    }
    // The ore escort squad (operations/squad.rs) answers a threatened
    // harvester: it picks the nearest units and stands between the site and
    // the attacker. The old guard order took the first four army units (not
    // the nearest) every 600 frames, dragging tanks off the front while the
    // harvester kept being shot (Death1 4v4: 6-10 dispatches per seat).
    let _ = threatened;
}

/// A harvester that sits on a bridge deck for 300 frames is stuck (single
/// unit, below the congestion cluster threshold): drive it off the deck
/// toward the refinery. Cheap per-visit check, no world scan.
pub(crate) fn kd_harvester_bridge(frame: i64) {
    let mut harvesters = [Techno(NO_HANDLE); 16];
    let len = collect(HARVESTER, &mut harvesters, 0);
    if len == 0 {
        return;
    }
    let refinery = owned(me(), ty(REFINERY));
    let home = get(refinery, Prop::Cell)
        .map(Cell)
        .ok()
        .unwrap_or_else(|| Cell(ld(&KD_YARD_POS)));
    for &unit in &harvesters[..len] {
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        if get(unit, Prop::OnBridge).unwrap_or(0) == 0 {
            continue;
        }
        let mut slot = None;
        for i in 0..HARV_HANDLE.len() {
            if ld(&HARV_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&HARV_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&HARV_HANDLE[i]) != unit.0 || ld(&HARV_CELL[i]) != cell.0 {
            st(&HARV_HANDLE[i], unit.0);
            st(&HARV_CELL[i], cell.0);
            st(&HARV_SINCE[i], frame);
        } else if frame - ld(&HARV_SINCE[i]) >= 300 {
            st(&HARV_SINCE[i], frame);
            let _ = send_order(me(), &Order::move_to(&[unit], home));
            st(&HARV_RECOVERED, ld(&HARV_RECOVERED) + 1);
            Line::new().text("ironmarshal: harvester off bridge").log();
        }
    }
}

/// Playtest expansion: drive the expansion MCV to a remote seen ore
/// field and deploy a second yard there (VERA AI behaviour reference:
/// expand_bases / manage_mcv). Crisis relocation takes precedence.
pub(crate) fn expansion_move(yard_cell: Cell, frame: i64) {
    if frame % 300 >= 45 && ld(&EXPAND_CELL) == 0 {
        return;
    }
    if ld(&RELOCATE_CELL) != 0
        || (ld(&EXPAND_CELL) != 0 && count_standing(YARD) > ld(&EXPAND_YARDS_BEFORE))
    {
        if ld(&EXPAND_CELL) != 0 && count_standing(YARD) > ld(&EXPAND_YARDS_BEFORE) {
            st(&EXPAND_CELL, 0);
            st(&EXPAND_FAIL_CELL, 0);
            st(&EXPAND_MCV_CELL, 0);
            st(&EXPANSIONS, ld(&EXPANSIONS) + 1);
            Line::new()
                .text("ironmarshal: expansion yard deployed count ")
                .num(ld(&EXPANSIONS))
                .log();
        }
        return;
    }
    // One base per area: if a yard has since landed inside the
    // chosen region (crisis redeploy is exempt and stays), the
    // expansion destination is annexed ground -- abandon it and
    // pick a new area instead of deploying beside that yard.
    if REGION_ON
        && ld(&EXPAND_CELL) != 0
        && !decision::yard_region_ok(yard_min_dist2(Cell(ld(&EXPAND_CELL))))
    {
        st(&REGION_ABANDON, ld(&REGION_ABANDON) + 1);
        st(&EXPAND_CELL, 0);
        Line::new()
            .text("ironmarshal: expansion region annexed, repick count ")
            .num(ld(&REGION_ABANDON))
            .log();
        return;
    }
    let mcv = owned_on_map(me(), ty(MCV));
    if mcv.is_none() {
        if ld(&EXPAND_CELL) != 0 {
            st(&EXPAND_CELL, 0);
            Line::new()
                .text("ironmarshal: expansion mcv lost, clear")
                .log();
        }
        return;
    }
    if ld(&EXPAND_CELL) == 0 {
        // Remote ore: seen, 24-50 cells from the home yard, prefer
        // ~34 cells (a real second base, not a yard annex, and not
        // so far the MCV dies en route). Bot-hardening: the old
        // >=30-cell nearest-ore pick plus a 39391-tick queue meant
        // yards stayed 1 in every bench cell.
        let mut find = Find::cells()
            .near(yard_cell, 56 * 256)
            .seen_by(me())
            .where_prop(Prop::Ore, Op::Gt, 0);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        let mut best: Option<Cell> = None;
        let mut best_utility = i64::MIN;
        let mut second: Option<Cell> = None;
        let mut second_utility = i64::MIN;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let cell = Cell(raw);
                let d2 = distance2(cell, yard_cell);
                if !(576..=2500).contains(&d2) {
                    continue;
                }
                // One base per area: ore inside an existing
                // yard's region is that base's field, not a new
                // expansion area (distance to home alone let a
                // second yard annex the first expansion).
                if REGION_ON && !decision::yard_region_ok(yard_min_dist2(cell)) {
                    st(&REGION_REJECT, ld(&REGION_REJECT) + 1);
                    continue;
                }
                if ld(&EXPAND_FAIL_CELL) != 0
                    && distance2(cell, Cell(ld(&EXPAND_FAIL_CELL))) <= 256
                {
                    continue;
                }
                // Ore density is not readable per cell here; band
                // distance to ~34 cells is the utility. Penalize ground
                // near remembered enemy intel/peak so the MCV does not
                // walk into the enemy base.
                let mut utility = decision::expansion_utility(1, (d2 - 1156).abs(), 0);
                if ld(&INTEL_CELL) != 0 {
                    let ed2 = distance2(cell, Cell(ld(&INTEL_CELL)));
                    if ed2 < 400 {
                        utility -= (400 - ed2) * 4;
                    }
                }
                if ld(&ENEMY_PEAK_CELL) != 0 {
                    let ed2 = distance2(cell, Cell(ld(&ENEMY_PEAK_CELL)));
                    if ed2 < 400 {
                        utility -= (400 - ed2) * 4;
                    }
                }
                if utility > best_utility {
                    second = best;
                    second_utility = best_utility;
                    best_utility = utility;
                    best = Some(cell);
                } else if utility > second_utility {
                    second_utility = utility;
                    second = Some(cell);
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        if best.is_none() {
            // No seen remote ore: fall back to a start-position
            // band cell (public map knowledge; ore fields sit by
            // starts), away from the remembered enemy intel cell.
            for n in 0..8u32 {
                if let Ok(cell) = get(Waypoint::number(n), Prop::Cell).map(Cell) {
                    let d2 = distance2(cell, yard_cell);
                    if (900..=3600).contains(&d2)
                        && (ld(&INTEL_CELL) == 0 || distance2(cell, Cell(ld(&INTEL_CELL))) >= 900)
                        && (!REGION_ON || decision::yard_region_ok(yard_min_dist2(cell)))
                    {
                        best = Some(cell);
                        break;
                    }
                }
            }
        }
        // Deploy beside the ore, not on it: ore cells refuse MCV
        // deployment (seed1 MCV sat on 30,92 retrying). Rotate
        // the offset quadrant on each retry, but the deploy cell
        // itself must stay outside every yard's region; if all
        // offsets of the best field annex a yard, fall back to
        // the second field instead of idling the MCV.
        let tries = ld(&EXPAND_TRIES);
        let offsets = [(5i64, 5i64), (-5, 5), (5, -5), (-5, -5), (7, 0), (0, 7)];
        let mut chosen: Option<Cell> = None;
        for cand in [best, second].into_iter().flatten() {
            // Prefer a seen placeable yard cell near the ore; blind offsets
            // repeatedly landed on blocked/ore cells and the MCV spent the
            // rest of the match in deploy retries (Death1 104,97).
            let mut pfind = Find::cells()
                .near(cand, 10 * 256)
                .of_type(ty(YARD))
                .seen_by(me())
                .where_prop(Prop::Placeable, Op::Eq, 1);
            let mut ppage = [NO_HANDLE; 32];
            let mut best_p: Option<Cell> = None;
            let mut best_pd = i64::MAX;
            for _ in 0..2 {
                let Ok((count, _)) = pfind.page(&mut ppage, 0) else {
                    break;
                };
                for &raw in &ppage[..count] {
                    let cell = Cell(raw);
                    let y2 = distance2(cell, yard_cell);
                    if !(400..=3600).contains(&y2) {
                        continue;
                    }
                    if REGION_ON && !decision::yard_region_ok(yard_min_dist2(cell)) {
                        st(&REGION_REJECT, ld(&REGION_REJECT) + 1);
                        continue;
                    }
                    if ld(&EXPAND_FAIL_CELL) != 0
                        && distance2(cell, Cell(ld(&EXPAND_FAIL_CELL))) <= 256
                    {
                        continue;
                    }
                    let d2 = distance2(cell, cand);
                    if d2 < best_pd {
                        best_pd = d2;
                        best_p = Some(cell);
                    }
                }
            }
            if let Some(cell) = best_p {
                chosen = Some(cell);
                break;
            }
            for k in 0..6i64 {
                let (dx, dy) = offsets[((tries + k) % 6) as usize];
                let cell = Cell::at(
                    (i64::from(cand.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(cand.y()) + dy).clamp(2, 249) as u16,
                );
                if !REGION_ON || decision::yard_region_ok(yard_min_dist2(cell)) {
                    chosen = Some(cell);
                    break;
                }
                st(&REGION_REJECT, ld(&REGION_REJECT) + 1);
            }
            if chosen.is_some() {
                break;
            }
        }
        match chosen {
            Some(cell) => {
                st(&EXPAND_TRIES, tries + 1);
                st(&REGION_MIN_D2, yard_min_dist2(cell));
                st(&EXPAND_CELL, cell.0);
                st(&EXPAND_DEPLOY_TRIES, 0);
                st(&EXPAND_SINCE, frame);
                st(&EXPAND_YARDS_BEFORE, count_standing(YARD));
                Line::new()
                    .text("ironmarshal: expansion mcv moving to ore ")
                    .num(i64::from(cell.x()))
                    .text(",")
                    .num(i64::from(cell.y()))
                    .text(" yard ")
                    .num(i64::from(yard_cell.x()))
                    .text(",")
                    .num(i64::from(yard_cell.y()))
                    .text(" d2 ")
                    .num(distance2(cell, yard_cell))
                    .log();
            }
            None => return,
        }
    }
    let dest = Cell(ld(&EXPAND_CELL));
    // A freshly produced MCV unlimbos at the factory ExitCoord inside the
    // 5x3 war-factory footprint and is driven out by the producer Unload
    // track. Issuing Move while it is still inside cancels that track and
    // traps the MCV (sov-brutal: cell 47,62 = factory + 2,1 for the rest
    // of the match). Wait until it has cleared the footprint.
    if let Ok(mc) = get(mcv, Prop::Cell).map(Cell) {
        let mut factories = [Techno(NO_HANDLE); 8];
        let flen = collect(WAR_FACTORY, &mut factories, 0);
        for &factory in &factories[..flen] {
            if let Ok(fc) = get(factory, Prop::Cell).map(Cell) {
                let dx = i64::from(mc.x()) - i64::from(fc.x());
                let dy = i64::from(mc.y()) - i64::from(fc.y());
                if (0..=4).contains(&dx) && (0..=2).contains(&dy) {
                    return;
                }
            }
        }
    }
    if let Ok(mcv_cell) = get(mcv, Prop::Cell).map(Cell) {
        if mcv_cell.0 != 0 && distance2(mcv_cell, dest) > 64 {
            if ld(&EXPAND_MCV_CELL) != mcv_cell.0 {
                st(&EXPAND_MCV_CELL, mcv_cell.0);
                st(&EXPAND_MCV_SINCE, frame);
            } else if frame - ld(&EXPAND_MCV_SINCE) >= 1800 {
                st(&EXPAND_FAIL_CELL, dest.0);
                st(&EXPAND_CELL, 0);
                st(&EXPAND_MCV_SINCE, frame);
                let mut near = [0i64; 8];
                let mut near_n = 0usize;
                for slot in [POWER, BARRACKS, REFINERY, WAR_FACTORY, RADAR, LAB, DEFENSE, AA_DEFENSE, DEPOT] {
                    let mut buf = [Techno(NO_HANDLE); 8];
                    let n = collect(slot, &mut buf, 0);
                    for &b in &buf[..n] {
                        if let Ok(bc) = get(b, Prop::Cell).map(Cell) {
                            if distance2(bc, mcv_cell) <= 100 && near_n < near.len() {
                                near[near_n] = ((slot as i64) << 16) | i64::from(bc.0);
                                near_n += 1;
                            }
                        }
                    }
                }
                Line::new()
                    .text("ironmarshal: expansion mcv stuck, new field cell ")
                    .num(i64::from(mcv_cell.x()))
                    .text(",")
                    .num(i64::from(mcv_cell.y()))
                    .text(" near ")
                    .num(near_n as i64)
                    .text(" slots ")
                    .num(near[0] >> 16)
                    .text("/")
                    .num(near[1] >> 16)
                    .text("/")
                    .num(near[2] >> 16)
                    .text("/")
                    .num(near[3] >> 16)
                    .log();
                return;
            }
        } else {
            st(&EXPAND_MCV_CELL, 0);
            st(&EXPAND_MCV_SINCE, frame);
        }
    }
    // Escort: 4 reserve vehicles guard the MCV on the road (the
    // reserve is exactly what a wave leaves home; an unescorted
    // MCV is a free kill for a roaming squad).
    if frame - ld(&EXPAND_ESCORT_FRAME) >= 1800 {
        st(&EXPAND_ESCORT_FRAME, frame);
        let mut army = [Techno(NO_HANDLE); 96];
        let len = collect_army(&mut army);
        let mut guards = [Techno(NO_HANDLE); 4];
        let mut glen = 0usize;
        for &unit in army[..len].iter().rev() {
            if glen < guards.len()
                && get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 625)
            {
                guards[glen] = unit;
                glen += 1;
            }
        }
        if glen > 0 {
            let _ = send_order(me(), &Order::guard(&guards[..glen], mcv));
        }
    }
    if frame % 3000 < 45 {
        if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
            Line::new()
                .text("ironmarshal: expansion mcv at ")
                .num(i64::from(cell.x()))
                .text(",")
                .num(i64::from(cell.y()))
                .text(" dest ")
                .num(i64::from(dest.x()))
                .text(",")
                .num(i64::from(dest.y()))
                .text(" d2 ")
                .num(distance2(cell, dest))
                .log();
        }
    }
    let arrived = get(mcv, Prop::Cell)
        .map(Cell)
        .is_ok_and(|cell| distance2(cell, dest) <= 4);
    if arrived || frame - ld(&EXPAND_SINCE) > 6000 {
        // Deploy can refuse at the destination (escort/ore/trees in
        // the footprint): scatter guards off the footprint, then
        // alternate deploy with a widening ring-offset move.
        if frame - ld(&EXPAND_DEPLOY_FRAME) < 300 {
            return;
        }
        st(&EXPAND_DEPLOY_FRAME, frame);
        let tries = ld(&EXPAND_DEPLOY_TRIES) + 1;
        st(&EXPAND_DEPLOY_TRIES, tries);
        if let Ok(mcell) = get(mcv, Prop::Cell).map(Cell) {
            let mut units = [Techno(NO_HANDLE); 96];
            let len = collect_army(&mut units);
            let mut moved = 0i64;
            let offsets = [
                (12i64, 0i64),
                (-12, 0),
                (0, 12),
                (0, -12),
                (12, 12),
                (-12, -12),
                (12, -12),
                (-12, 12),
            ];
            for (i, &unit) in units[..len].iter().enumerate() {
                if get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, mcell) <= 64)
                {
                    let (dx, dy) = offsets[i % 8];
                    let ring = Cell::at(
                        (i64::from(mcell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(mcell.y()) + dy).clamp(2, 249) as u16,
                    );
                    if send_order(me(), &Order::move_to(&[unit], ring)).is_ok() {
                        moved += 1;
                    }
                }
            }
            if moved > 0 && tries <= 3 {
                Line::new()
                    .text("ironmarshal: expansion escort scatter units ")
                    .num(moved)
                    .log();
            }
        }
        if tries % 3 == 0 {
            let offsets = [(6i64, 0i64), (0, 6), (-6, 0), (0, -6), (8, 8), (-8, -8)];
            let (dx, dy) = offsets[(tries / 3 % 6) as usize];
            let radius_extra = ((tries / 9) * 6).min(24);
            let sx = if dx > 0 { dx + radius_extra } else if dx < 0 { dx - radius_extra } else { 0 };
            let sy = if dy > 0 { dy + radius_extra } else if dy < 0 { dy - radius_extra } else { 0 };
            let cell = Cell::at(
                (i64::from(dest.x()) + sx).clamp(2, 249) as u16,
                (i64::from(dest.y()) + sy).clamp(2, 249) as u16,
            );
            // Deploy-retry ring must not drift into an existing
            // yard's region either; deploy in place that try.
            if REGION_ON && !decision::yard_region_ok(yard_min_dist2(cell)) {
                st(&REGION_REJECT, ld(&REGION_REJECT) + 1);
                let _ = send_order(me(), &Order::deploy_mcv(&[mcv]));
            } else {
                let _ = send_order(me(), &Order::move_to(&[mcv], cell));
            }
            st(&EXPAND_DEPLOY_FRAME, frame + 600);
            Line::new()
                .text("ironmarshal: expansion deploy retry move tries ")
                .num(tries)
                .log();
        } else {
            let _ = send_order(me(), &Order::deploy_mcv(&[mcv]));
            if tries <= 6 || tries % 3 == 0 {
                if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                    Line::new()
                        .text("ironmarshal: expansion deploy try ")
                        .num(tries)
                        .text(" mcv ")
                        .num(i64::from(cell.x()))
                        .text(",")
                        .num(i64::from(cell.y()))
                        .log();
                }
            }
        }
        if frame - ld(&EXPAND_SINCE) > 9000 {
            // Deploy kept failing (blocked cell): pick a new field
            // next time instead of retrying the same cell forever.
            st(&EXPAND_CELL, 0);
            Line::new()
                .text("ironmarshal: expansion deploy retry new field")
                .log();
        }
    } else {
        let _ = send_order(me(), &Order::move_to(&[mcv], dest));
    }
}

/// Playtest: a production exit sealed by our own building. When a
/// finished vehicle cannot leave for a long stretch, sell the
/// cheapest own building standing in the war factory's exit corridor.
pub(crate) fn sell_blocker(frame: i64) {
    if frame % 300 >= 45 {
        return;
    }
    st(&EXIT_EVALS, ld(&EXIT_EVALS) + 1);
    let ready_since = ld(&VEH_READY_SINCE);
    if ready_since < 0 || frame - ready_since < 600 || frame - ld(&SELL_FRAME) < 2700 {
        return;
    }
    let mut factories = [Techno(NO_HANDLE); 8];
    let flen = collect(WAR_FACTORY, &mut factories, 0);
    let mut best: Option<Techno> = None;
    let mut best_cost = i64::MAX;
    for &factory in &factories[..flen] {
        let Ok(fcell) = get(factory, Prop::Cell).map(Cell) else {
            continue;
        };
        for slot in [POWER, DEFENSE, RADAR, LAB, BARRACKS, REFINERY] {
            let mut buf = [Techno(NO_HANDLE); 16];
            let n = collect(slot, &mut buf, 0);
            for &b in &buf[..n] {
                let Ok(cell) = get(b, Prop::Cell).map(Cell) else {
                    continue;
                };
                let dx = i64::from(cell.x()) - i64::from(fcell.x());
                let dy = i64::from(cell.y()) - i64::from(fcell.y());
                if decision::exit_corridor_penalty(dx, dy) > 0 {
                    let cost =
                        get(Techno(get(b, Prop::Type).unwrap_or(0)), Prop::Cost).unwrap_or(1000);
                    if cost < best_cost {
                        best_cost = cost;
                        best = Some(b);
                    }
                }
            }
        }
    }
    if let Some(blocker) = best {
        st(&EXIT_BLOCKED, ld(&EXIT_BLOCKED) + 1);
        if decision::sell_blocker_worth(frame - ready_since, best_cost, 4000)
            && send_order(me(), &Order::sell(&[blocker])).is_ok()
        {
            st(&SELL_FRAME, frame);
            st(&SOLD_BLOCKERS, ld(&SOLD_BLOCKERS) + 1);
            Line::new()
                .text("ironmarshal: sold exit blocker cost ")
                .num(best_cost)
                .text(" blocked_frames ")
                .num(frame - ready_since)
                .log();
        }
    }
}

/// Playtest bridge doctrine: losing a defense against an enemy
/// crossing a bridge -> force-attack the deck to drop it; repair
/// (engineer capture of a neutral bridge hut) only outside that
/// window and after the post-blow lockout, so the two never fight.
pub(crate) fn bridge_doctrine(yard_cell: Cell, frame: i64, current: Mode) {
    if frame % 600 >= 45 {
        return;
    }
    // Visible enemy / own units on a bridge deck.
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut enemy_deck, mut deck_cell) = (0i64, 0i64);
    for _ in 0..2 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let unit = Techno(raw);
            if get(unit, Prop::OnBridge).unwrap_or(0) != 0 {
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    if distance2(cell, yard_cell) <= 2500 {
                        enemy_deck += 1;
                        deck_cell = cell.0;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    let own_deck = army[..len]
        .iter()
        .filter(|&&u| get(u, Prop::OnBridge).unwrap_or(0) != 0)
        .count() as i64;
    let defense_power =
        len as i64 * decision::unit_power(900, 100, 100) + count_standing(DEFENSE) * 8;
    if frame - ld(&BRIDGE_BLOW_FRAME) >= 2700
        && deck_cell != 0
        && decision::blow_bridge_wanted(
            current == Mode::Defend,
            ld(&ENEMY_POWER_NEAR),
            defense_power,
            own_deck,
            enemy_deck,
            frame - ld(&WAVE_FRAME) < 1800 && ld(&WAVES) > 0,
        )
    {
        let shooters = len.min(16);
        if shooters > 0
            && send_order(me(), &Order::new(
                    Command::ForceAttackCell,
                    deck_cell,
                    0,
                    &army[..shooters],
                ))
                .is_ok()
        {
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
    // Repair: engineer captures a visible neutral building (bridge
    // hut). Logan: repair was too timid -- when no enemy is on the
    // deck and the near threat is small, repairing is low-risk
    // even in Defend mode; only a real rush or a just-blown bridge
    // with enemies still crossing blocks it.
    // Urgent repair: a formed army waiting on a broken bridge
    // (Logan extreme 2) bypasses the cooldown and mild risk;
    // only enemies actually on the deck block it.
    // Bridge-repair memory: dispatch count alone lied (8
    // dispatches in the Allied brutal cell, engineer re-tasked
    // every 450-1350 frames before reaching the hut). Track the
    // target, count actual capture, and do not re-dispatch the
    // same hut while the engineer is en route.
    if BRIDGE_MEM_ON && ld(&BRIDGE_TARGET) != 0 {
        let target = Techno(ld(&BRIDGE_TARGET));
        if get(target, Prop::Owner).unwrap_or(-1) == me().0 {
            st(&BRIDGE_CAPTURED, ld(&BRIDGE_CAPTURED) + 1);
            st(&BRIDGE_TARGET, 0);
            Line::new()
                .text("ironmarshal: bridge hut captured count ")
                .num(ld(&BRIDGE_CAPTURED))
                .log();
        } else if frame - ld(&BRIDGE_TARGET_FRAME) < 2700 {
            gate_inc(2);
            return;
        } else {
            st(&BRIDGE_TARGET, 0);
        }
    }
    let urgent = len >= 18 && enemy_deck < 3;
    let repair_risky = enemy_deck >= 3
        || (!urgent && current == Mode::Defend && ld(&THREAT_NEAR) >= 6)
        || frame - ld(&BRIDGE_BLOW_FRAME) < 1800;
    if repair_risky {
        gate_inc(1);
        return;
    }
    // Team dispatch discipline: baseline task_b 9-15/seat with
    // bridge_no_eng still 37-52 -- engineers are re-dispatched
    // far and die. Team seats re-dispatch slower and only walk
    // far for a real bridge hut, not any neutral.
    let team_disp = ENG_TEAM_DISPATCH_ON && ld(&ENG_TEAM_SEEN) != 0;
    if frame - ld(&BRIDGE_REPAIR_FRAME)
        < if urgent {
            450
        } else if team_disp {
            2700
        } else {
            1350
        }
    {
        if team_disp {
            st(&ENG_TEAM_DISP_BLOCK, ld(&ENG_TEAM_DISP_BLOCK) + 1);
        }
        gate_inc(2);
        return;
    }
    // On-map engineer only: owned() can pick a queued engineer
    // whose capture order is refused GONE (opening lesson).
    let mut engs = [Techno(NO_HANDLE); 4];
    let elen = collect(ENGINEER, &mut engs, 0);
    let engineer = match engs[..elen].iter().find(|e| eng_free_for(e.0, 1)) {
        Some(&e) => e,
        None => {
            if elen > 0 {
                st(&ENG_RESERVE_BLOCK, ld(&ENG_RESERVE_BLOCK) + 1);
            }
            gate_inc(0);
            return;
        }
    };
    // Two passes: bridge hut (CABHUT) first so a waiting army
    // gets its bridge, other neutrals second (their income was
    // load-bearing in 4v4 -- hut-only ablated Death1 34757 vs
    // 60000). Intact bridge with own units crossing: skip.
    for pass in 0..2 {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Neutral as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 16];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let hut = Techno(raw);
                let is_hut = get(hut, Prop::Type).unwrap_or(0) == ld(&TECH_TYPES[4]);
                if (pass == 0) != is_hut {
                    if pass == 0 {
                        st(&BRIDGE_HUT_SKIPS, ld(&BRIDGE_HUT_SKIPS) + 1);
                    }
                    continue;
                }
                if is_hut && own_deck > 0 && get(hut, Prop::HealthPercent).unwrap_or(100) >= 100 {
                    st(&BRIDGE_HUT_SKIPS, ld(&BRIDGE_HUT_SKIPS) + 1);
                    continue;
                }
                if let Ok(cell) = get(hut, Prop::Cell).map(Cell) {
                    if distance2(cell, yard_cell) <= if team_disp && !is_hut { 900 } else { 3600 }
                        && send_order(me(), &Order::capture_building(&[engineer], hut))
                            .is_ok()
                    {
                        st(&BRIDGE_REPAIR_FRAME, frame);
                        // Memory only for real bridge huts: blocking
                        // re-dispatch for other neutrals starved the
                        // opening oil capture (Allied 27508 vs 29626).
                        if is_hut {
                            st(&BRIDGE_TARGET, hut.0);
                            st(&BRIDGE_TARGET_FRAME, frame);
                        }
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
                            .num(i64::from(is_hut))
                            .log();
                        return;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
}

/// Playtest ally cooperation: an ally building under visible attack
/// gets an aid detachment from our surplus (reserve stays home);
/// attack coordination is logged when ally units are already
/// engaging near our wave target (same target, same timing window).
pub(crate) fn ally_aid(frame: i64, current: Mode) {
    // Team-play root cause (probe 2026-12-27): ally buildings ARE
    // visible (shared vision, seen 8-33) but NearbyEnemyCount only
    // counts enemies inside the building's own Sight= radius, so
    // worst_threat never exceeded 1 in a whole 4v4 and the >=3
    // gate never fired. Count visible enemy units within 12 cells
    // of any ally building instead, and evaluate every 300 frames
    // (a rush is decided long before the old 900-frame cadence).
    if frame % 300 >= 45 {
        return;
    }
    st(&ALLY_EVALS, ld(&ALLY_EVALS) + 1);
    if frame - ld(&ALLY_AID_FRAME) < if AID_BIG_ON { 900 } else { 1350 } {
        return;
    }
    let mut ally_cells = [0i64; 96];
    let mut ally_len = 0usize;
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64)
            .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                if ally_len < ally_cells.len() {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        ally_cells[ally_len] = cell.0;
                        ally_len += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
    if (ally_len as i64) > ld(&ALLY_SEEN_MAX) {
        st(&ALLY_SEEN_MAX, ally_len as i64);
    }
    if ally_len == 0 {
        return;
    }
    // Visible enemy combat units near ally buildings: per-building
    // count, worst building is the aid destination.
    let mut counts = [0i64; 96];
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let unit = Techno(raw);
                if get(unit, Prop::Category).unwrap_or(-1) == Category::Building as i64 {
                    continue;
                }
                let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                    continue;
                };
                for i in 0..ally_len {
                    if distance2(cell, Cell(ally_cells[i])) <= 144 {
                        counts[i] += 1;
                    }
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
    }
    let mut worst: Option<Cell> = None;
    let mut worst_threat = 0i64;
    for i in 0..ally_len {
        if counts[i] > worst_threat {
            worst_threat = counts[i];
            worst = Some(Cell(ally_cells[i]));
        }
    }
    if worst_threat > ld(&ALLY_THREAT_MAX) {
        st(&ALLY_THREAT_MAX, worst_threat);
    }
    let Some(cell) = worst else { return };
    let army = army_size();
    // Do not strip home defense while our own yard is threatened
    // (VERA 4v4 ablation: unconditional aid pulled the army out
    // and survival fell 20921 -> 17359).
    if ld(&THREAT_NEAR) > 2 && worst_threat < 12 {
        return;
    }
    let aid = if AID_BIG_ON {
        (army / 2).clamp(0, 14)
    } else {
        (army / 3).clamp(0, 8)
    };
    // A big ally rush overrides our own defend mode: the team
    // loses the seat either way, and our reserve stays home.
    let defending = current == Mode::Defend && worst_threat < 10;
    if !decision::ally_aid_wanted(worst_threat, army, aid, defending, tier().reserve_percent) {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut units);
    let send = (aid as usize).min(len);
    if send == 0 {
        return;
    }
    // Aid comes from the tail (reserve side), not the wave front.
    if send_order(me(), &Order::attack_move(&units[len - send..len], cell))
        .is_ok()
    {
        st(&ALLY_AID_FRAME, frame);
        st(&ALLY_AIDS, ld(&ALLY_AIDS) + 1);
        Line::new()
            .text("ironmarshal: ally aid dispatched units ")
            .num(send as i64)
            .text(" ally_threat ")
            .num(worst_threat)
            .text(" count ")
            .num(ld(&ALLY_AIDS))
            .log();
    }
}

/// Own-congestion self-adjustment: own units/harvesters stuck in one
/// cell for a long stretch, clustered (bridge/narrow road jam).
/// Adjustment: harvesters yield back toward the yard then re-route
/// to ore; stuck combat units scatter to regroup points around the
/// yard and re-attack-move after a pause (staggered re-entry instead
/// of everyone pushing at once).
pub(crate) fn congestion_adjust(yard_cell: Cell, frame: i64, current: Mode) {
    // Regroup re-entry: scattered squad attack-moves again.
    if ld(&REGROUP_FRAME) > 0 && frame - ld(&REGROUP_FRAME) >= 600 {
        st(&REGROUP_FRAME, -1);
        if current == Mode::Attack && ld(&REGROUP_CELL) != 0 {
            let mut army = [Techno(NO_HANDLE); 96];
            let len = collect_army(&mut army);
            let near: [Techno; 24] = [Techno(NO_HANDLE); 24];
            let mut near = near;
            let mut n = 0usize;
            for &unit in &army[..len] {
                if n < near.len()
                    && get(unit, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 400)
                {
                    near[n] = unit;
                    n += 1;
                }
            }
            if n >= 4 {
                let _ = send_order(me(), &Order::attack_move(&near[..n], Cell(ld(&REGROUP_CELL))));
                Line::new()
                    .text("ironmarshal: congestion regroup re-entry units ")
                    .num(n as i64)
                    .log();
            }
        }
    }
    if frame - ld(&CONGESTION_FRAME) < 900 || frame % 300 >= 45 {
        return;
    }
    let mut units = [Techno(NO_HANDLE); 96];
    let mut len = collect_army(&mut units);
    len = collect(HARVESTER, &mut units, len);
    // Stuck = same cell >= 300 frames while on a move/harvest mission.
    let mut stuck = [Techno(NO_HANDLE); 32];
    let mut stuck_cells = [0i64; 32];
    let mut stuck_len = 0usize;
    for &unit in &units[..len] {
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        if mission != Mission::Move as i64
            && mission != Mission::AttackMove as i64
            && mission != Mission::Harvest as i64
            && mission != Mission::Return as i64
        {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let mut slot = None;
        for i in 0..CONG_HANDLE.len() {
            if ld(&CONG_HANDLE[i]) == unit.0 {
                slot = Some(i);
                break;
            }
            if ld(&CONG_HANDLE[i]) == 0 && slot.is_none() {
                slot = Some(i);
            }
        }
        let Some(i) = slot else { continue };
        if ld(&CONG_HANDLE[i]) != unit.0 || ld(&CONG_CELL[i]) != cell.0 {
            st(&CONG_HANDLE[i], unit.0);
            st(&CONG_CELL[i], cell.0);
            st(&CONG_SINCE[i], frame);
        } else if frame - ld(&CONG_SINCE[i]) >= 300 && stuck_len < stuck.len() {
            stuck[stuck_len] = unit;
            stuck_cells[stuck_len] = cell.0;
            stuck_len += 1;
            st(&CONG_SINCE[i], frame);
        }
    }
    if stuck_len < 6 {
        return;
    }
    // Cluster check: most stuck units near each other (one jam), or
    // several on a bridge deck.
    let on_bridge = stuck[..stuck_len]
        .iter()
        .filter(|&&u| get(u, Prop::OnBridge).unwrap_or(0) != 0)
        .count();
    let anchor = Cell(stuck_cells[0]);
    let clustered = stuck_cells[..stuck_len]
        .iter()
        .filter(|&&c| distance2(Cell(c), anchor) <= 64)
        .count();
    if clustered < 6 && on_bridge < 4 {
        return;
    }
    st(&CONGESTION_DETECT, ld(&CONGESTION_DETECT) + 1);
    st(&CONGESTION_FRAME, frame);
    // Adjust: harvesters yield toward yard, combat units scatter to
    // regroup offsets (staggered), then re-enter together.
    let mut yielded = 0i64;
    let mut scattered = 0i64;
    for &unit in &stuck[..stuck_len] {
        let is_harvester = get(unit, Prop::Type).unwrap_or(0) == ty(HARVESTER).0;
        if is_harvester {
            let _ = send_order(me(), &Order::move_to(&[unit], yard_cell));
            yielded += 1;
        } else {
            let dx = [8i32, -8, 8, -8][(scattered % 4) as usize];
            let dy = [8i32, 8, -8, -8][(scattered % 4) as usize];
            let dest = Cell::at(
                (i32::from(yard_cell.x()) + dx).clamp(1, 250) as u16,
                (i32::from(yard_cell.y()) + dy).clamp(1, 250) as u16,
            );
            let _ = send_order(me(), &Order::move_to(&[unit], dest));
            scattered += 1;
        }
    }
    if scattered > 0 {
        st(&REGROUP_FRAME, frame);
        if ld(&INTEL_CELL) != 0 {
            st(&REGROUP_CELL, ld(&INTEL_CELL));
        } else if ld(&ENEMY_PEAK_CELL) != 0 {
            st(&REGROUP_CELL, ld(&ENEMY_PEAK_CELL));
        }
    }
    st(&CONGESTION_ADJUST, ld(&CONGESTION_ADJUST) + 1);
    st(
        &CONGESTION_RECOVERED,
        ld(&CONGESTION_RECOVERED) + yielded + scattered,
    );
    Line::new()
        .text("ironmarshal: congestion adjust stuck ")
        .num(stuck_len as i64)
        .text(" on_bridge ")
        .num(on_bridge as i64)
        .text(" harvesters_yielded ")
        .num(yielded)
        .text(" scattered ")
        .num(scattered)
        .text(" detect ")
        .num(ld(&CONGESTION_DETECT))
        .log();
}

/// Naval sortie: fleet >= 3 attack-moves the intel/peak cell
/// (shore bombardment / sea control within command surface).
pub(crate) fn naval_sortie(frame: i64) {
    if frame % 600 >= 45 || frame - ld(&NAVAL_SORTIE_FRAME) < 2700 {
        return;
    }
    let mut ships = [Techno(NO_HANDLE); 16];
    let mut len = collect(NAVAL, &mut ships, 0);
    // Stage-5: capital ships (Dreadnought/Carrier) were queued
    // but never collected for a sortie -- the fleet's main
    // bombardment arm sat at the shipyard. Include NAVAL2
    // (skip Yuri alias: same handle type as NAVAL).
    let mut capital = 0i64;
    if NAVY_USE_ON && ty(NAVAL2).0 != ty(NAVAL).0 {
        let before = len;
        len = collect(NAVAL2, &mut ships, len);
        capital = (len - before) as i64;
    }
    if len < 3 {
        return;
    }
    // Stage-5: hurt ships break off toward the shipyard instead
    // of dying on station; the healthy remainder sorties.
    if NAVY_USE_ON {
        let mut yards = [Techno(NO_HANDLE); 4];
        let ylen = collect(SHIPYARD, &mut yards, 0);
        if ylen > 0 {
            if let Ok(ycell) = get(yards[0], Prop::Cell).map(Cell) {
                let mut hurt = [Techno(NO_HANDLE); 16];
                let mut hlen = 0usize;
                for &ship in &ships[..len] {
                    if get(ship, Prop::HealthPercent).unwrap_or(100) < 30 {
                        hurt[hlen] = ship;
                        hlen += 1;
                    }
                }
                if hlen > 0 && hlen < len {
                    let _ = send_order(me(), &Order::move_to(&hurt[..hlen], ycell));
                    st(&S5_NAVAL_RETREAT, ld(&S5_NAVAL_RETREAT) + hlen as i64);
                }
            }
        }
    }
    // Decayed intel only: sailing to a cell last seen 20000
    // frames ago bombards empty shore. Fresh intel first, then
    // a fresh peak, else hold position.
    let target = if ld(&INTEL_CELL) != 0 && frame - ld(&INTEL_FRAME) < 18000 {
        Cell(ld(&INTEL_CELL))
    } else if ld(&ENEMY_PEAK_CELL) != 0 && frame - ld(&ENEMY_PEAK_FRAME) < 18000 {
        Cell(ld(&ENEMY_PEAK_CELL))
    } else if NAVY_USE_ON && ld(&WAVE_TARGET_CELL) != 0 && frame - ld(&WAVE_FRAME) < 2700 {
        // Stage-5: support the land wave's shore target when no
        // fresh intel/peak exists.
        Cell(ld(&WAVE_TARGET_CELL))
    } else {
        return;
    };
    if send_order(me(), &Order::attack_move(&ships[..len], target))
        .is_ok()
    {
        st(&NAVAL_SORTIE_FRAME, frame);
        st(&NAVAL_SORTIES, ld(&NAVAL_SORTIES) + 1);
        st(&S5_NAVAL_CAPITAL, ld(&S5_NAVAL_CAPITAL) + capital);
        let ship_cell = get(ships[0], Prop::Cell).map(Cell).unwrap_or(Cell(0));
        Line::new()
            .text("ironmarshal: naval sortie ships ")
            .num(len as i64)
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

// ----------------------------------------------------------------- Train

/// Effective enemy-air expectation for AA composition:
/// remembered air for a long window, else a standing floor
/// once radar/airforce stands.
pub(crate) fn eff_air_count(radar: bool) -> i64 {
    if i64::from(frame()) - ld(&AIR_INTEL_FRAME) < 9000 {
        ld(&ENEMY_AIR).max(ld(&AIR_INTEL_COUNT))
    } else if radar {
        1
    } else {
        ld(&ENEMY_AIR)
    }
}

/// AA floor due: effective AA below the floor and the pick
/// would actually be AA (main-core guard respected).
pub(crate) fn aa_floor_due(aa_eff: i64, veh: i64, radar: bool) -> bool {
    let eff_air = eff_air_count(radar);
    eff_air > 0
        && aa_eff < decision::aa_want(eff_air, ld(&SIDE))
        && (veh >= 12 || eff_air >= 6 || aa_eff < 2)
}

/// Engineer availability chain: keep engineers on the map so
/// bridge repair / neutral capture are not blocked by "no
/// engineer" (stage-3 audit root cause). Switches ablate one
/// mechanism each: reserve-2 standing, lower money/army gate,
/// queue before the infantry fill, faster replacement cooldown.
pub(crate) fn queue_engineer(money: i64, army: i64, priority: bool) {
    let house = me();
    // Solo-seat gate: the same chain in team seats ablated
    // Death1 55516 -> 40865/38707 (engineers queued 4/seat,
    // bridge dispatch spam, infantry starved). Team-seat
    // engineer availability stays open; solo keeps the gain.
    if i64::from(frame()) - ld(&ENG_TEAM_FRAME) >= 3000 {
        st(&ENG_TEAM_FRAME, i64::from(frame()));
        // Ally relation also matches watcher/civilian houses in
        // 1v1 (5 houses total, false team). A bot ally publishes
        // IronMarshalAllyIntent; watcher/civilian never do.
        if let Ok(prop) = Prop::named("IronMarshalAllyIntent") {
            let mut find = Find::houses().seen_by(me()).where_prop(
                Prop::Relation,
                Op::Eq,
                Relation::Ally as i64,
            );
            let mut page = [NO_HANDLE; 16];
            if let Ok((count, _)) = find.page(&mut page, 0) {
                st(&ENG_HOUSES, count as i64);
                if page[..count]
                    .iter()
                    .any(|&raw| raw != me().0 && get(House(raw), prop).unwrap_or(0) > 0)
                {
                    st(&ENG_TEAM_SEEN, 1);
                }
            }
        }
    }
    // Allied-only: Soviet solo chain ablated amazon seed1
    // b24 -> b0 (reserve2/priority timing), Death1 seats are
    // mixed-side so team gate already covers them; Allied gate
    // 6000/18 makes replacement delay the fatal term.
    let solo = ld(&ENG_TEAM_SEEN) == 0 && i64::from(frame()) >= 15000 && ld(&SIDE) == 1;
    let team = ld(&ENG_TEAM_SEEN) != 0;
    let want = if (ENG_RESERVE2_ON && solo) || (ENG_TEAM_WANT2_ON && team) {
        2
    } else {
        1
    };
    // Priority slot is replacement-only: queueing the second
    // engineer ahead of infantry in team seats ablated Death1
    // 55516 -> 40865 (queued 4/seat, bridge dispatch spam).
    if priority && !solo && !(ENG_TEAM_PRIORITY_ON && team) {
        return;
    }
    let standing = count_standing(ENGINEER);
    if standing > ld(&ENG_MAX) {
        st(&ENG_MAX, standing);
    }
    if priority && standing >= 1 {
        return;
    }
    if !tier().playbook
        || ty(ENGINEER).is_none()
        || count_standing(BARRACKS) == 0
        || standing >= want
    {
        return;
    }
    // Opening: a seen neutral tech building pulls the engineer
    // far earlier (oil income pays for itself).
    let eng_early = OPEN_NEUTRAL_ON
        && ld(&OPEN_NEUTRAL_CELL) != 0
        && i64::from(frame()) < 15000
        && money >= 800
        && army >= 10;
    let gate = if ENG_GATE_LOW_ON {
        money >= 1500 && army >= 12
    } else if ld(&SIDE) == 0 {
        money >= 3000 && army >= 14
    } else {
        money >= 6000 && army >= 18
    };
    // Zombie without depot: no MCV can ever queue, an engineer
    // capturing a tech building is the only remaining lever.
    let zombie = ZOMBIE_ON && count_standing(YARD) == 0 && count_standing(MCV) == 0;
    if !(gate || eng_early || zombie) {
        st(&ENG_GATE_BLOCK, ld(&ENG_GATE_BLOCK) + 1);
        return;
    }
    // Team cap: baseline team seats queue 5-6 engineers/seat and
    // still read bridge_no_eng 37-52 -- replacements die on far
    // dispatches. Cap total queued so the drain stops; zombie /
    // opening-oil engineers stay exempt.
    if ENG_TEAM_CAP3_ON && team && !zombie && !eng_early && ld(&ENG_QUEUED) >= 3 {
        st(&ENG_TEAM_CAP_BLOCK, ld(&ENG_TEAM_CAP_BLOCK) + 1);
        return;
    }
    let cooldown = if ENG_COOLDOWN_FAST_ON && solo {
        1500
    } else if ENG_TEAM_WANT2_ON && team {
        3000
    } else {
        4500
    };
    if i64::from(frame()) - ld(&ENGINEER_QUEUED_FRAME) < cooldown {
        st(&ENG_COOLDOWN_BLOCK, ld(&ENG_COOLDOWN_BLOCK) + 1);
        return;
    }
    if eng_early && money < 6000 {
        st(&OPEN_ENG_EARLY, ld(&OPEN_ENG_EARLY) + 1);
    }
    st(&ENGINEER_QUEUED_FRAME, i64::from(frame()));
    if send_order(house, &Order::queue_production(ty(ENGINEER))).is_ok() {
        st(&ENG_QUEUED, ld(&ENG_QUEUED) + 1);
        if count_standing(YARD) == 0 {
            st(&ZOMBIE_ENG_QUEUED, ld(&ZOMBIE_ENG_QUEUED) + 1);
        }
        Line::new().text("ironmarshal: engineer queued").log();
    }
}

pub(crate) fn train() {
    let house = me();
    let army = army_size();
    let money = get(house, Prop::Money).unwrap_or(0);
    // MCV-completion: a zombie replacement MCV is in the vehicle
    // queue (queued <2700f ago, yard/MCV still absent). Freeze
    // infantry/vehicle queueing so credits fund the MCV instead
    // of draining into the queues ahead of / behind it.
    let mcv_claimed = MCV_PRIORITY_ON
        && ZOMBIE_ON
        && ((ld(&ZOMBIE_MCV_QUEUED) > 0 && count_standing(YARD) == 0)
            || ld(&INSURANCE_MCV_QUEUED) > 0)
        && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) < 2700;
    let mut mcv_pending = mcv_claimed && count_standing(MCV) == 0;
    if STAGE2_MCV_VALIDATE_ON && mcv_claimed {
        if count_standing(MCV) > 0 {
            if ld(&MCV_CONFIRMED_FRAME) != ld(&EXPAND_QUEUED_FRAME) {
                st(&MCV_QUEUE_COMPLETED, ld(&MCV_QUEUE_COMPLETED) + 1);
                st(&MCV_CONFIRMED_FRAME, ld(&EXPAND_QUEUED_FRAME));
            }
        } else if i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 60 {
            let ftype = get(house, Prop::Factory_Vehicle_Type).unwrap_or(0);
            if ftype == ty(MCV).0 {
                if ld(&MCV_CONFIRMED_FRAME) != ld(&EXPAND_QUEUED_FRAME) {
                    st(&MCV_QUEUE_CONFIRMED, ld(&MCV_QUEUE_CONFIRMED) + 1);
                    st(&MCV_CONFIRMED_FRAME, ld(&EXPAND_QUEUED_FRAME));
                }
            } else if get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0) == 0 {
                st(&MCV_QUEUE_FAILED, ld(&MCV_QUEUE_FAILED) + 1);
                st(&EXPAND_QUEUED_FRAME, i64::from(frame()) - 2700);
                mcv_pending = false;
                Line::new()
                    .text("ironmarshal: mcv queue failed validation n=")
                    .num(ld(&MCV_QUEUE_FAILED))
                    .log();
            }
        }
    }
    if MCV_GUARD_ON && mcv_pending && i64::from(frame()) - ld(&MCV_GUARD_FRAME) >= 450 {
        let war = owned(house, ty(WAR_FACTORY));
        if !war.is_none() {
            st(&MCV_GUARD_FRAME, i64::from(frame()));
            let mut army_units = [Techno(NO_HANDLE); 96];
            let army_len = collect_army(&mut army_units);
            if army_len > 0 {
                let _ = send_order(house, &Order::guard(&army_units[..army_len], war));
            }
            let _ = send_order(house, &Order::new(Command::ToggleRepair, 0, 0, &[war]));
            st(&MCV_GUARDS, ld(&MCV_GUARDS) + 1);
            Line::new()
                .text("ironmarshal: mcv guard war factory units ")
                .num(army_len as i64)
                .log();
        }
    }
    // Expansion saving (bot-hardening): while an expansion MCV is
    // due but unaffordable, combat queues stay shallow so money
    // can pile instead of being drained the tick it arrives.
    let saving = tier().playbook
        && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700
        && decision::expansion_saving(
            i64::from(frame()),
            money,
            count_standing(REFINERY),
            army,
            count_standing(YARD),
            count_standing(MCV),
            mode() == Mode::Defend,
            count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
        );
    // Money-pile spend (seed13 post-relocation: 13229 credits idle
    // with army 45 -- sell-returned infantry inflated the army past
    // the hoard cap, so may_train_combat stopped all vehicle
    // production while the vehicle core was 5 tanks). Rich houses
    // keep queueing armor until the vehicle core is real again.
    let vehicle_core = count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(ANTI_AIR)
        + count_standing(SUPPORT);
    let rich_spend = money >= 6000 && (vehicle_core < 20 || (money >= 8000 && army < 64));
    // Queue depth scales with standing war factories: multiple
    // factories speed the same house queue, but a fixed cap of 5
    // left extra factories with nothing to build (playtest: many
    // war factories, few units coming out late game).
    let saving = if STAGE2_EXPAND_TIMEOUT_ON && saving {
        if ld(&EXPAND_SAVING_SINCE) < 0 || i64::from(frame()) - ld(&EXPAND_SAVING_SINCE) > 3600 {
            st(&EXPAND_SAVING_SINCE, i64::from(frame()));
        }
        if i64::from(frame()) - ld(&EXPAND_SAVING_SINCE) >= 1800 {
            st(&EXPAND_SAVING_TIMEOUT, ld(&EXPAND_SAVING_TIMEOUT) + 1);
            st(&EXPAND_SAVING_SINCE, i64::from(frame()));
            false
        } else {
            true
        }
    } else {
        if !saving {
            st(&EXPAND_SAVING_SINCE, -100000);
        }
        saving
    };
    let queue_cap = if saving {
        2
    } else if money >= 8000 {
        tier().queue_cap + 3
    } else {
        tier().queue_cap
    } + (count_standing(WAR_FACTORY) - 1).clamp(0, 3) * 2;
    // Barracks: infantry to the composition cap, queue kept deep so the
    // barracks never idles while money lasts.
    if count_standing(BARRACKS) > 0 {
        if get(house, Prop::Factory_Infantry_Ready).unwrap_or(0) != 0 {
            let _ = send_order(house, &Order::take_product(KIND_INFANTRY));
        }
        // Bot-hardening infantry discipline: basic + AA/AT share
        // one cap (cap + 2). The old split let inf 11-14 + inf2
        // 5-9 inflate the army count, launch infantry waves and
        // drain tank money; AA/AT infantry target is 4.
        // Allied GGI cap/target raise ablated bot-hardening2: army
        // count inflated, wave launched early and died, yard fell
        // to the counterattack (ally7 defeated 30992, ally1
        // buildings 0). Shared cap stays.
        let cap = tier().infantry_cap(ld(&ENEMY_INF), ld(&ENEMY_VEH))
            + 2
            + if OPEN_CLOSE_ON && ld(&OPEN_CLOSE) == 1 {
                2
            } else {
                0
            };
        let mut infantry = count_standing(INFANTRY);
        let mut infantry2 = count_standing(INFANTRY2);
        let mut queued = get(house, Prop::Factory_Infantry_Queued).unwrap_or(0);
        // Engineer first: appended after the infantry fill, the
        // engineer sat behind a queue_cap-deep infantry queue.
        if ENG_QUEUE_FIRST_ON {
            queue_engineer(money, army, true);
        }
        // Rush-economy steal (Logan: thief steals money): one
        // thief when the type resolves in this ruleset, intel
        // on an enemy economy cell exists, and the army can
        // cover it. Dispatch is a plain move to the intel cell
        // (enter/steal is the unit's own mission on arrival).
        if ECON_STEAL_ON
            && tier().playbook
            && ld(&SIDE) != 2
            && army >= 16
            && money >= 500
            && ld(&INTEL_CELL) != 0
            && i64::from(frame()) - ld(&S6_THIEF_FRAME) >= 9000
        {
            if let Ok(thief_ty) = TypeRef::techno_type("THIEF") {
                let mut raw = [NO_HANDLE; 4];
                let mut find = Find::objects().owned_by(me()).of_type(thief_ty);
                let tlen = match find.page(&mut raw, 0) {
                    Ok((count, _)) => count,
                    Err(_) => 0,
                };
                let thieves = [
                    Techno(raw[0]),
                    Techno(raw[1]),
                    Techno(raw[2]),
                    Techno(raw[3]),
                ];
                if tlen == 0 {
                    if send_order(house, &Order::queue_production(thief_ty)).is_ok() {
                        st(&S6_THIEF_Q, ld(&S6_THIEF_Q) + 1);
                        st(&S6_THIEF_FRAME, i64::from(frame()));
                        Line::new().text("ironmarshal: thief queued").log();
                    }
                } else if send_order(me(), &Order::move_to(&thieves[..tlen], Cell(ld(&INTEL_CELL))))
                    .is_ok()
                {
                    st(&S6_THIEF_DISP, ld(&S6_THIEF_DISP) + 1);
                    st(&S6_THIEF_FRAME, i64::from(frame()));
                }
            }
        }
        for _ in 0..8 {
            if mcv_pending {
                break;
            }
            if queued >= queue_cap
                || infantry + infantry2 + queued >= cap
                || !tier().may_train_combat(army)
                || (saving && infantry + infantry2 >= 6)
            {
                break;
            }
            // GGI deployed is the Allied anti-Rhino answer: target 6
            // instead of the generic AA/AT infantry 4.
            let inf2_target = if ld(&SIDE) == 1 { 6 } else { 4 };
            let slot = if !ty(INFANTRY2).is_none()
                && infantry2 < inf2_target
                && (ld(&SIDE) == 1 || infantry2 * 2 < infantry.max(4))
            {
                INFANTRY2
            } else {
                INFANTRY
            };
            if send_order(house, &Order::queue_production(ty(slot))).is_err() {
                break;
            }
            queued += 1;
            if slot == INFANTRY2 {
                infantry2 += 1;
            } else {
                infantry += 1;
            }
        }
        // Opening scout dog: one, early, cheap fog probe (Yuri
        // scouts with brutes from the infantry2 line instead).
        if OPEN_SCOUT_ON
            && tier().playbook
            && ld(&SIDE) != 2
            && !ty(SCOUT_UNIT).is_none()
            && count_standing(SCOUT_UNIT) == 0
            && ld(&OPEN_SCOUT_QUEUED) == 0
            && i64::from(frame()) < 6000
            && money >= 300
        {
            st(&OPEN_SCOUT_QUEUED, 1);
            if send_order(house, &Order::queue_production(ty(SCOUT_UNIT)))
                .is_ok()
            {
                Line::new()
                    .text("ironmarshal: opening scout dog queued")
                    .log();
            }
        }
        queue_engineer(money, army, false);
        // Hero (M5e-3): one, late, only with lab + spare money so it
        // never starves the army. Queue attempts are rate-limited;
        // unique-limit refusals are harmless.
        let frame = i64::from(frame());
        if HERO_ON
            && tier().playbook
            && !ty(HERO).is_none()
            && count_standing(LAB) > 0
            && count_standing(HERO) == 0
            && money >= tier().hero_money
            && army >= tier().hero_army
            && frame - ld(&HERO_QUEUED_FRAME) >= 2700
        {
            st(&HERO_QUEUED_FRAME, frame);
            if send_order(house, &Order::queue_production(ty(HERO))).is_ok() {
                Line::new().text("ironmarshal: hero queued").log();
            }
        }
    }
    // War factory: harvesters first (economy), then counter-composition
    // combat vehicles. Queue kept deep; multiple war factories speed
    // the same house queue.
    if count_standing(WAR_FACTORY) > 0 {
        if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
            if ld(&VEH_READY_SINCE) < 0 {
                st(&VEH_READY_SINCE, i64::from(frame()));
            }
            let _ = send_order(house, &Order::take_product(KIND_VEHICLE));
        } else {
            st(&VEH_READY_SINCE, -1);
        }
        let mut harvesters = count_standing(HARVESTER);
        let refineries = count_standing(REFINERY);
        // Rush-economy: Yuri slave miner IS the harvester (one
        // per deployed refinery, no extras queued); other sides
        // balance by claimed territory/ore/cash, max 4/refinery.
        let want = if YURI_SLAVE_ON
            && ld(&SIDE) == 2
            && ld(&ALLY_SEEN_MAX) == 0
            && i64::from(frame()) >= 15000
        {
            // Solo-gated: team seats Death1 44413 / Death7 29756
            // with slave cap, solo Yuri b1 -> b4 spent65934.
            // v2: want=refineries starved Yuri (defeated 22474,
            // slave peak 1); slave + at most one extra each.
            refineries * 2
        } else if HARV_BALANCE_ON {
            tier().harvester_target_balanced(refineries, count_standing(YARD), money, army)
        } else {
            tier().harvester_target_side(ld(&SIDE), refineries)
        };
        st(&S6_HARV_WANT, want);
        if harvesters > ld(&S6_HARV_PEAK) {
            st(&S6_HARV_PEAK, harvesters);
        }
        if YURI_SLAVE_ON
            && ld(&SIDE) == 2
            && ld(&ALLY_SEEN_MAX) == 0
            && i64::from(frame()) >= 15000
            && harvesters >= want
            && refineries > 0
        {
            st(&S6_YURI_EXTRA_BLK, ld(&S6_YURI_EXTRA_BLK) + 1);
        }
        // AA pipeline accounting (same lesson as aircraft):
        // standing count alone is blind to queued AA, so the
        // queue overshot the want (8 standing vs want 4 on
        // amazon) and the floor was never a floor. Effective AA
        // = standing + queued-not-delivered.
        if AA_FLOOR_ON && AA_PIPELINE_ON {
            let standing_aa = count_standing(ANTI_AIR);
            if standing_aa > ld(&AA_STANDING_PREV) {
                let delivered = standing_aa - ld(&AA_STANDING_PREV);
                st(&AA_PIPELINE, (ld(&AA_PIPELINE) - delivered).max(0));
            }
            st(&AA_STANDING_PREV, standing_aa);
            // A queued AA that never delivers (async refusal /
            // blocked vehicle queue) must not block the floor
            // for 12000 frames (amazon7: aa=0, pipe=2 stuck):
            // decay one pipeline slot per 1800 frames.
            if ld(&AA_PIPELINE) > 0 && i64::from(frame()) - ld(&AA_PIPELINE_SINCE) > 1800 {
                st(&AA_PIPELINE, ld(&AA_PIPELINE) - 1);
                st(&AA_PIPELINE_SINCE, i64::from(frame()));
            }
        }
        // Advanced/support pipeline accounting: effective counts
        // are standing + queued-not-delivered, deliveries drain
        // the pipeline, and a stuck slot decays after 1800
        // frames (async refusal / blocked queue).
        for (slot, pipe, prev, since) in [
            (
                VEHICLE2,
                &VEH2_PIPELINE,
                &VEH2_STANDING_PREV,
                &VEH2_PIPELINE_SINCE,
            ),
            (
                SUPPORT,
                &SUPPORT_PIPELINE,
                &SUPPORT_STANDING_PREV,
                &SUPPORT_PIPELINE_SINCE,
            ),
        ] {
            let standing = count_standing(slot);
            if standing > ld(prev) {
                st(pipe, (ld(pipe) - (standing - ld(prev))).max(0));
            }
            st(prev, standing);
            if ld(pipe) > 0 && i64::from(frame()) - ld(since) > 1800 {
                st(pipe, ld(pipe) - 1);
                st(since, i64::from(frame()));
            }
        }
        let (mut aa, mut veh, mut veh2, lab, radar) = (
            count_standing(ANTI_AIR) + if AA_PIPELINE_ON { ld(&AA_PIPELINE) } else { 0 },
            count_standing(VEHICLE),
            count_standing(VEHICLE2) + ld(&VEH2_PIPELINE),
            count_standing(LAB) > 0,
            count_standing(RADAR) > 0,
        );
        let mut support = count_standing(SUPPORT) + ld(&SUPPORT_PIPELINE);
        let mut vqueued = get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0);
        for _ in 0..8 {
            // Rules round: zombie replacement MCV bypasses the
            // vehicle queue cap -- queued_vehicles sat at 22+ in
            // the Allied cell, so the cap break fired before the
            // zombie check and no MCV ever queued even with
            // war+depot standing (decision death by queue order).
            let zombie_due = ZOMBIE_ON
                && count_standing(YARD) == 0
                && count_standing(MCV) == 0
                && (count_standing(DEPOT) > 0 || (ld(&SIDE) == 2 && count_standing(LAB) > 0))
                && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700;
            if vqueued >= queue_cap
                && !zombie_due
                && !(harvesters < want && vqueued < tier().queue_cap)
            {
                break;
            }
            // Playtest: expand like VERA AI -- a second MCV takes a
            // remote ore field once economy+army can afford it.
            // Crisis insurance: two-plus enemy houses converging
            // queue an escape MCV early; expansion_move drives it
            // to remote ore and deploys a second yard, so losing
            // the main yard (or its repack failing) is not death.
            let insurance = tier().playbook
                && ld(&ENEMY_HOUSES_NEAR) >= 2
                && i64::from(frame()) > 4500
                && money >= 1200
                && refineries >= 1
                && army >= 10
                && count_standing(YARD) < 2
                && count_standing(MCV) == 0
                && count_standing(DEPOT) > 0;
            // Zombie replacement MCV: yard and MCV both gone but
            // war factory + depot (Yuri: lab) survive -- a new MCV
            // is the only route back to a functioning base, ahead
            // of harvesters/combat and regardless of the expansion
            // money/army gates (credits idle otherwise).
            let zombie_mcv = ZOMBIE_ON
                && count_standing(YARD) == 0
                && count_standing(MCV) == 0
                && (count_standing(DEPOT) > 0
                    || (ld(&SIDE) == 2 && count_standing(LAB) > 0))
                // Queued MCV is not standing yet; throttle so the
                // queue loop does not stack replacement MCVs.
                && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700;
            let insurance_mcv = MCV_INSURANCE_ON
                && tier().playbook
                && ld(&SIDE) == 1
                && ld(&RELOCATIONS) == 2
                && count_standing(YARD) == 1
                && count_standing(MCV) == 0
                && count_standing(DEPOT) > 0
                && count_standing(WAR_FACTORY) > 0
                && army <= 24
                && ld(&INSURANCE_MCV_QUEUED) == 0
                && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700;
            let yard_cap = if ld(&MAP_SPAN) >= 180 { 3 } else { 2 };
            let expand = count_standing(YARD) < yard_cap
                && (insurance
                    || tier().playbook
                        && i64::from(frame()) - ld(&EXPAND_QUEUED_FRAME) >= 2700
                        && decision::expansion_mcv_wanted(
                            // 4v4: expansion never queues (depot late,
                            // money pinned); team variant lowers the
                            // frame/money/army gates by boosting the
                            // readings (depot prerequisite unchanged).
                            if EXPAND_TEAM_EARLY_ON && ld(&ALLY_SEEN_MAX) > 0 {
                                i64::from(frame()) + 3000
                            } else {
                                i64::from(frame())
                            },
                            if EXPAND_TEAM_EARLY_ON && ld(&ALLY_SEEN_MAX) > 0 {
                                money + 800
                            } else {
                                money
                            },
                            refineries,
                            if EXPAND_TEAM_EARLY_ON && ld(&ALLY_SEEN_MAX) > 0 {
                                army + 4
                            } else {
                                army
                            },
                            count_standing(YARD),
                            count_standing(MCV),
                            mode() == Mode::Defend,
                            count_standing(DEPOT) > 0
                                || (ld(&SIDE) == 2 && count_standing(LAB) > 0),
                        ));
            if mcv_pending && !zombie_mcv && !insurance_mcv {
                break;
            }
            let slot = if zombie_mcv || insurance_mcv {
                if MCV_PRIORITY_ON {
                    // Clear the vehicle queue ahead of the MCV:
                    // it sat behind 22 queued vehicles while the
                    // war factory was being wiped (Allied brutal).
                    // CancelProductionByType is all=false in the
                    // host: one queued unit per order, so burst.
                    for _ in 0..10 {
                        for cancel_slot in [HARVESTER, VEHICLE, ANTI_AIR, VEHICLE2, SUPPORT] {
                            if !ty(cancel_slot).is_none()
                                && send_order(house, &Order::cancel_production(ty(cancel_slot)))
                                    .is_ok()
                            {
                                st(&MCV_QUEUE_CANCELS, ld(&MCV_QUEUE_CANCELS) + 1);
                            }
                        }
                    }
                    Line::new()
                        .text("ironmarshal: mcv priority cancels ")
                        .num(ld(&MCV_QUEUE_CANCELS))
                        .text(" vqueued ")
                        .num(vqueued)
                        .log();
                }
                if MCV_FUND_ON && money < 3000 {
                    for _ in 0..10 {
                        for cancel_slot in [INFANTRY, INFANTRY2, ENGINEER, HERO] {
                            if !ty(cancel_slot).is_none()
                                && send_order(house, &Order::cancel_production(ty(cancel_slot)))
                                    .is_ok()
                            {
                                st(&MCV_QUEUE_CANCELS, ld(&MCV_QUEUE_CANCELS) + 1);
                            }
                        }
                    }
                    let mut sell_list = [Techno(NO_HANDLE); 8];
                    let mut sell_len = 0usize;
                    for slot in [LAB, RADAR] {
                        let mut found = [Techno(NO_HANDLE); 4];
                        let n = collect(slot, &mut found, 0);
                        for &building in &found[..n] {
                            if sell_len < sell_list.len() {
                                sell_list[sell_len] = building;
                                sell_len += 1;
                            }
                        }
                    }
                    if sell_len > 0 && send_order(house, &Order::sell(&sell_list[..sell_len])).is_ok() {
                        st(&MCV_FUND_SELLS, ld(&MCV_FUND_SELLS) + sell_len as i64);
                        Line::new()
                            .text("ironmarshal: mcv fund sold ")
                            .num(sell_len as i64)
                            .text(" money ")
                            .num(money)
                            .log();
                    }
                }
                st(&EXPAND_QUEUED_FRAME, i64::from(frame()));
                if zombie_mcv {
                    st(&ZOMBIE_MCV_QUEUED, ld(&ZOMBIE_MCV_QUEUED) + 1);
                    Line::new()
                        .text("ironmarshal: zombie replacement mcv queued")
                        .log();
                } else {
                    st(&INSURANCE_MCV_QUEUED, ld(&INSURANCE_MCV_QUEUED) + 1);
                    Line::new()
                        .text("ironmarshal: insurance mcv queued army ")
                        .num(army)
                        .log();
                }
                MCV
            } else if expand {
                st(&EXPAND_QUEUED_FRAME, i64::from(frame()));
                Line::new().text("ironmarshal: expansion mcv queued").log();
                MCV
            } else if POSTLAB_COMP_ON
                && lab
                && veh >= 4
                && (veh2 == 0 || support == 0)
                && tier().may_train_combat(army + vqueued)
            {
                // Post-lab composition: lab stood in the Allied
                // brutal cell but Prism/Mirage stayed 0 -- the
                // vehicle queue kept refilling AA/main while the
                // core died. First advanced/support unit jumps
                // the composition queue once a main core exists.
                if veh2 <= support { VEHICLE2 } else { SUPPORT }
            } else if harvesters < want && vqueued < 3 {
                // Harvester first when the queue is shallow; the old
                // harvesters+vqueued<want test starved harvesters
                // whenever combat filled the queue.
                HARVESTER
            } else if tier().may_train_combat(army + vqueued)
                || rich_spend
                || (AA_FLOOR_ON && AA_BYPASS_ON && aa_floor_due(aa, veh, radar))
            {
                // Playtest: AA was barely built. Remember enemy air
                // for a long window and keep a standing AA floor
                // once radar/airforce stands, not only reactively.
                // The floor also bypasses the hoard cap: Yuri
                // brutal sat at army 38-48 with aa=0 all match
                // because infantry inflated the army past the cap
                // before radar stood.
                let eff_air = eff_air_count(radar);
                st(&AA_FLOOR, decision::aa_want(eff_air, ld(&SIDE)));
                match decision::pick_vehicle(
                    tier(),
                    ld(&SIDE),
                    eff_air,
                    ld(&ENEMY_VEH),
                    ld(&ENEMY_INF),
                    aa,
                    veh,
                    veh2,
                    support,
                    lab,
                    money,
                    AA_FLOOR_ON,
                ) {
                    decision::VehiclePick::AntiAir if !ty(ANTI_AIR).is_none() => ANTI_AIR,
                    decision::VehiclePick::Advanced => VEHICLE2,
                    // Support prerequisites: V3 needs radar, Mirage /
                    // Magnetron need the lab; fall back to main armor
                    // instead of queueing a refused order.
                    decision::VehiclePick::Support
                        if !ty(SUPPORT).is_none() && (if ld(&SIDE) == 0 { radar } else { lab }) =>
                    {
                        SUPPORT
                    }
                    _ => VEHICLE,
                }
            } else {
                break;
            };
            if send_order(house, &Order::queue_production(ty(slot))).is_err() {
                break;
            }
            vqueued += 1;
            if MCV_PRIORITY_ON && slot == MCV && count_standing(YARD) <= 1 {
                // Nothing queues behind the replacement MCV.
                break;
            }
            if slot == HARVESTER {
                harvesters += 1;
            }
            match slot {
                ANTI_AIR => {
                    aa += 1;
                    st(&QUEUED_AA, ld(&QUEUED_AA) + 1);
                    if AA_FLOOR_ON {
                        if AA_PIPELINE_ON && ld(&AA_PIPELINE) == 0 {
                            st(&AA_PIPELINE_SINCE, i64::from(frame()));
                        }
                        if AA_PIPELINE_ON {
                            st(&AA_PIPELINE, ld(&AA_PIPELINE) + 1);
                        }
                        if !tier().may_train_combat(army) && !rich_spend {
                            st(&AA_FLOOR_BYPASS, ld(&AA_FLOOR_BYPASS) + 1);
                        }
                    }
                }
                VEHICLE => veh += 1,
                VEHICLE2 => {
                    if veh < 12 {
                        st(&VEH2_BLOCK_MAINCORE, ld(&VEH2_BLOCK_MAINCORE) + 1);
                    }
                    st(&VEH2_QUEUED, ld(&VEH2_QUEUED) + 1);
                    if ld(&VEH2_PIPELINE) == 0 {
                        st(&VEH2_PIPELINE_SINCE, i64::from(frame()));
                    }
                    st(&VEH2_PIPELINE, ld(&VEH2_PIPELINE) + 1);
                    veh2 += 1;
                }
                SUPPORT => {
                    if veh < 12 {
                        st(&VEH2_BLOCK_MAINCORE, ld(&VEH2_BLOCK_MAINCORE) + 1);
                    }
                    st(&SUPPORT_QUEUED, ld(&SUPPORT_QUEUED) + 1);
                    if ld(&SUPPORT_PIPELINE) == 0 {
                        st(&SUPPORT_PIPELINE_SINCE, i64::from(frame()));
                    }
                    st(&SUPPORT_PIPELINE, ld(&SUPPORT_PIPELINE) + 1);
                    support += 1;
                }
                _ => {}
            }
            if matches!(slot, VEHICLE | VEHICLE2 | ANTI_AIR | SUPPORT) {
                st(&QUEUED_VEHICLES, ld(&QUEUED_VEHICLES) + 1);
            }
        }
    }
    // Aircraft line (M5e-1 + air-line round). Diagnosis: the old
    // money gate (fast 2000 / slow 5000) never fired -- production
    // cost is paid over build time and the ground/building queues
    // pin credits near zero, so money >= gate and radar/lab
    // standing never align (amazon seed7: money 5356 at frame
    // 3015 before radar, <=401 at every status line after the lab
    // stood; Allied seat peak sample 1274 < 2000). Lowering the
    // gate queued three Kirovs at once and drained the building
    // fund (multi-front v2: amazon7 buildings 24 -> 9, reverted).
    // Fix, same shape as superweapon buildings: no money gate,
    // ONE aircraft at a time, late-economy gate (refineries >= 3,
    // army floor), attempts throttled. The aircraft factory is
    // its own queue; a single 1200-2000 credit airframe paid over
    // build time is absorbable, three at once was not.
    let fast_air = SIDES[ld(&SIDE).max(0) as usize].fast_air;
    if get(house, Prop::Factory_Aircraft_Ready).unwrap_or(0) != 0 {
        let _ = send_order(house, &Order::take_product(KIND_AIRCRAFT));
    }
    if AIR_ON && tier().playbook && !ty(AIRCRAFT).is_none() && count_standing(RADAR) > 0 {
        st(&AIR_EVALS, ld(&AIR_EVALS) + 1);
        // Pipeline accounting (see AIR_PIPELINE): produced
        // airframes decrement, deaths do not; a pipeline stuck
        // 12000 frames with no delivery was refused async, reset.
        let standing_air = count_standing(AIRCRAFT);
        if standing_air > ld(&AIR_STANDING_PREV) {
            let delivered = standing_air - ld(&AIR_STANDING_PREV);
            st(&AIR_PIPELINE, (ld(&AIR_PIPELINE) - delivered).max(0));
            st(&AIR_PIPELINE_SINCE, i64::from(frame()));
        }
        st(&AIR_STANDING_PREV, standing_air);
        if ld(&AIR_PIPELINE) > 0 && i64::from(frame()) - ld(&AIR_PIPELINE_SINCE) > 12000 {
            st(&AIR_PIPELINE, 0);
        }
        let wing_have = standing_air
            + ld(&AIR_PIPELINE).max(get(house, Prop::Factory_Aircraft_Queued).unwrap_or(0));
        let wing_target = if fast_air { 4 } else { 2 };
        let frame = i64::from(frame());
        if (fast_air || count_standing(LAB) > 0) && army >= tier().air_army {
            if money > ld(&AIR_MONEY_MAX) {
                st(&AIR_MONEY_MAX, money);
            }
            if money < if fast_air { tier().air_money } else { 5000 } {
                st(&AIR_BLOCK_MONEY, ld(&AIR_BLOCK_MONEY) + 1);
            }
        }
        if (fast_air || count_standing(LAB) > 0)
            && army >= tier().air_army
            && count_standing(REFINERY) >= 3
            && wing_have < wing_target
            && frame - ld(&AIR_QUEUE_FRAME) >= 900
            && mode() != Mode::Defend
        {
            st(&AIR_QUEUE_FRAME, frame);
            if send_order(house, &Order::queue_production(ty(AIRCRAFT))).is_ok() {
                st(&AIR_QUEUED, ld(&AIR_QUEUED) + 1);
                if ld(&AIR_PIPELINE) == 0 {
                    st(&AIR_PIPELINE_SINCE, frame);
                }
                st(&AIR_PIPELINE, ld(&AIR_PIPELINE) + 1);
                Line::new()
                    .text("ironmarshal: aircraft queued wing_have ")
                    .num(wing_have)
                    .text(" money ")
                    .num(money)
                    .text(" count ")
                    .num(ld(&AIR_QUEUED))
                    .log();
            } else {
                st(&AIR_ORDER_ERR, ld(&AIR_ORDER_ERR) + 1);
            }
        }
    }
    // Navy (playtest): keep a small fleet when a shipyard stands.
    if tier().playbook
        && !ty(NAVAL).is_none()
        && count_standing(SHIPYARD) > 0
        && ld(&WATER_NEAR) >= 8
    {
        if get(house, Prop::Factory_Naval_Ready).unwrap_or(0) != 0 {
            let _ = send_order(house, &Order::take_product(4));
        }
        // One queue per visit: Factory_Naval_Queued does not
        // reflect same-visit orders, so the old 3-loop overshot
        // the cap (6 destroyers seen). Fleet cap counts capital
        // ships too.
        for _ in 0..1 {
            let queued = get(house, Prop::Factory_Naval_Queued).unwrap_or(0);
            if count_standing(NAVAL) + count_standing(NAVAL2) + queued >= 4 || money < 1500 {
                break;
            }
            // Capital ship (Dreadnought / Carrier) as the second
            // naval slot once the screen exists; Yuri has none, its
            // naval2 aliases the Boomer and is skipped by handle.
            let capital = !ty(NAVAL2).is_none()
                && ty(NAVAL2).0 != ty(NAVAL).0
                && count_standing(NAVAL) >= 2
                && count_standing(NAVAL2) < 2
                && money >= 2500;
            let slot = if capital { NAVAL2 } else { NAVAL };
            if send_order(house, &Order::queue_production(ty(slot))).is_err() {
                break;
            }
            st(&NAVAL_QUEUED, ld(&NAVAL_QUEUED) + 1);
        }
    }
}
