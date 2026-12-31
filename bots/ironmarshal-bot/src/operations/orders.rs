//! Unit-order channel leases stored in runtime statics.

use crate::*;

const LEASE_SLOTS: usize = 48;

fn find_slot(handle: i64, frame: i64) -> Option<usize> {
    let mut free = None;
    for i in 0..LEASE_SLOTS {
        let h = ld(&KD_LEASE_HANDLE[i]);
        if h == handle {
            return Some(i);
        }
        if free.is_none() && (h == 0 || ld(&KD_LEASE_UNTIL[i]) <= frame) {
            free = Some(i);
        }
    }
    free
}

/// Whether `owner` may issue an order to `unit` at `frame`: true when the
/// unit has no active lease, the lease belongs to the same owner, or the
/// requester has at least that priority.
pub(crate) fn lease_can_claim(unit: Techno, owner: OrderOwner, frame: i64) -> bool {
    if !plan::DOCTRINE.lease_arbiter {
        return unit.0 != 0;
    }
    if unit.0 == 0 {
        return false;
    }
    let mut lease = OrderLease { handle: unit.0, ..OrderLease::default() };
    for i in 0..LEASE_SLOTS {
        if ld(&KD_LEASE_HANDLE[i]) == unit.0 && ld(&KD_LEASE_UNTIL[i]) > frame {
            lease.owner = OrderOwner::from_code(ld(&KD_LEASE_OWNER[i]));
            lease.until = ld(&KD_LEASE_UNTIL[i]);
            return lease.can_claim(owner, frame);
        }
    }
    true
}

pub(crate) fn lease_claim(units: &[Techno], owner: OrderOwner, frame: i64, frames: i64) {
    if !plan::DOCTRINE.lease_arbiter {
        return;
    }
    for &unit in units {
        if unit.0 == 0 {
            continue;
        }
        let Some(i) = find_slot(unit.0, frame) else { continue };
        st(&KD_LEASE_HANDLE[i], unit.0);
        st(&KD_LEASE_OWNER[i], owner.code());
        st(&KD_LEASE_UNTIL[i], frame + frames);
    }
}

pub(crate) fn lease_release(units: &[Techno], owner: OrderOwner) {
    if !plan::DOCTRINE.lease_arbiter {
        return;
    }
    for &unit in units {
        if unit.0 == 0 {
            continue;
        }
        for i in 0..LEASE_SLOTS {
            if ld(&KD_LEASE_HANDLE[i]) == unit.0
                && OrderOwner::from_code(ld(&KD_LEASE_OWNER[i])) == owner
            {
                st(&KD_LEASE_OWNER[i], OrderOwner::None.code());
                st(&KD_LEASE_UNTIL[i], 0);
            }
        }
    }
}
