//! One submission path for normal player orders. Host refusals remain async.

use crate::{Cell, House, Order, Techno, me};

/// Forward in policy order, without buffering or treating enqueue as execution.
/// The SDK and engine keep their existing per-order and per-frame validation.
#[inline(always)]
pub(crate) fn send_order(house: House, order: &Order<'_>) -> vera20k_sdk::Result<()> {
    house.order(order)
}

/// Keep the tested formation batches; the host caps an order at 64 units.
pub(crate) fn order_attack_move(units: &[Techno], cell: Cell) -> bool {
    let mut ok = false;
    for chunk in units.chunks(32) {
        if send_order(me(), &Order::attack_move(chunk, cell)).is_ok() {
            ok = true;
        }
    }
    ok
}
