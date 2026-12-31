//! Decide which work the active runtime is allowed to perform this visit.

use crate::adapter::observation::Home;
use crate::Cell;

pub(crate) mod decision;
pub(crate) mod legacy;
pub(crate) mod plan;

/// The current policy is deliberately small: there is no second scheduler
/// issuing tactical orders while an MCV is being deployed or rebuilt.
pub(crate) enum Intent {
    Recover,
    Wait,
    Operate(Cell),
}

#[inline(always)]
pub(crate) const fn intent(home: Home) -> Intent {
    match home {
        Home::Missing => Intent::Recover,
        Home::Unavailable => Intent::Wait,
        Home::Placed(cell) => Intent::Operate(cell),
    }
}
