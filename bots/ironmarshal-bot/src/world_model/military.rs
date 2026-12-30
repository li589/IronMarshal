//! Per-seat, fixed-size memory of observations produced by `Visible` scans.

#![allow(dead_code)] // Observation-only base; decision wiring lands in the next increment.

use super::estimator::{self, Contact, Snapshot, Upsert};
use crate::AtomicI64;
use core::sync::atomic::Ordering::Relaxed;

pub(crate) const CAPACITY: usize = estimator::CAPACITY;
const STRIDE: usize = 6;
const HANDLE: usize = 0;
const CELL: usize = 1;
const OWNER: usize = 2;
const KIND: usize = 3;
const POWER: usize = 4;
const SEEN: usize = 5;

// Per-seat Wasm globals are included in Bot save/hash state.
pub(crate) static CONTACT_SLOTS: [AtomicI64; CAPACITY * STRIDE] =
    [const { AtomicI64::new(0) }; CAPACITY * STRIDE];
pub(crate) static OBSERVED: AtomicI64 = AtomicI64::new(0);
pub(crate) static REFRESHED: AtomicI64 = AtomicI64::new(0);
pub(crate) static EVICTED: AtomicI64 = AtomicI64::new(0);
pub(crate) static EXPIRED: AtomicI64 = AtomicI64::new(0);

/// Upsert into a table the caller already loaded; the caller stores the table
/// once after its scan so a page of contacts costs one table pass, not one per
/// contact.
pub(crate) fn observe_in(slots: &mut [Contact; CAPACITY], contact: Contact, now: i64) -> Upsert {
    let outcome = estimator::upsert(slots, contact, now);
    match outcome {
        Upsert::Added => { OBSERVED.fetch_add(1, Relaxed); }
        Upsert::Refreshed => { REFRESHED.fetch_add(1, Relaxed); }
        Upsert::Replaced => { EVICTED.fetch_add(1, Relaxed); }
        Upsert::Invalid => {}
    }
    outcome
}

pub(crate) fn expire_in(slots: &mut [Contact; CAPACITY], now: i64) -> u32 {
    let count = estimator::expire(slots, now);
    if count > 0 { EXPIRED.fetch_add(count as i64, Relaxed); }
    count
}

pub(crate) fn observe(contact: Contact, now: i64) -> Upsert {
    let mut slots = load();
    let outcome = observe_in(&mut slots, contact, now);
    if outcome != Upsert::Invalid { store_all(&slots); }
    outcome
}

pub(crate) fn estimate(now: i64) -> Snapshot { estimator::estimate(&load(), now) }

pub(crate) fn prune(now: i64) {
    let mut slots = load();
    if expire_in(&mut slots, now) > 0 { store_all(&slots); }
}

pub(crate) fn load() -> [Contact; CAPACITY] {
    let mut slots = [Contact::default(); CAPACITY];
    for (index, contact) in slots.iter_mut().enumerate() {
        let base = index * STRIDE;
        contact.handle = CONTACT_SLOTS[base + HANDLE].load(Relaxed);
        contact.cell = CONTACT_SLOTS[base + CELL].load(Relaxed);
        contact.owner = CONTACT_SLOTS[base + OWNER].load(Relaxed);
        contact.kind = CONTACT_SLOTS[base + KIND].load(Relaxed).clamp(0, u8::MAX as i64) as u8;
        contact.power = CONTACT_SLOTS[base + POWER].load(Relaxed);
        contact.seen_frame = CONTACT_SLOTS[base + SEEN].load(Relaxed);
    }
    slots
}

fn store(index: usize, contact: Contact) {
    let base = index * STRIDE;
    CONTACT_SLOTS[base + HANDLE].store(contact.handle, Relaxed);
    CONTACT_SLOTS[base + CELL].store(contact.cell, Relaxed);
    CONTACT_SLOTS[base + OWNER].store(contact.owner, Relaxed);
    CONTACT_SLOTS[base + KIND].store(contact.kind as i64, Relaxed);
    CONTACT_SLOTS[base + POWER].store(contact.power, Relaxed);
    CONTACT_SLOTS[base + SEEN].store(contact.seen_frame, Relaxed);
}

pub(crate) fn store_all(slots: &[Contact; CAPACITY]) {
    for (index, slot) in slots.iter().copied().enumerate() { store(index, slot); }
}
