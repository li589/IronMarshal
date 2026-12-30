//! Compile-time policy for the active Bot. No SDK, mutable state, or I/O.

pub(crate) const VISIT_FRAMES: i32 = 15;
pub(crate) const JIT_SETTLE_FRAMES: i64 = 120;

pub(crate) const fn aircraft_cap(side: i64, airfields: i64) -> i64 {
    if side == 1 {
        let parking = airfields * 4;
        if parking < 4 { parking } else { 4 }
    } else {
        16
    }
}

pub(crate) const fn ground_wave_cooldown(side: i64) -> i64 {
    if side == 2 { 1200 } else { 2400 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allied_aircraft_never_outnumber_parking_or_one_wing() {
        assert_eq!(aircraft_cap(1, 0), 0);
        assert_eq!(aircraft_cap(1, 1), 4);
        assert_eq!(aircraft_cap(1, 4), 4);
        assert_eq!(aircraft_cap(2, 1), 16);
    }

    #[test]
    fn keep_the_tested_ground_wave_timing_per_faction() {
        assert_eq!(ground_wave_cooldown(0), 2400);
        assert_eq!(ground_wave_cooldown(1), 2400);
        assert_eq!(ground_wave_cooldown(2), 1200);
    }

    #[test]
    fn production_observes_more_than_one_visit_before_resubmitting() {
        assert_eq!((VISIT_FRAMES, JIT_SETTLE_FRAMES), (15, 120));
    }
}
