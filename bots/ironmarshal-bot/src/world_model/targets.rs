//! Applicable targets from fresh visible hostile buildings.

use crate::*;

pub(crate) fn kd_pick_enemy_building(from: Cell) -> Option<(Techno, Cell)> {
    let mut find = visible_enemies(me())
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
