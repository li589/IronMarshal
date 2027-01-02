//! Read-only SDK helpers for owned objects and the per-visit count cache.

use crate::*;

pub(crate) fn owned(house: House, ty: TypeRef) -> Techno {
    if ty.is_none() {
        return Techno(NO_HANDLE);
    }
    Techno(Find::objects().owned_by(house).of_type(ty).first())
}

/// Owned object that is actually on the map (excludes factory-held
/// limbo products whose Cell reads 0,0).
pub(crate) fn owned_on_map(house: House, ty: TypeRef) -> Techno {
    if ty.is_none() {
        return Techno(NO_HANDLE);
    }
    Techno(
        Find::objects()
            .owned_by(house)
            .of_type(ty)
            .where_prop(on_map(), Op::Eq, 1)
            .first(),
    )
}

pub(crate) fn side_of(house: House) -> Option<usize> {
    (0..SIDES.len()).find(|&side| {
        [MCV, YARD, INFANTRY, VEHICLE]
            .iter()
            .any(|&slot| !owned(house, TypeRef(ld(&TYPES[side][slot]))).is_none())
    })
}

/// Standing (on-map) count of one of the bot's types. The factory-held
/// off-map building is excluded by the OnMap filter.
pub(crate) fn count_standing(slot: usize) -> i64 {
    // Ops throttle: train + build/strategy run in the same visit
    // and each recounts every slot; cache standing counts per
    // frame. Standing counts change at most a unit exit per
    // frame, so a same-frame cache is exact enough for queueing.
    let now = i64::from(frame());
    if ld(&COUNT_FRAME) != now {
        st(&COUNT_FRAME, now);
        for cached in COUNT_CACHE.iter() {
            st(cached, -1);
        }
    } else if ld(&COUNT_CACHE[slot]) >= 0 {
        return ld(&COUNT_CACHE[slot]);
    }
    let t = ty(slot);
    if t.is_none() {
        st(&COUNT_CACHE[slot], 0);
        return 0;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut total = 0i64;
    loop {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        total += count as i64;
        if next == 0 {
            break;
        }
        after = next;
    }
    st(&COUNT_CACHE[slot], total);
    total
}

pub(crate) fn collect(slot: usize, army: &mut [Techno], mut len: usize) -> usize {
    let t = ty(slot);
    if t.is_none() {
        return len;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 16];
    let mut after = 0;
    while len < army.len() {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &unit in &page[..count] {
            if len < army.len() {
                army[len] = Techno(unit);
                len += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    len
}


pub(crate) fn army_size() -> i64 {
    count_standing(INFANTRY)
        + count_standing(INFANTRY2)
        + count_standing(VEHICLE)
        + count_standing(VEHICLE2)
        + count_standing(ANTI_AIR)
        + count_standing(SUPPORT)
}

pub(crate) fn distance2(a: Cell, b: Cell) -> i64 {
    let dx = i64::from(a.x()) - i64::from(b.x());
    let dy = i64::from(a.y()) - i64::from(b.y());
    dx * dx + dy * dy
}
