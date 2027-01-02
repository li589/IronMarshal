//! IronMarshal same-seat, deterministic Wasm Bot for VERA20K.
#![no_std]

mod adapter;
mod economy;
mod operations;
mod policy;
mod runtime;
mod strategic;
mod tactical;
mod world_model;

pub(crate) use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

// Transitional imports for retained policies. New active entry points are
// addressed through their owning module rather than this compatibility surface.
pub(crate) use adapter::commands::{order_attack_move, send_order};
pub(crate) use adapter::feedback::ON_REFUSED;
pub(crate) use adapter::observation::visible_enemies;
pub(crate) use adapter::telemetry::Line;
pub(crate) use adapter::units::{
    army_size, collect, count_standing, distance2, owned, owned_on_map, side_of,
};
pub(crate) use economy::legacy::*;
pub(crate) use operations::{deploy, orders::*, recovery::*};
pub(crate) use runtime::{doctrine_state::*, state::*};
pub(crate) use strategic::{
    decision,
    decision::Mode,
    legacy::*,
    plan,
    plan::{OrderLease, OrderOwner},
};
pub(crate) use tactical::{opening::*, playbook::*};
pub(crate) use world_model::{intel::scan_enemy_composition, memory::*};
pub(crate) use vera20k_sdk::prelude::*;
pub(crate) use vera20k_sdk::{Global, NO_HANDLE, get, set};

vera20k_sdk::on_scenario_start!(runtime::start);
vera20k_sdk::on_frame!(every = policy::VISIT_FRAMES, runtime::tick);
vera20k_sdk::on_events!(ON_REFUSED => adapter::feedback::on_refused);
