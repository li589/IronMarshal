//! IronMarshal Bot (bot tiers): a Wasm seat bot with economy, strategic and
//! tactical layers. It deploys its MCV, follows a build order (power, barracks,
//! refinery, war factory, radar/airforce, second refinery, lab, more
//! power), maintains harvesters, refuses to hoard (combat production
//! stops at a cap and the army is spent on attack waves), and switches
//! between develop / attack / defend modes (HFSM in `decision.rs`).
//!
//! Fair play: enemy information is only read through `Visible` (current
//! sight) for the bot's own viewpoint; start positions are public map
//! knowledge. No AddMoney / InstantProduction / IgnorePrerequisites:
//! `bot_audit` must stay all zero.
//!
//! The decision core (`decision.rs`) is SDK-free integer logic; these
//! modules are only the observation/order adapter.
#![no_std]

mod crisis;
mod decision;
mod economy;
mod kirov_doc;
mod opening;
mod state;
mod strategy;
mod tactics;

pub(crate) use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

pub(crate) use crisis::*;
pub(crate) use decision::Mode;
pub(crate) use economy::*;
pub(crate) use kirov_doc::*;
pub(crate) use opening::*;
pub(crate) use state::*;
pub(crate) use strategy::*;
pub(crate) use tactics::*;
pub(crate) use vera20k_sdk::prelude::*;
pub(crate) use vera20k_sdk::{Global, NO_HANDLE, get, set};

vera20k_sdk::on_scenario_start!(start);
vera20k_sdk::on_frame!(every = 15, tick);
vera20k_sdk::on_events!(ON_REFUSED => on_refused);
