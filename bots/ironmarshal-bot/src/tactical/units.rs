//! Active support-arm micro: long-range support vehicles (V3 / Mirage /
//! Magnetron) step back toward home when enemies close in instead of
//! face-tanking, and re-acquire at range on their next order.

use crate::*;

const SUPPORT_STEP: i64 = 6;

pub(crate) fn kd_support_standoff(yard_cell: Cell, frame: i64) {
    if !KD_SUPPORT_ON || frame - ld(&KD_SUPPORT_AT) < 300 || budget_left() <= 250_000 {
        return;
    }
    st(&KD_SUPPORT_AT, frame);
    let mut sup = [Techno(NO_HANDLE); 32];
    let len = collect(SUPPORT, &mut sup, 0).min(32);
    if len as i64 > ld(&S5_SUPPORT_SEEN) {
        st(&S5_SUPPORT_SEEN, len as i64);
    }
    for &unit in &sup[..len] {
        if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) == 0 {
            continue;
        }
        if get(unit, Prop::Moving).unwrap_or(0) != 0 {
            continue;
        }
        let m = get(unit, Prop::Mission).unwrap_or(-1);
        if m == Mission::Move as i64 || m == Mission::AttackMove as i64 {
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        let dx = i64::from(yard_cell.x()) - i64::from(cell.x());
        let dy = i64::from(yard_cell.y()) - i64::from(cell.y());
        let adx = dx.abs().max(1);
        let ady = dy.abs().max(1);
        let nx = (i64::from(cell.x()) + dx * SUPPORT_STEP / adx.max(ady)).clamp(0, 511) as u16;
        let ny = (i64::from(cell.y()) + dy * SUPPORT_STEP / adx.max(ady)).clamp(0, 511) as u16;
        if nx == cell.x() && ny == cell.y() {
            continue;
        }
        if send_order(me(), &Order::move_to(&[unit], Cell::at(nx, ny))).is_ok() {
            st(&S5_STANDOFF, ld(&S5_STANDOFF) + 1);
            Line::new()
                .text("ironmarshal: support standoff count ")
                .num(ld(&S5_STANDOFF))
                .log();
        }
    }
}
