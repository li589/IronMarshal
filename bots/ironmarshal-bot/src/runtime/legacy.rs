//! The retained pre-doctrine scheduler, never run alongside the active policy.

use crate::*;

pub(super) fn tick(house: House, yard: Techno) {
    if yard.is_none() {
        if ld(&RELOCATE_CELL) != 0 && relocate_move() {
            return;
        }
        if count_standing(MCV) > 0 {
            deploy();
            return;
        }
        // Zombie seat (Allied brutal 27015: yard wiped 27-30k,
        // war/barracks/refinery/lab/radar still standing, army 12,
        // credits piling to 11752 -- tick() only called deploy(),
        // which has no MCV to deploy, so every surviving factory
        // idled and the seat died as buildings 0 / objects 0
        // limbo). Without a yard no new buildings can queue, but
        // existing factories still produce: train (replacement
        // MCV first when war+depot survive), defend with strategy
        // anchored on a surviving building, place any ready
        // building. Only when nothing productive stands is the
        // seat truly dead.
        if ZOMBIE_ON {
            let mut anchor = Cell(0);
            for slot in [WAR_FACTORY, BARRACKS, REFINERY, LAB, RADAR, DEPOT, POWER] {
                let b = owned(house, ty(slot));
                if !b.is_none() {
                    if let Ok(cell) = get(b, Prop::Cell).map(Cell) {
                        anchor = cell;
                        break;
                    }
                }
            }
            if anchor.0 != 0 {
                st(&ZOMBIE_VISITS, ld(&ZOMBIE_VISITS) + 1);
                st(&ZOMBIE_ANCHOR, anchor.0);
                if ld(&ZOMBIE_VISITS) == 1 {
                    Line::new()
                        .text("ironmarshal: zombie recovery anchor ")
                        .num(i64::from(anchor.x()))
                        .text(",")
                        .num(i64::from(anchor.y()))
                        .text(" war/bar/ref/lab/depot ")
                        .num(count_standing(WAR_FACTORY))
                        .text("/")
                        .num(count_standing(BARRACKS))
                        .text("/")
                        .num(count_standing(REFINERY))
                        .text("/")
                        .num(count_standing(LAB))
                        .text("/")
                        .num(count_standing(DEPOT))
                        .log();
                }
                train();
                if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0
                    || get(house, Prop::Factory_Defense_Ready).unwrap_or(0) != 0
                {
                    build(anchor);
                }
                let visit = ld(&VISITS);
                st(&VISITS, visit + 1);
                // Ops throttle: zombie strategy every 4th visit
                // (Death1 seat stopped on ops budget at 53716
                // with every-2nd-visit strategy stacked on train).
                if visit % 4 == 3 && budget_left() > 200_000 {
                    strategy(anchor);
                }
                return;
            }
        }
        deploy();
        return;
    }
    let Ok(yard_cell) = get(yard, Prop::Cell).map(Cell) else {
        if ld(&RELOCATE_CELL) != 0 {
            Line::new()
                .text("ironmarshal: relocate yard cell err yard ")
                .num(yard.0)
                .text(" mcvs ")
                .num(count_standing(MCV))
                .log();
            // Yard is gone/limbo but still the first owned match:
            // drive the MCV directly instead of idling.
            if relocate_move() {
                return;
            }
        }
        return;
    };
    if relocation_step(house, yard, yard_cell) {
        return;
    }
    let visit = ld(&VISITS);
    st(&VISITS, visit + 1);
    // Train every visit so production queues never idle between jobs;
    // build and strategy alternate.
    train();
    if tier().both_jobs {
        // Hard tier reacts faster: build and strategy every visit
        // instead of alternating.
        build(yard_cell);
        strategy(yard_cell);
    } else if visit % 2 == 0 {
        build(yard_cell);
    } else {
        strategy(yard_cell);
    }
}

/// Crisis relocation flow shared by both schedulers: the 450-frame
/// footprint-clear pack delay, then one UndeployBuilding pack order.
/// True while the relocation owns the tick (pack delay or pack wait).
pub(super) fn relocation_step(house: House, yard: Techno, yard_cell: Cell) -> bool {
    // Crisis pack delay: keep the yard footprint clear. Running
    // the normal jobs here let strategy recall the army onto the
    // yard (1v3 hard: own_near 8 / enemy_near 6 at pack time, MCV
    // unlimbo refused, refund paid, no MCV). Re-scatter every 90
    // frames and skip train/build/strategy until the pack order.
    if ld(&RELOCATE_CELL) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) < 450 {
        if i64::from(frame()) - ld(&RELOCATE_ESCORT_FRAME) >= 90 {
            st(&RELOCATE_ESCORT_FRAME, i64::from(frame()));
            let mut units = [Techno(NO_HANDLE); 96];
            let mut len = collect_army(&mut units);
            len = collect(HARVESTER, &mut units, len);
            len = collect(ENGINEER, &mut units, len);
            for (i, &unit) in units[..len].iter().enumerate() {
                // Only footprint blockers scatter; the rest guard
                // the yard so it is not shot apart mid-pack (1v3:
                // whole-army scatter left the yard naked, it died
                // during the selling mission, no MCV).
                let on_footprint = get(unit, Prop::Cell)
                    .map(Cell)
                    .is_ok_and(|c| distance2(c, yard_cell) <= 9);
                if !on_footprint {
                    // Defend from an 8-cell ring: guarding the yard
                    // itself clusters the escort back onto the
                    // footprint and blocks the MCV unlimbo cell.
                    let offsets = [(8i64, 0i64), (-8, 0), (0, 8), (0, -8)];
                    let (dx, dy) = offsets[i % 4];
                    let ring = Cell::at(
                        (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = send_order(house, &Order::attack_move(&[unit], ring));
                    continue;
                }
                let offsets = [(16i64, 0i64), (-16, 0), (0, 16), (0, -16)];
                let (dx, dy) = offsets[i % 4];
                let ring = Cell::at(
                    (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
                );
                let _ = send_order(house, &Order::move_to(&[unit], ring));
            }
        }
        return true;
    }
    // Crisis two-phase pack, phase 2: escort scattered 450 frames
    // ago, now pack the yard up into its MCV. This must be the
    // UndeployBuilding order, not SellBuilding: a plain sell of a
    // construction yard is only a refund sale (no ArchiveTarget /
    // explicit undeploy route, so `qualifying_undeploy` fails and
    // no MCV ever appears -- 1v3 hard probe yards 0 / mcv 0, and
    // Logan saw the yard simply sold in a live game). The undeploy
    // order takes the delegated-redeploy route and converts.
    if ld(&RELOCATE_CELL) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) >= 450 {
        // Pack once: re-issuing every tick restarts the selling
        // mission and the MCV never unlimboes.
        if ld(&RELOCATE_YARD_SOLD) == 0 {
            st(&RELOCATE_YARD_SOLD, 1);
            let packed = send_order(house, &Order::new(Command::UndeployBuilding, 0, 0, &[yard]))
                .is_ok();
            let mut army = [Techno(NO_HANDLE); 96];
            let alen = collect_army(&mut army);
            let own_near = army[..alen]
                .iter()
                .filter(|&&u| {
                    get(u, Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, yard_cell) <= 25)
                })
                .count();
            Line::new()
                .text("ironmarshal: crisis yard undeploy order ok ")
                .num(i64::from(packed))
                .text(" yard_hp ")
                .num(get(yard, Prop::HealthPercent).unwrap_or(-1))
                .text(" enemy_near ")
                .num(get(yard, Prop::NearbyEnemyCount).unwrap_or(-1))
                .text(" own_near ")
                .num(own_near as i64)
                .text(" yard ")
                .num(i64::from(yard_cell.x()))
                .text(",")
                .num(i64::from(yard_cell.y()))
                .log();
            if !packed {
                // MCVRedeploy off or yard cannot pack: abort the
                // relocation instead of idling with a live yard.
                st(&RELOCATE_CELL, 0);
                Line::new()
                    .text("ironmarshal: crisis undeploy refused, relocation aborted")
                    .log();
            }
        } else if i64::from(frame()) % 150 < 15 {
            Line::new()
                .text("ironmarshal: crisis pack wait yard_hp ")
                .num(get(yard, Prop::HealthPercent).unwrap_or(-1))
                .text(" mcvs ")
                .num(count_standing(MCV))
                .text(" since ")
                .num(i64::from(frame()) - ld(&RELOCATE_SINCE))
                .log();
        }
        if ld(&RELOCATE_YARD_SOLD) != 0 && i64::from(frame()) - ld(&RELOCATE_SINCE) > 1800 {
            // Yard still standing long after the pack order: the
            // selling mission never completed. Abort and resume
            // normal play rather than freezing every job.
            st(&RELOCATE_CELL, 0);
            Line::new()
                .text("ironmarshal: crisis yard still standing, relocation aborted")
                .log();
        }
        return true;
    }
    false
}
