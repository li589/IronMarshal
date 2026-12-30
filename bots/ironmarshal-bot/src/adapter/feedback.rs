//! Asynchronous order refusal; successful enqueue is not execution.

use crate::*;

pub(crate) const ON_REFUSED: i32 = 1;

pub(crate) fn on_refused(r: &EventRecord) {
    if r.house == ld(&ME) {
        let frame = i64::from(frame());
        if frame - ld(&PLACE_LOG_FRAME) >= 900 {
            st(&PLACE_LOG_FRAME, frame);
            Line::new()
                .text("ironmarshal: refused cmd ")
                .num(r.value)
                .text(" reason ")
                .num(r.value2)
                .log();
        }
    }
    if r.house == ld(&ME) && r.value == Command::QueueProduction as i64 {
        st(&QUEUE_REFUSED, ld(&QUEUE_REFUSED) + 1);
    }
    if r.house == ld(&ME)
        && r.value != Command::QueueProduction as i64
        && r.value != Command::LaunchSuperWeapon as i64
        && r.value != Command::PlaceReadyBuilding as i64
    {
        st(&REFUSED_OTHER, ld(&REFUSED_OTHER) + 1);
    }
    if r.house == ld(&ME) && r.value == Command::LaunchSuperWeapon as i64 {
        st(&SW_REFUSED, ld(&SW_REFUSED) + 1);
    }
    if r.house == ld(&ME)
        && r.value == Command::PlaceReadyBuilding as i64
        && r.value2 == REASON_CANNOT_PLACE
    {
        st(&PLACE_FAILS, ld(&PLACE_FAILS) + 1);
    }
}
