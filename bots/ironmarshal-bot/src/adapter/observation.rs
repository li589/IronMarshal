//! Small observations and shared viewpoint filters; no orders are sent here.

use crate::{Cell, Find, House, Op, Prop, Relation, Techno, get};

/// An owned yard can exist before its cell can be read. Preserve that case:
/// it must not run yard-loss recovery or the healthy build/attack loop.
#[derive(Clone, Copy)]
pub(crate) enum Home {
    Missing,
    Unavailable,
    Placed(Cell),
}

pub(crate) fn observe_home(yard: Techno) -> Home {
    if yard.is_none() {
        Home::Missing
    } else {
        match get(yard, Prop::Cell) {
            Ok(cell) => Home::Placed(Cell(cell)),
            Err(_) => Home::Unavailable,
        }
    }
}

/// `seen_by` binds the view; `Visible` is still required to enforce fog.
#[inline(always)]
pub(crate) fn visible_enemies(house: House) -> Find {
    Find::objects()
        .seen_by(house)
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
}
