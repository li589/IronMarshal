//! Deploy the MCV, keeping its footprint clear when the order is refused.

use crate::*;

pub(crate) fn deploy() {
    let frame = i64::from(frame());
    if frame - ld(&DEPLOY_FRAME) < 60 {
        return;
    }
    st(&DEPLOY_FRAME, frame);
    let mcv = owned(me(), ty(MCV));
    if !mcv.is_none() {
        // Deploy can refuse in place (packed yard cell after a
        // crisis sell, ore cell blocked): alternate deploy with a
        // short move to a ring offset so the MCV finds open ground
        // instead of refusing forever (bench: cmd 6 refused every
        // 900 frames, money piling with no yard).
        // Wait for the MCV to stand still first: deploy_mcv is refused
        // while the unit is moving (nav_com set), and the retry moves were
        // re-issued faster than the MCV travels (about 60 frames a cell),
        // so it never stopped and every deploy refused (yuri relocation:
        // 7800 frames of refused deploys while the MCV orbited 103,62).
        if get(mcv, Prop::Moving).unwrap_or(0) != 0 {
            // A unit that reports Moving but has not changed cell for 300
            // frames is stuck, not travelling: fall through and retry.
            let cell = get(mcv, Prop::Cell).map(Cell).ok().map_or(0, |c| c.0);
            if ld(&DEPLOY_WAIT_CELL) == cell && frame - ld(&DEPLOY_WAIT_AT) >= 300 {
                st(&DEPLOY_WAIT_CELL, 0);
            } else {
                if ld(&DEPLOY_WAIT_CELL) != cell {
                    st(&DEPLOY_WAIT_CELL, cell);
                    st(&DEPLOY_WAIT_AT, frame);
                }
                return;
            }
        }
        let tries = ld(&DEPLOY_TRIES) + 1;
        st(&DEPLOY_TRIES, tries);
        // Crisis-survival: the whole-army escort guarding the MCV
        // surrounds it and blocks the deploy footprint (seed13:
        // arrived 28516, deploy refused for 11000 frames, buildings
        // stuck at 1 with 9521 credits unspent). Scatter the escort
        // to a 12-cell ring before deploying; AA stays in range of
        // the new yard without standing on it.
        // Deploy deadline: past a dozen tries the escort scatter
        // runs twice as often -- a packed MCV that cannot deploy
        // is the disadvantage loop's dead economy, so clearing
        // the footprint outranks keeping the escort formed.
        if tries % 6 == 4 || (tries >= 12 && tries % 3 == 1) {
            if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                let mut army = [Techno(NO_HANDLE); 96];
                let mut len = collect_army(&mut army);
                len = collect(HARVESTER, &mut army, len);
                len = collect(ENGINEER, &mut army, len);
                let offsets = [(12i64, 0i64), (-12, 0), (0, 12), (0, -12)];
                for (i, &unit) in army[..len].iter().enumerate() {
                    let (dx, dy) = offsets[i % 4];
                    let dest = Cell::at(
                        (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                        (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                    );
                    let _ = send_order(me(), &Order::attack_move(&[unit], dest));
                }
                st(&DEPLOY_FRAME, frame + 180);
                Line::new()
                    .text("ironmarshal: crisis escort scatter for deploy units ")
                    .num(len as i64)
                    .log();
                return;
            }
        }
        // Bad destination recovery: a dozen refused deploys means the
        // destination ground cannot hold the yard (ore field, cliff, shore
        // pocket; the yuri air-crisis destination 107,64 refused for 7800
        // frames while the MCV orbited). Walk back to the old yard cell,
        // which is known buildable ground: the yard stood there.
        if tries >= 12 {
            let prev = ld(&PREV_YARD_CELL);
            if prev != 0 {
                if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                    if cell.x() == 0 && cell.y() == 0 {
                        // Off-map / limbo cell: nothing to deploy onto.
                        return;
                    }
                    if distance2(cell, Cell(prev)) > 16 {
                        if tries % 3 == 0 {
                            let _ = send_order(me(), &Order::move_to(&[mcv], Cell(prev)));
                            st(&DEPLOY_FRAME, frame + 240);
                            Line::new()
                                .text("ironmarshal: deploy retry back to old yard tries ")
                                .num(tries)
                                .log();
                            return;
                        }
                    } else {
                        st(&DEPLOY_TRIES, 0);
                    }
                }
            }
        }
        if tries % 3 == 0 {
            if let Ok(cell) = get(mcv, Prop::Cell).map(Cell) {
                // Escalating search radius: fixed +-6/8 offsets can
                // orbit a deploy-refusing cell forever (4v4 Death:
                // Allied seat arrived 14686, still undeployed at
                // 29986+, spent frozen at 26k -- a whole seat lost
                // to a bad destination). Widen the ring every six
                // retry moves, up to 42 cells, so the MCV walks
                // out of ore/cliff/water-edge pockets.
                let radius = (6 + (tries / 9) * 6).min(42);
                let offsets = [
                    (radius, 0i64),
                    (-radius, 0),
                    (0, radius),
                    (0, -radius),
                    (radius, radius),
                    (-radius, -radius),
                    (radius, -radius),
                    (-radius, radius),
                ];
                let (dx, dy) = offsets[(tries / 3 % 8) as usize];
                let dest = Cell::at(
                    (i64::from(cell.x()) + dx).clamp(2, 249) as u16,
                    (i64::from(cell.y()) + dy).clamp(2, 249) as u16,
                );
                let _ = send_order(me(), &Order::move_to(&[mcv], dest));
                st(&DEPLOY_FRAME, frame + radius * 30);
                Line::new()
                    .text("ironmarshal: deploy retry move tries ")
                    .num(tries)
                    .text(" mcv ")
                    .num(i64::from(cell.x()))
                    .text(",")
                    .num(i64::from(cell.y()))
                    .text(" dest ")
                    .num(i64::from(dest.x()))
                    .text(",")
                    .num(i64::from(dest.y()))
                    .log();
                return;
            }
        }
        let _ = send_order(me(), &Order::deploy_mcv(&[mcv]));
        return;
    }
    // Fallback (e.g. a side whose MCV type name differs): try deploying
    // each owned vehicle; only the MCV accepts.
    let mut find =
        Find::objects()
            .owned_by(me())
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64);
    let mut page = [NO_HANDLE; 16];
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let _ = send_order(me(), &Order::deploy_mcv(&[Techno(raw)]));
        }
    }
}
