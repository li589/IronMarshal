//! Applicable targets from the visible enemy buildings the last scan saw.

use crate::*;

pub(crate) const BUILDING_SLOTS: usize = 8;

/// Strategic weight of a hostile building type.
pub(crate) fn building_weight(bt: i64) -> i64 {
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
            if ld(&TYPES[side][slot]) == bt && bt != 0 {
                return ws;
            }
        }
    }
    4
}

/// Best fresh visible hostile building for `from`. The 45-frame scan refreshes
/// the candidates, so the picker itself costs no world search.
pub(crate) fn kd_pick_enemy_building(from: Cell) -> Option<(Techno, Cell)> {
    let n = ld(&ENEMY_BLD_N).clamp(0, BUILDING_SLOTS as i64) as usize;
    let mut best: Option<(Techno, Cell, i64)> = None;
    for i in 0..n {
        let base = i * 3;
        let handle = ld(&ENEMY_BLD_SLOTS[base]);
        if handle == 0 {
            continue;
        }
        let b = Techno(handle);
        if get(b, on_map()).unwrap_or(0) == 0 {
            continue;
        }
        let cell = Cell(ld(&ENEMY_BLD_SLOTS[base + 1]));
        let w = ld(&ENEMY_BLD_SLOTS[base + 2]);
        let score = w * 100_000 - distance2(cell, from) * 8;
        if best.map_or(true, |(_, _, bs)| score > bs) {
            best = Some((b, cell, score));
        }
    }
    best.map(|(b, c, _)| (b, c))
}
