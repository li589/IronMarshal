//! Pure, fixed-capacity core for the Visible-only enemy military estimate.
//!
//! Remembered contacts describe where and when an object was last seen. They do
//! not imply that it is still alive or tell us whether it was destroyed.

#![allow(dead_code)] // Observation-only base; decision wiring lands in the next increment.

pub const CAPACITY: usize = 16;
pub const OWNER_CAPACITY: usize = 8;
pub const KIND_COUNT: usize = 4;
pub const AIR: u8 = 0;
pub const INFANTRY: u8 = 1;
pub const GROUND: u8 = 2;
pub const BASE: u8 = 3;
pub const SOFT_TTL_FRAMES: i64 = 5_400;
pub const HARD_TTL_FRAMES: i64 = 21_600;
pub const MAX_COST: i64 = 100_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    pub handle: i64,
    pub cell: i64,
    pub owner: i64,
    pub kind: u8,
    pub power: i64,
    pub seen_frame: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Upsert {
    #[default]
    Invalid,
    Added,
    Refreshed,
    Replaced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HouseEstimate {
    pub owner: i64,
    pub remembered_contacts: u32,
    pub stale_contacts: u32,
    pub weighted_power: i64,
    pub air_power: i64,
    pub infantry_power: i64,
    pub ground_power: i64,
    pub base_power: i64,
    pub oldest_age: i32,
    pub newest_age: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub houses: [HouseEstimate; OWNER_CAPACITY],
    pub len: usize,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self { houses: [HouseEstimate::default(); OWNER_CAPACITY], len: 0 }
    }
}

pub const fn combat_power(cost: i64, health_percent: i64) -> i64 {
    let capped_cost = if cost < 0 { 0 } else if cost > MAX_COST { MAX_COST } else { cost };
    let hp = if health_percent < 0 { 0 } else if health_percent > 100 { 100 } else { health_percent };
    capped_cost / 100 * hp / 100
}

pub const fn decay(power: i64, age_frames: i64) -> i64 {
    let power = if power < 0 { 0 } else { power };
    if age_frames <= 0 {
        power
    } else if age_frames >= SOFT_TTL_FRAMES {
        0
    } else {
        power * (SOFT_TTL_FRAMES - age_frames) / SOFT_TTL_FRAMES
    }
}

/// Update or add a sighting. When full, replace the oldest contact; the
/// lowest-index slot wins equal-age ties identically on every peer.
pub fn upsert(slots: &mut [Contact; CAPACITY], contact: Contact, now: i64) -> Upsert {
    if contact.handle <= 0 || contact.owner <= 0 || usize::from(contact.kind) >= KIND_COUNT || now < 0 {
        return Upsert::Invalid;
    }
    let contact = Contact { power: contact.power.clamp(0, MAX_COST), ..contact };
    let mut empty = CAPACITY;
    let mut oldest = 0usize;
    for index in 0..CAPACITY {
        let handle = slots[index].handle;
        if handle == contact.handle {
            slots[index] = contact;
            return Upsert::Refreshed;
        }
        if handle == 0 && empty == CAPACITY {
            empty = index;
        }
        if slots[index].seen_frame < slots[oldest].seen_frame {
            oldest = index;
        }
    }
    if empty < CAPACITY {
        slots[empty] = contact;
        return Upsert::Added;
    }
    slots[oldest] = contact;
    Upsert::Replaced
}

pub fn expire(slots: &mut [Contact; CAPACITY], now: i64) -> u32 {
    if now < 0 { return 0; }
    let mut removed = 0u32;
    for slot in slots {
        if slot.handle > 0 && now.saturating_sub(slot.seen_frame) >= HARD_TTL_FRAMES {
            *slot = Contact::default();
            removed += 1;
        }
    }
    removed
}

/// Sum stale evidence with linear age decay. Houses are emitted in ascending
/// owner id; category power is always a subtotal of weighted total power.
pub fn estimate(slots: &[Contact; CAPACITY], now: i64) -> Snapshot {
    let mut result = Snapshot::default();
    if now < 0 { return result; }
    for contact in slots {
        if contact.handle <= 0 || contact.owner <= 0 || usize::from(contact.kind) >= KIND_COUNT {
            continue;
        }
        let age = now.saturating_sub(contact.seen_frame);
        if age < 0 || age >= HARD_TTL_FRAMES { continue; }
        let owner_index = if let Some(index) = result.houses[..result.len]
            .iter().position(|house| house.owner == contact.owner)
        {
            index
        } else if result.len < OWNER_CAPACITY {
            let index = result.len;
            result.len += 1;
            result.houses[index] = HouseEstimate {
                owner: contact.owner,
                oldest_age: age.min(i32::MAX as i64) as i32,
                newest_age: age.min(i32::MAX as i64) as i32,
                ..HouseEstimate::default()
            };
            index
        } else {
            continue;
        };
        let age = age.min(i32::MAX as i64) as i32;
        let house = &mut result.houses[owner_index];
        house.remembered_contacts = house.remembered_contacts.saturating_add(1);
        if age > 0 { house.stale_contacts = house.stale_contacts.saturating_add(1); }
        house.oldest_age = house.oldest_age.max(age);
        house.newest_age = house.newest_age.min(age);
        let weighted = decay(contact.power, age as i64);
        house.weighted_power = house.weighted_power.saturating_add(weighted);
        match contact.kind {
            AIR => house.air_power = house.air_power.saturating_add(weighted),
            INFANTRY => house.infantry_power = house.infantry_power.saturating_add(weighted),
            GROUND => house.ground_power = house.ground_power.saturating_add(weighted),
            BASE => house.base_power = house.base_power.saturating_add(weighted),
            _ => {}
        }
    }
    for left in 0..result.len {
        for right in left + 1..result.len {
            if result.houses[right].owner < result.houses[left].owner {
                result.houses.swap(left, right);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(handle: i64, owner: i64, kind: u8, power: i64, frame: i64) -> Contact {
        Contact { handle, cell: 0, owner, kind, power, seen_frame: frame }
    }

    #[test]
    fn combat_power_is_clamped_integer_and_health_weighted() {
        assert_eq!(combat_power(1_000, 100), 10);
        assert_eq!(combat_power(1_000, 50), 5);
        assert_eq!(combat_power(1_000, 0), 0);
        assert_eq!(combat_power(-1, 120), 0);
        assert_eq!(combat_power(i64::MAX, 255), MAX_COST / 100);
    }

    #[test]
    fn age_decay_is_linear_and_safely_reaches_zero() {
        assert_eq!(decay(100, -1), 100);
        assert_eq!(decay(100, 0), 100);
        assert_eq!(decay(100, SOFT_TTL_FRAMES / 2), 50);
        assert_eq!(decay(100, SOFT_TTL_FRAMES), 0);
        assert_eq!(decay(100, HARD_TTL_FRAMES), 0);
        assert!(decay(100, 100) <= decay(100, 50));
    }

    #[test]
    fn refresh_is_in_place_and_full_table_replaces_oldest_stably() {
        let mut slots = [Contact::default(); CAPACITY];
        assert_eq!(upsert(&mut slots, item(1, 2, GROUND, 8, 1), 1), Upsert::Added);
        assert_eq!(upsert(&mut slots, item(1, 2, GROUND, 4, 3), 3), Upsert::Refreshed);
        for handle in 2..=CAPACITY as i64 {
            assert_eq!(upsert(&mut slots, item(handle, 2, AIR, 1, handle + 3), 30), Upsert::Added);
        }
        assert_eq!(slots.len(), CAPACITY);
        assert_eq!(upsert(&mut slots, item(99, 3, INFANTRY, 5, 31), 31), Upsert::Replaced);
        assert_eq!(slots.iter().filter(|c| c.handle > 0).count(), CAPACITY);
        assert!(slots.iter().all(|c| c.handle != 1));
        assert_eq!(upsert(&mut slots, item(0, 1, AIR, 1, 31), 31), Upsert::Invalid);
    }

    #[test]
    fn owners_are_separated_and_ties_sort_by_owner() {
        let mut slots = [Contact::default(); CAPACITY];
        upsert(&mut slots, item(8, 3, AIR, 11, 100), 100);
        upsert(&mut slots, item(4, 2, INFANTRY, 20, 100), 100);
        upsert(&mut slots, item(5, 2, GROUND, 40, 100), 100);
        let reports = estimate(&slots, 100);
        assert_eq!(reports.len, 2);
        assert_eq!(reports.houses[0].owner, 2);
        assert_eq!(reports.houses[0].weighted_power, 60);
        assert_eq!(reports.houses[0].infantry_power + reports.houses[0].ground_power + reports.houses[0].air_power + reports.houses[0].base_power, 60);
        assert_eq!(reports.houses[1].owner, 3);
        assert_eq!(reports.houses[1].weighted_power, 11);
    }

    #[test]
    fn stale_memory_is_not_called_current_or_destroyed() {
        let mut slots = [Contact::default(); CAPACITY];
        upsert(&mut slots, item(4, 2, GROUND, 100, 10), 10);
        assert_eq!(estimate(&slots, 10).houses[0].stale_contacts, 0);
        let stale = estimate(&slots, 10 + SOFT_TTL_FRAMES / 2);
        assert_eq!(stale.houses[0].remembered_contacts, 1);
        assert_eq!(stale.houses[0].stale_contacts, 1);
        assert_eq!(stale.houses[0].weighted_power, 50);
        assert_eq!(stale.houses[0].ground_power, 50);
        let decayed = estimate(&slots, 10 + SOFT_TTL_FRAMES);
        assert_eq!(decayed.houses[0].remembered_contacts, 1);
        assert_eq!(decayed.houses[0].weighted_power, 0);
        assert_eq!(expire(&mut slots, 10 + HARD_TTL_FRAMES), 1);
        assert_eq!(estimate(&slots, 10 + HARD_TTL_FRAMES).len, 0);
    }

    #[test]
    fn invalid_time_and_owner_data_are_ignored() {
        let mut slots = [Contact::default(); CAPACITY];
        assert_eq!(estimate(&slots, -1).len, 0);
        assert_eq!(upsert(&mut slots, item(4, -1, AIR, 10, 1), 1), Upsert::Invalid);
        assert_eq!(expire(&mut slots, -2), 0);
        assert_eq!(estimate(&slots, 1).len, 0);
    }
}
