// Copyright (c) 2026 Halvor Nikolai Rusten and VERA20K contributors.
// SPDX-License-Identifier: GPL-3.0-only
// Additional GPLv3 Section 7 terms apply where applicable; see LEGAL.md.

//! Searches, target acquisition and actor admission share the same
//! read-only world. Each worker goes from a long search to small ranges
//! of actors. A scanner can use its own answer immediately. The world
//! publishes the results only once all readers have finished.

use crate::map::resolved_terrain::SharedCellDummy;
use crate::rules::{overlay_types::OverlayTypeRegistry, ruleset::RuleSet};
use crate::sim::movement::path_batch::{
    PathAnswers, PathBatch, PathTurn, ROUTES_PER_TURN, SearchInputs, WaitingRequest, entry_facts,
};
use crate::sim::world::{
    Simulation,
    parallel_ai::{self, ActorView, Batch, WorkPage},
    techno_ai::install_scan_answers,
};

fn with_routes_in_place<T: Send>(
    paths: Option<(&PathTurn, SearchInputs<'_>)>,
    batch: Option<&PathBatch>,
    pages: &mut [T],
    actor: impl Fn(&mut T) + Sync,
) -> Option<PathAnswers> {
    if let Some((work, reads)) = paths {
        Some(reads.run_path_turn(batch, work, pages, actor))
    } else {
        crate::sim::parallel::for_each_mut(pages, actor);
        None
    }
}

/// Only spread repeated polls for a route in a congested ground battle.
/// Stagger by saved ID. A blocked mover can notice an opening or a new
/// passive target up to 23 ticks later. A search turn always wakes it.
/// Never depend on a sleep mark, a cached collision or a local setting.
fn traffic_wait(
    view: &ActorView<'_>,
    request: WaitingRequest,
    slot: crate::sim::entity_store::EntitySlot,
    id: u64,
) -> Option<WaitingRequest> {
    let world = &view.world;
    let entities = world.entities;
    if world.bombs.has_bomb(id) || view.irradiated(id) {
        return None;
    }
    let blocked = matches!(request, WaitingRequest::Code2Ladder { .. });
    // A held mover passed `stationary_move`; a healing pulse is the one later
    // check that can refuse an already parked mover, including one parked
    // while damaged once repairs start. Recheck the shared health/strength
    // gate; the remaining checks stay behind the held invariant.
    if entities.held_move_at(slot, blocked) {
        if view.healing.due() && !held_stationary_on_heal(view, slot) {
            return None;
        }
        debug_assert!(stationary_move(view, request, slot).is_some());
    } else {
        stationary_move(view, request, slot)?;
    }
    Some(request)
}

/// Whether `stationary_move` refuses this mover on its health/strength gate.
/// Shared by the full check and the held-mover healing pulse fast path so
/// their rules stay in one place.
fn stationary_refuses_strength(
    view: &ActorView<'_>,
    slot: crate::sim::entity_store::EntitySlot,
    health: crate::sim::combat::Health,
    entity: &crate::sim::game_entity::GameEntity,
    object: &crate::rules::object_type::ObjectType,
) -> bool {
    let entities = view.world.entities;
    let hp = health.current();
    if hp < object.strength
        && (view.healing.due()
            || entities.estimated_health_at(slot).get() != hp
            || entities.rare_links_at(slot).behind_anim.is_some()
            || view.rules.ares()
            || entity
                .seldom
                .crate_multipliers
                .level(crate::sim::crates::UpgradeKind::Healing)
                != 0
            || crate::sim::particles::spawn::damage_sparks_admit(health, object, view.rules))
    {
        return true;
    }
    object.is_train
        || object.harvester
        || hp > object.strength
        // A stopped firing loop needs its last release. A negative
        // RateDown can even wind up a stationary vehicle with no target.
        || (object.is_gattling
            && (object.gattling_stages.rate_down() < 0
                || *entities.gattling_at(slot) != Default::default()))
}

/// A held mover passed `stationary_move` when it was parked. On a healing
/// pulse that check can refuse a mover below full strength without a write
/// clearing its held mark, so evaluate the shared health/strength gate. The
/// rest of `stationary_move` remains behind the held invariant and its debug
/// assertion.
fn held_stationary_on_heal(
    view: &ActorView<'_>,
    slot: crate::sim::entity_store::EntitySlot,
) -> bool {
    let entities = view.world.entities;
    let health = entities.core_at(slot).health();
    let Some(entity) = entities.get_slot(slot) else {
        return false;
    };
    let Some(object) = view
        .world
        .interner
        .object_type(entity.type_ref(), view.rules)
    else {
        return false;
    };
    !stationary_refuses_strength(view, slot, health, entity, object)
}

fn stationary_move(
    view: &ActorView<'_>,
    request: WaitingRequest,
    slot: crate::sim::entity_store::EntitySlot,
) -> Option<()> {
    use crate::map::entities::EntityCategory;
    use crate::rules::locomotor_type::LocomotorKind;
    use crate::sim::mission::{MissionId, MissionType};
    use crate::sim::movement::track_process::TrackFamily;
    let world = &view.world;

    let frame = world.session.binary_frame();
    let entities = world.entities;
    let core = entities.core_at(slot);
    let status = core.status();
    let mission = entities.mission_at(slot);
    if core.attack_target().target().is_some()
        || !status.is_active()
        || !status.is_live_on_map(core.health().current() > 0)
        || status.on_bridge()
        || !status.in_playfield()
        || mission.known_current() != MissionType::Move
        || mission.queued() != MissionId::NONE
        || mission.mission_start_frame() >= frame
        || entities.unit_firing_counter_at(slot).counting()
        || entities.flashing_at(slot).counting()
        || entities.move_sound_at(slot).is_active()
    {
        return None;
    }
    let in_tube = entities.active_tube_at(slot).is_some();
    let entity = entities.get_slot(slot)?;
    let nav = &entity.navigation;
    if nav.destination_setter_owed()
        || nav.nav_com().is_none()
        || entity.ai_frozen(status)
        || in_tube
        || entity.is_tethered()
        || entity.pending_entry().is_some()
        || entity.is_falling_down()
        || entity.sinking().is_active()
        || entity.is_unit_follower()
        || entity.unit_follower().is_some()
        || entities.cloak(entity.stable_id()).is_some()
        || entity.capture_manager().is_some()
        || world.spawn_managers.get(entity.stable_id()).is_some()
        || entities.invulnerability_at(slot).is_some()
        || entities.berserk_is_active_at(slot)
        || entity.veterancy.rank_changed()
        || entities.parasite_at(slot).is_infested()
        || entities.voxel_recoil_moves_at(slot)
        || entities.rocking_updates_at(slot)
    {
        return None;
    }
    match request {
        WaitingRequest::Code2Ladder { .. } if nav.path_runtime().path_blocked() => {}
        WaitingRequest::NoQueue
        | WaitingRequest::RetryRecursion
        | WaitingRequest::StraightReentry { .. }
            if nav.path_replay().first_direction().is_none() => {}
        _ => return None,
    }
    let loco = entity.locomotor.as_ref()?;
    match (entity.category(), loco.active_kind()) {
        (EntityCategory::Unit, LocomotorKind::Drive)
            if loco.track_progress(TrackFamily::Drive)?.turn_index() < 0
                && !core.body_facing().is_rotating(frame) => {}
        (EntityCategory::Infantry, LocomotorKind::Walk)
            if loco.step_head().is_none()
                && entity.infantry.as_ref()?.fear_level() == 0
                && entity.mission_leaf.as_infantry()?.firing_sequence_latch() == 0 => {}
        _ => return None,
    }
    let object = world.interner.object_type(entity.type_ref(), view.rules)?;
    if stationary_refuses_strength(view, slot, core.health(), entity, object) {
        return None;
    }
    Some(())
}

impl Simulation {
    /// Serial mission checks and worker pages read the same components
    /// and sample the same healing clocks.
    pub(in crate::sim) fn actor_view<'a>(
        &'a self,
        rules: &'a RuleSet,
        dummy: &'a SharedCellDummy,
        overlay_registry: Option<&'a OverlayTypeRegistry>,
        check_gattling_sound: bool,
    ) -> ActorView<'a> {
        ActorView {
            world: crate::sim::combat::greatest_threat::ScanWorld {
                playfield_bounds: self.playfield_bounds(),
                playfield_size_height: self.playfield_size_height(),
                occupancy: &self.substrate.occupancy,
                entities: &self.substrate.entities,
                spawn_managers: &self.substrate.spawn_managers,
                bombs: &self.bombs,
                voxel_anims: &self.substrate.voxel_anims,
                interner: &self.interner,
                type_tech_levels: &self.type_tech_levels,
                terrain_objects: &self.terrain_objects,
                session: &self.session,
                alliances: &self.house_alliances,
                active_wave_links: &self.active_wave_links,
                teams: &*self.team_script_vm,
                houses: &self.houses,
                zone_grid: self.map.zone_grid.as_ref(),
                terrain: self.map.resolved_terrain.as_ref(),
                overlays: self.map.overlay_grid.as_ref(),
                power_states: &self.power_states,
                display: &self.substrate.display,
                raw_occupation: &self.substrate.raw_cell_occupation,
                rng: &self.scenario_rng,
                path_grid: self.map.path_grid.as_deref(),
                bridge_state: None,
                bridge_lock: self.bridge_lock.as_ref(),
            },
            healing: crate::sim::world::techno_ai::Healing::at(self.session.binary_frame(), rules),
            check_foot_radiation:
                crate::sim::combat::world_receiver::foot_radiation_globally_possible(
                    &self.receiver_fixture,
                    &self.radiation,
                    self.session.binary_frame(),
                    rules,
                ),
            hidden_occupation: &self.substrate.hidden_occupation,
            slave_managers: &self.substrate.slave_managers,
            miners: &self.substrate.miners,
            fog: &self.fog,
            object_custom_sounds: &self.object_custom_sounds,
            planning: &self.planning,
            receiver_fixture: &self.receiver_fixture,
            radiation: &self.radiation,
            ares_firestorm: &self.ares_firestorm,
            ext_modules: &self.ext_modules,
            module_mission_step_active: self
                .trigger_runtime
                .module_decides(vera20k_wasm_ext_abi::decide::EVENT_MISSION_STEP),
            overlay_registry,
            idle_sleep_on: self.idle_sleep.is_on(),
            check_sleep: self.idle_sleep.check,
            placement_depth: self.object_placement_scope_depth(),
            debug_tools: &self.debug_tools,
            triggers: &self.trigger_runtime,
            #[cfg(test)]
            scan_batch: self.scan_batch.as_ref(),
            check_gattling_sound,
            rules,
            dummy,
        }
    }

    /// The single-object execution mode and direct callers only need
    /// search and scan answers. They keep their usual visit order.
    #[cfg(test)]
    pub(crate) fn answer_batched_work(
        &mut self,
        rules: &RuleSet,
        overlay_registry: Option<&OverlayTypeRegistry>,
    ) {
        let mut plans = Batch::default();
        self.prepare_actor_pass(rules, overlay_registry, None, &mut plans);
    }

    /// Turn IronMarshal congestion pricing on (`alpha_quarters` = alpha
    /// x 4, so 2 is alpha 0.5) or off (`None`, the default and upstream
    /// behaviour). The density snapshot rebuilds once per tick in
    /// [`Self::prepare_actor_pass`]. Independent of the M4b yield
    /// order below; both share the one snapshot.
    pub fn set_congestion(&mut self, alpha_quarters: Option<u8>) {
        let alpha = alpha_quarters.filter(|&alpha| alpha > 0).unwrap_or(0);
        match &mut self.congestion {
            Some(state) => {
                state.set_alpha_quarters(alpha);
                if !state.any_on() {
                    self.congestion = None;
                }
            }
            None if alpha > 0 => {
                self.congestion = Some(crate::sim::pathfinding::CongestionState::new(alpha));
            }
            None => {}
        }
    }

    /// Turn the IronMarshal M4b flat-ground yield order on
    /// (`beta_quarters` = beta x 4, the oncoming-flow strength; beta
    /// 0 keeps only the keep-right lane preference) or off (`None`,
    /// the default and upstream behaviour). Shares the congestion
    /// snapshot, which also stamps each moving unit's travel heading
    /// into a flow field while this is on.
    pub fn set_yield(&mut self, beta_quarters: Option<u8>) {
        match &mut self.congestion {
            Some(state) => {
                state.set_yield_beta_quarters(beta_quarters);
                if !state.any_on() {
                    self.congestion = None;
                }
            }
            None if beta_quarters.is_some() => {
                let mut state = crate::sim::pathfinding::CongestionState::new(0);
                state.set_yield_beta_quarters(beta_quarters);
                self.congestion = Some(state);
            }
            None => {}
        }
    }

    /// Turn the IronMarshal M4c interface direction commitment
    /// on (`period` ticks between right-of-way flips per travel
    /// axis; 0 never flips) or off (`None`, the default and
    /// upstream behaviour). Shares the congestion snapshot; the
    /// phase derives from the simulation tick.
    pub fn set_interface_lock(&mut self, period: Option<u64>, gate: u8) {
        match &mut self.congestion {
            Some(state) => {
                state.set_interface_period(period, gate);
                if !state.any_on() {
                    self.congestion = None;
                }
            }
            None if period.is_some() => {
                let mut state = crate::sim::pathfinding::CongestionState::new(0);
                state.set_interface_period(period, gate);
                self.congestion = Some(state);
            }
            None => {}
        }
    }

    /// Turn the IronMarshal M4c lane commitment on (minimum
    /// right-of-line offset in quarter cells for long trips)
    /// or off (`None`, upstream behaviour).
    pub fn set_interface_lane(&mut self, lane_q: Option<i32>) {
        match &mut self.congestion {
            Some(state) => {
                state.set_interface_lane(lane_q);
                if !state.any_on() {
                    self.congestion = None;
                }
            }
            None if lane_q.is_some() => {
                let mut state = crate::sim::pathfinding::CongestionState::new(0);
                state.set_interface_lane(lane_q);
                self.congestion = Some(state);
            }
            None => {}
        }
    }

    /// IronMarshal M4c search-budget multiplier for batched
    /// searches (1 is upstream). Shares the congestion snapshot.
    pub fn set_interface_budget(&mut self, budget: u64) {
        match &mut self.congestion {
            Some(state) => {
                state.set_interface_budget(budget);
                if !state.any_on() {
                    self.congestion = None;
                }
            }
            None if budget > 1 => {
                let mut state = crate::sim::pathfinding::CongestionState::new(0);
                state.set_interface_budget(budget);
                self.congestion = Some(state);
            }
            None => {}
        }
    }

    /// IronMarshal M4c batch hold on/off; needs
    /// `set_interface_lock` for the phase.
    pub fn set_interface_hold(&mut self, hold: bool) {
        if let Some(state) = &mut self.congestion {
            state.set_interface_hold(hold);
        }
    }

    /// IronMarshal M4d scoped batch hold: minimum remaining
    /// trip in cells for the hold to apply (0 is M4c).
    pub fn set_interface_hold_trip(&mut self, trip: i32) {
        if let Some(state) = &mut self.congestion {
            state.set_interface_hold_trip(trip);
        }
    }

    /// IronMarshal M4d scoped batch hold: hold plain Move
    /// orders only, never attack-move.
    pub fn set_interface_hold_move_only(&mut self, move_only: bool) {
        if let Some(state) = &mut self.congestion {
            state.set_interface_hold_move_only(move_only);
        }
    }

    /// IronMarshal M4d scoped batch hold: neighbourhood
    /// density cap above which a unit is exempt (0 is no cap).
    pub fn set_interface_hold_density(&mut self, density: u8) {
        if let Some(state) = &mut self.congestion {
            state.set_interface_hold_density(density);
        }
    }

    pub fn set_interface_offset(&mut self, offset: u64) {
        if let Some(state) = &mut self.congestion {
            state.set_interface_offset(offset);
        }
    }

    /// Turn the IronMarshal M4 bridge direction lock on
    /// (`t_max` ticks of one-way admission before a waiting opposite
    /// column forces a drain-and-flip) or off (`None`, the default
    /// and upstream behaviour). The lock state is simulation state:
    /// it serializes and hashes with the world.
    pub fn set_bridge_lock(&mut self, t_max: Option<u64>) {
        self.bridge_lock = t_max.map(crate::sim::pathfinding::BridgeLockState::new);
    }

    /// IronMarshal M4.1 sub-options on the bridge lock: hold-fire
    /// for waiting units and the waiting setback in cells. No-op
    /// when the lock itself is off.
    pub fn set_bridge_lock_options(
        &mut self,
        hold_fire: bool,
        setback: i32,
        clear: i32,
        meter: u32,
        disperse: bool,
        convoy: bool,
        priority: bool,
    ) {
        if let Some(lock) = &mut self.bridge_lock {
            lock.set_hold_fire(hold_fire);
            lock.set_setback(setback);
            lock.set_clear(clear);
            lock.set_meter(meter);
            lock.set_disperse(disperse);
            lock.set_convoy(convoy);
            lock.set_priority(priority);
        }
        // M4.2 exit clear prices through the flow field; make
        // sure a field exists at a strength that moves the queue
        // (beta 2). This is corridor-only pricing: it does not
        // turn on M4b keep-right or unit-flow pricing map-wide.
        if clear > 0 && self.bridge_lock.is_some() {
            match &mut self.congestion {
                Some(state) => state.set_clear_beta_quarters(Some(8)),
                None => {
                    let mut state = crate::sim::pathfinding::CongestionState::new(0);
                    state.set_clear_beta_quarters(Some(8));
                    self.congestion = Some(state);
                }
            }
        }
    }

    /// IronMarshal M4e faction awareness (opt-in sub-switch,
    /// sim-bench `--faction`): bridge segments with enemy
    /// houses in their zone are contested and the lock,
    /// setback, waiting cap and hold-fire suspend for
    /// everyone; pricing fields are built per house from
    /// allied units only (no pricing around an enemy), and
    /// enemy contact releases the batch hold. Call after the
    /// mechanism setters; with no mechanism on it is a no-op.
    pub fn set_faction(&mut self, faction: bool) {
        if let Some(lock) = &mut self.bridge_lock {
            lock.set_faction(faction);
        }
        if let Some(state) = &mut self.congestion {
            state.set_faction(faction);
        }
    }

    /// IronMarshal M4g adaptive grading (opt-in sub-switch,
    /// sim-bench `--adaptive`): bridge parameters graded by
    /// deck geometry/bypass/exit space, the density hold
    /// gate smoothed, and batch-held units suppress re-path
    /// escalation. Call after the mechanism setters.
    pub fn set_adaptive(&mut self, adaptive: bool) {
        if let Some(lock) = &mut self.bridge_lock {
            lock.set_adaptive(adaptive);
            // Convoy yielding is faction-gated; adaptive
            // implies it for the lock. Pricing-field faction
            // stays explicit (`--faction`): allied-only flow
            // pricing measured worse on flat enemy crossing
            // (133 -> 122) and is a semantics choice.
            if adaptive {
                lock.set_faction(true);
            }
        }
        if let Some(state) = &mut self.congestion {
            state.set_adaptive(adaptive);
        }
    }

    /// The complete IronMarshal opt-in configuration of this
    /// simulation, merged from the pricing and bridge-lock states.
    /// Default (all off) is upstream behaviour and identity.
    pub fn ironmarshal_config(&self) -> crate::sim::pathfinding::IronMarshalConfig {
        let mut config = self
            .congestion
            .as_ref()
            .map_or_else(Default::default, |state| state.ironmarshal_config());
        if let Some(lock) = &self.bridge_lock {
            let bridge = lock.ironmarshal_config();
            config.bridge_lock_t_max = bridge.bridge_lock_t_max;
            config.bridge_hold_fire = bridge.bridge_hold_fire;
            config.bridge_setback = bridge.bridge_setback;
            config.bridge_clear = bridge.bridge_clear;
            config.bridge_meter = bridge.bridge_meter;
            config.bridge_disperse = bridge.bridge_disperse;
            config.bridge_faction = bridge.bridge_faction;
            config.bridge_convoy = bridge.bridge_convoy;
            config.bridge_priority = bridge.bridge_priority;
            config.bridge_adaptive = bridge.bridge_adaptive;
        }
        config
    }

    /// Compatibility fingerprint of the configuration above: 0 when
    /// every mechanism is off (upstream identity).
    pub fn ironmarshal_fingerprint(&self) -> u64 {
        self.ironmarshal_config().fingerprint()
    }

    /// Apply a recorded configuration at frame zero (replay
    /// startup). Replaces both mechanism states wholesale; a
    /// checkpoint replay does not call this, its world already
    /// carries the states.
    pub fn apply_ironmarshal_config(
        &mut self,
        config: &crate::sim::pathfinding::IronMarshalConfig,
    ) {
        let pricing = crate::sim::pathfinding::CongestionState::from_ironmarshal_config(config);
        self.congestion = pricing.any_on().then_some(pricing);
        self.bridge_lock =
            crate::sim::pathfinding::BridgeLockState::from_ironmarshal_config(config);
    }

    /// Ally two houses both ways (sim-bench allied crossing).
    pub fn ironmarshal_make_allied(
        &mut self,
        a: crate::sim::intern::InternedId,
        b: crate::sim::intern::InternedId,
        _rules: &RuleSet,
    ) {
        self.ironmarshal_set_allied(a, b);
    }

    /// Bridge-lock direction flips so far, when the mode is on.
    /// IronMarshal read-only bridge-lock state for seat-bot props.
    pub fn bridge_lock_state(
        &self,
    ) -> Option<&crate::sim::pathfinding::BridgeLockState> {
        self.bridge_lock.as_ref()
    }

    pub fn bridge_lock_flips(&self) -> Option<u64> {
        self.bridge_lock.as_ref().map(|lock| lock.flips())
    }

    pub fn bridge_lock_summary(&self) -> Option<String> {
        self.bridge_lock.as_ref().map(|lock| lock.summary())
    }

    /// Advance the bridge locks from live occupancy, once per tick
    /// before searches and movement read the entry gate.
    /// M4f traffic priority of one unit: harvesters highest
    /// (a stopped miner stops the economy), then attack
    /// missions, then plain movement. Stable-id order breaks
    /// ties in the lock itself.
    fn traffic_priority(
        &self,
        id: u64,
        actor: &crate::sim::game_entity::GameEntity,
        hot: crate::sim::entity_store::HotRow,
    ) -> u8 {
        use crate::sim::mission::MissionType;
        if actor.is_harvester(self.substrate.miners.get(id)) {
            return 3;
        }
        match hot.mission().current().known() {
            Some(MissionType::Harvest | MissionType::Return) => 3,
            Some(
                MissionType::Attack
                | MissionType::AttackMove
                | MissionType::Hunt
                | MissionType::AreaGuard,
            ) => 2,
            Some(MissionType::Move | MissionType::Patrol) => 1,
            _ => 0,
        }
    }

    fn refresh_bridge_lock(&mut self) {
        if self.bridge_lock.is_none() {
            return;
        }
        let Some(grid) = self.map.path_grid.clone() else {
            return;
        };
        let tick = self.session.tick();
        let units: Vec<((u16, u16), Option<(u16, u16)>, u64, u32, u8, bool)> = self
            .substrate
            .entities
            .iter_with_hot()
            .filter(|(_, actor, hot)| {
                actor.category().is_foot()
                    && actor.locomotor.is_some()
                    && hot.status().reachable_in_cell_list(hot.is_alive())
            })
            .map(|(id, actor, hot)| {
                let cell = (actor.position.rx(), actor.position.ry());
                let dest = match actor.navigation.nav_com() {
                    Some(crate::sim::components::NavTargetRef::Cell { rx, ry }) => Some((rx, ry)),
                    _ => None,
                };
                (
                    cell,
                    dest,
                    actor.stable_id(),
                    actor.owner().index(),
                    self.traffic_priority(id, actor, hot),
                    actor.category() == crate::map::entities::EntityCategory::Unit,
                )
            })
            .collect();
        if let Some(lock) = &mut self.bridge_lock {
            let grid_id = std::sync::Arc::as_ptr(&grid) as usize;
            let alliances = &self.house_alliances;
            let interner = &self.interner;
            // Mutual alliance: one-way ally masks do not make
            // two columns friendly for traffic purposes.
            let allied = |a: u32, b: u32| {
                a == b
                    || (alliances.is_allied(
                        interner,
                        crate::sim::intern::InternedId::from_index(a),
                        crate::sim::intern::InternedId::from_index(b),
                    ) && alliances.is_allied(
                        interner,
                        crate::sim::intern::InternedId::from_index(b),
                        crate::sim::intern::InternedId::from_index(a),
                    ))
            };
            lock.refresh(tick, &grid, &units, grid_id, &allied);
        }
    }

    /// The current congestion snapshot, when the mode is on and a tick
    /// has built one.
    pub(crate) fn congestion_field(&self) -> Option<&crate::sim::pathfinding::CongestionField> {
        self.congestion.as_ref().and_then(|state| state.field())
    }

    /// The IronMarshal congestion-pricing state (opt-in, default
    /// off): the live per-tick density snapshots, read-only for the
    /// renderer's diagnostic overlay. `None` is upstream behaviour.
    pub fn congestion_state(&self) -> Option<&crate::sim::pathfinding::CongestionState> {
        self.congestion.as_ref()
    }

    /// Rebuild the congestion snapshot for this tick, when on and stale:
    /// every live mobile ground unit stamps its cell's neighbourhood.
    fn refresh_congestion_field(&mut self) {
        let tick = self.session.tick();
        let Some(state) = &mut self.congestion else {
            return;
        };
        if !state.stale(tick) {
            return;
        }
        let Some(grid) = self.map.path_grid.as_deref() else {
            return;
        };
        let (width, height) = (grid.width(), grid.height());
        let units: Vec<((u16, u16), Option<(i8, i8)>, u32)> = self
            .substrate
            .entities
            .iter_with_hot()
            .filter(|(_, actor, hot)| {
                actor.category().is_foot()
                    && actor.locomotor.is_some()
                    && hot.status().reachable_in_cell_list(hot.is_alive())
            })
            .map(|(_, actor, _)| {
                let cell = (actor.position.rx(), actor.position.ry());
                // Eight-way travel heading toward the navigation
                // destination, for the M4b flow field; a unit with no
                // destination (parked, arrived) stamps no flow.
                let heading = match actor.navigation.nav_com() {
                    Some(crate::sim::components::NavTargetRef::Cell { rx, ry }) => {
                        let (dx, dy) = (
                            i32::from(rx) - i32::from(cell.0),
                            i32::from(ry) - i32::from(cell.1),
                        );
                        let heading = (
                            if dx.abs() >= dy.abs() {
                                dx.signum() as i8
                            } else {
                                0
                            },
                            if dy.abs() >= dx.abs() {
                                dy.signum() as i8
                            } else {
                                0
                            },
                        );
                        (heading != (0, 0)).then_some(heading)
                    }
                    _ => None,
                };
                (cell, heading, actor.owner().index())
            })
            .collect();
        let alliances = &self.house_alliances;
        let interner = &self.interner;
        let allied = |a: u32, b: u32| {
            a == b
                || (alliances.is_allied(
                    interner,
                    crate::sim::intern::InternedId::from_index(a),
                    crate::sim::intern::InternedId::from_index(b),
                ) && alliances.is_allied(
                    interner,
                    crate::sim::intern::InternedId::from_index(b),
                    crate::sim::intern::InternedId::from_index(a),
                ))
        };
        // Playtest: every active house (human player or computer
        // commander) is exempt from the interface batch hold -- explicit
        // move/patrol/attack-move orders outrank traffic batching. A
        // computer column held map-wide stopped, twisted sideways and
        // jammed even with no opposing column; passive harness and
        // civilian houses keep the hold, so the bench matrix keeps its
        // calibrated batching.
        let houses = &self.houses;
        let hold_exempt = |house: u32| {
            let id = crate::sim::intern::InternedId::from_index(house);
            houses.get(&id).is_some_and(|h| !h.multiplay_passive())
        };
        state.rebuild(
            tick,
            width,
            height,
            units.into_iter(),
            &allied,
            &hold_exempt,
        );
        if let Some(lock) = &self.bridge_lock {
            for field in state.all_fields_mut() {
                lock.stamp_clear_flow(field);
            }
        }
    }

    /// IronMarshal M4.1 hold-fire, enforcement half: a unit
    /// inside a bridge hold-fire zone drops its attack
    /// target. Gating passive acquisition alone measured no
    /// change on Potomac: targets acquired before the zone (or
    /// assigned by damage response) are carried in and the
    /// exchange continues; the assignment gate in
    /// `assign_target_represented` is the other half.
    fn clear_bridge_hold_fire_targets(&mut self, rules: &RuleSet) {
        let Some(lock) = &self.bridge_lock else {
            return;
        };
        if !lock.hold_fire_on() || lock.faction_on() {
            // M4e: clearing held targets cannot tell an explicit
            // attack order from retaliation, so faction mode
            // never clears; the ceasefire is passive-acquisition
            // only and suspends entirely on a contested segment.
            return;
        }
        let ids: Vec<u64> = self
            .substrate
            .entities
            .iter_with_hot()
            .filter(|(id, actor, _)| {
                let Some(slot) = self.substrate.entities.slot_of(*id) else {
                    return false;
                };
                self.substrate
                    .entities
                    .attack_target_at(slot)
                    .target()
                    .is_some()
                    && lock.hold_fire_waiting(
                        (actor.position.rx(), actor.position.ry()),
                        match actor.navigation.nav_com() {
                            Some(crate::sim::components::NavTargetRef::Cell { rx, ry }) => {
                                Some((rx, ry))
                            }
                            _ => None,
                        },
                    )
            })
            .map(|(id, _, _)| id)
            .collect();
        for id in ids {
            let _ = self.assign_target_represented(
                id,
                None,
                rules,
                &mut crate::sim::world::FrameEffects::default(),
            );
        }
    }

    /// IronMarshal M4.3 destination dispersal: idle units parked
    /// in a locked segment's exit corridor move laterally clear
    /// of it. Only idle units (no navigation destination) are
    /// touched, so an explicit order is never overridden; the
    /// unit keeps its mission and simply parks beside the exit
    /// instead of in it.
    fn disperse_bridge_exit(&mut self, rules: &RuleSet) {
        let Some(lock) = &self.bridge_lock else {
            return;
        };
        if !lock.disperse_on() {
            return;
        }
        let moves: Vec<(u64, (u16, u16))> = self
            .substrate
            .entities
            .iter_with_hot()
            .filter(|(_, actor, hot)| {
                actor.category().is_foot()
                    && actor.locomotor.is_some()
                    && actor.navigation.nav_com().is_none()
                    && hot.status().reachable_in_cell_list(hot.is_alive())
            })
            .filter_map(|(id, actor, _)| {
                lock.exit_dispersal_target((actor.position.rx(), actor.position.ry()))
                    .map(|target| (id, target))
            })
            .collect();
        for (id, (rx, ry)) in moves {
            self.set_unit_destination(
                id,
                crate::sim::components::NavTargetRef::Cell { rx, ry },
                rules,
                true,
                &mut crate::sim::world::FrameEffects::default(),
            );
        }
    }

    /// IronMarshal M4f convoy yielding, enforcement half:
    /// friendly units waiting against a bridge lock inside its
    /// exit corridor are sent laterally clear of it (original
    /// destination kept in the lock and restored on the flip),
    /// so the crossing convoy can drain. Planning is in
    /// `BridgeLockState::convoy_moves`; this only applies the
    /// destination overrides, by stable id.
    fn convoy_bridge_yield(&mut self, rules: &RuleSet) {
        let Some(lock) = &self.bridge_lock else {
            return;
        };
        if !lock.convoy_on() {
            return;
        }
        let units: Vec<((u16, u16), Option<(u16, u16)>, u64, u32, u8, bool)> = self
            .substrate
            .entities
            .iter_with_hot()
            .filter(|(_, actor, hot)| {
                actor.category().is_foot()
                    && actor.locomotor.is_some()
                    && hot.status().reachable_in_cell_list(hot.is_alive())
            })
            .map(|(id, actor, hot)| {
                let cell = (actor.position.rx(), actor.position.ry());
                let dest = match actor.navigation.nav_com() {
                    Some(crate::sim::components::NavTargetRef::Cell { rx, ry }) => Some((rx, ry)),
                    _ => None,
                };
                (
                    cell,
                    dest,
                    actor.stable_id(),
                    actor.owner().index(),
                    self.traffic_priority(id, actor, hot),
                    actor.category() == crate::map::entities::EntityCategory::Unit,
                )
            })
            .collect();
        let alliances = &self.house_alliances;
        let interner = &self.interner;
        let allied = |a: u32, b: u32| {
            a == b
                || (alliances.is_allied(
                    interner,
                    crate::sim::intern::InternedId::from_index(a),
                    crate::sim::intern::InternedId::from_index(b),
                ) && alliances.is_allied(
                    interner,
                    crate::sim::intern::InternedId::from_index(b),
                    crate::sim::intern::InternedId::from_index(a),
                ))
        };
        // An active human player's explicit orders outrank convoy
        // yielding; computer columns still yield to drain the deck.
        let session = &self.session;
        let houses = &self.houses;
        let exempt = |house: u32| {
            let id = crate::sim::intern::InternedId::from_index(house);
            crate::sim::world::sim_house_ownership::owner_is_human(session, houses, id)
                && houses.get(&id).is_some_and(|h| !h.multiplay_passive())
        };
        let moves = match &mut self.bridge_lock {
            Some(lock) => lock.convoy_moves(self.session.tick(), &units, &allied, &exempt),
            None => Vec::new(),
        };
        if moves.is_empty() {
            return;
        }
        let by_stable: std::collections::HashMap<u64, u64> = self
            .substrate
            .entities
            .iter_with_hot()
            .map(|(id, actor, _)| (actor.stable_id(), id))
            .collect();
        for (stable_id, (rx, ry)) in moves {
            if let Some(&id) = by_stable.get(&stable_id) {
                self.set_unit_destination(
                    id,
                    crate::sim::components::NavTargetRef::Cell { rx, ry },
                    rules,
                    true,
                    &mut crate::sim::world::FrameEffects::default(),
                );
            }
        }
    }

    pub(super) fn prepare_actor_pass(
        &mut self,
        rules: &RuleSet,
        overlay_registry: Option<&OverlayTypeRegistry>,
        admission: Option<(&SharedCellDummy, bool)>,
        plans: &mut Batch,
    ) {
        let entities = &self.substrate.entities;
        self.substrate
            .logic
            .sync_entity_slots(entities.slot_layout_version(), |id| entities.slot_of(id));
        self.refresh_bridge_lock();
        self.convoy_bridge_yield(rules);
        self.refresh_congestion_field();
        self.clear_bridge_hold_fire_targets(rules);
        self.disperse_bridge_exit(rules);
        let scan_enabled = self.scan_batch.is_some() && self.map.resolved_terrain.is_some();
        let path_area =
            crate::sim::frame_profile::area(crate::sim::frame_profile::phase::PATHFINDING);
        let work = self.prepare_path_turn(rules, ROUTES_PER_TURN);
        if scan_enabled {
            self.substrate
                .occupancy
                .prepare_target_grid(&self.substrate.entities, self.map.resolved_terrain.as_ref());
        }

        let paths = work.as_ref().map(|work| {
            (
                work,
                SearchInputs::new(
                    self.entry_reads(rules)
                        .prepared(entry_facts(&self.path_batch)),
                    &self.map,
                    &self.movement_pass_cache,
                    &self.approach_threat_memos,
                    self.playfield_size_height(),
                ),
            )
        });
        #[cfg(any(test, feature = "test-support"))]
        let rng =
            crate::sim::world::rng_state(&self.scenario_rng, &self.main_rng, &self.mapgen_rng);
        let logic = &self.substrate.logic;
        let ids = logic.as_slice();
        let slots = logic.entity_slots();
        let actor = |index: usize| {
            let id = ids[index];
            (id, self.substrate.entities.resolve_slot(slots[index], id))
        };
        let coordinated = self
            .path_batch
            .as_ref()
            .map(|batch| batch.coordinated_slots(&self.substrate.entities));
        let frame = self.session.binary_frame();
        let answers = {
            let fallback;
            let (dummy, sound) = match admission {
                Some(args) => args,
                None => {
                    fallback = self.effective_shared_cell_dummy();
                    (&fallback, false)
                }
            };
            let view = self.actor_view(rules, dummy, overlay_registry, sound);
            let plan = admission.map(|_| (dummy, parallel_ai::planner(&view)));
            let scan = |slot| {
                if scan_enabled {
                    view.scan_answer(slot)
                } else {
                    None
                }
            };
            let wait = |slot, id| {
                admission?;
                let batch = self.path_batch.as_ref()?;
                let request = match coordinated.as_ref() {
                    Some(coordinated) => batch.waiting_with(slot, id, frame, coordinated)?,
                    None => batch.waiting(slot, id, frame)?,
                };
                traffic_wait(&view, request, slot, id)
            };
            let objects = if plan.is_some() || scan_enabled {
                ids.len()
            } else {
                0
            };
            let pages = plans.prepare_pages(WorkPage::count(objects));
            with_routes_in_place(paths, self.path_batch.as_ref(), pages, |page| {
                page.compute_in_place(objects, actor, wait, scan, plan.as_ref());
            })
        };
        #[cfg(any(test, feature = "test-support"))]
        assert_eq!(
            rng,
            crate::sim::world::rng_state(&self.scenario_rng, &self.main_rng, &self.mapgen_rng),
            "batched searches draw no RNG"
        );
        if let (Some(work), Some(answers)) = (work, answers) {
            if admission.is_some() {
                // A restart changes the actor's blockage clock. Give that
                // actor its live visit with the published scan, in order.
                for id in answers.restarting(&work) {
                    logic.visit_positions(id, |index| plans.defer(index));
                }
            }
            self.commit_path_turn(rules, work, answers);
        }
        drop(path_area);
        if scan_enabled {
            self.substrate.occupancy.finish_target_grid();
            self.substrate.entities.begin_pass();
            install_scan_answers(
                &mut self.scan_batch,
                |payloads| plans.drain_scan_answers_into(payloads),
                self.substrate.entities.current_pass(),
                self.houses.writes(),
                self.session.binary_frame(),
                self.map.resolved_terrain.as_ref(),
                self.map.overlay_grid.as_ref(),
            );
        }
        if let Some(paths) = self.path_batch.as_mut() {
            let voice_interest = !self.unit_voice_visit_interest.is_empty();
            plans.continue_waits(
                self.substrate.logic.as_slice(),
                &mut self.substrate.entities,
                paths,
                self.session.binary_frame(),
                voice_interest,
                |id| {
                    crate::sim::world::sim_frame_upkeep::record_unit_voice_visit(
                        &self.unit_voice_visit_interest,
                        &mut self.sound_events,
                        id,
                    )
                },
            );
        }
    }
}

#[cfg(all(test, tests_sim_world_a_b))]
mod tests {
    use super::*;
    use crate::sim::arena_fixture::rival_arena;
    use crate::sim::mission::{MissionId, MissionType};
    #[test]
    fn entity_slots_stay_in_lockstep_across_push_remove_load_and_compaction() {
        use crate::sim::world::{LogicVector, ObjectKind};
        let mut store = crate::sim::entity_store::EntityStore::new();
        let mut v = LogicVector::new();
        for id in 1..=100u64 {
            let entity =
                crate::sim::game_entity::GameEntity::test_default(id, "MTNK", "Americans", 10, 10);
            store.insert(entity);
            let slot = store.slot_of(id);
            v.try_register(id, ObjectKind::Entity, slot).unwrap();
        }
        v.try_register(999, ObjectKind::Projectile, None).unwrap();
        v.sync_entity_slots(store.slot_layout_version(), |id| store.slot_of(id));
        assert_eq!(v.entity_slots().len(), v.len());
        assert_eq!(v.entity_slots()[0], store.slot_of(1));
        assert_eq!(v.entity_slots()[100], None);

        // Remove 65 entities to trigger EntityStore compaction and verify
        // sync_entity_slots refreshes shifted generational slots.
        let version_before = store.slot_layout_version();
        for id in 1..=65u64 {
            assert!(v.remove_first(id));
            assert!(store.remove(id).is_some());
        }
        assert_ne!(store.slot_layout_version(), version_before);
        v.sync_entity_slots(store.slot_layout_version(), |id| store.slot_of(id));
        for (&id, &slot) in v.as_slice().iter().zip(v.entity_slots().iter()) {
            assert_eq!(slot, store.slot_of(id), "slot mismatch for id {id}");
        }

        // Loaded vector resolves slots on first sync.
        let mut loaded: LogicVector = serde_json::from_str("[66, 999, 100]").unwrap();
        loaded.sync_entity_slots(store.slot_layout_version(), |id| store.slot_of(id));
        assert_eq!(loaded.entity_slots()[0], store.slot_of(66));
        assert_eq!(loaded.entity_slots()[1], None);
        assert_eq!(loaded.entity_slots()[2], store.slot_of(100));
    }

    #[test]
    fn only_a_stationary_mover_waits_and_a_hit_target_or_order_wakes_it() {
        for extra in ["", "IsGattling=yes\nRateDown=1\n"] {
            check_blocked_mover(extra);
        }
    }

    fn check_blocked_mover(extra: &str) {
        use crate::sim::arena_fixture::clear_ground_ini;
        use crate::sim::combat::TargetKind;
        use crate::sim::components::NavTargetRef;
        let rules = RuleSet::from_ini(&clear_ground_ini(
            &format!("[VehicleTypes]\n0=TEST\n[TEST]\nStrength=300\nSpeed=6\nLocomotor={{4A582741-9839-11D1-B709-00A024DDAFD1}}\n{extra}"),
        )).unwrap();
        let mut sim = rival_arena(&rules, 31);
        sim.intern_rule_type_ids(&rules);
        sim.resolve_type_handles(&rules);
        let id = sim
            .spawn_object("TEST", "Americans", 10, 10, 0, &rules)
            .unwrap();
        sim.assign_destination_represented(
            id,
            Some(NavTargetRef::cell(14, 10)),
            &rules,
            &mut crate::sim::world::FrameEffects::default(),
        )
        .unwrap();
        sim.session.set_binary_frame_for_test(73);
        let store = &mut sim.substrate.entities;
        let slot = store.slot_of(id).unwrap();
        store
            .status_mut_for_test(id)
            .unwrap()
            .set_in_playfield_for_test(true);
        store
            .mission_mut_for_test(id)
            .unwrap()
            .assign_transition(MissionId::from_known(MissionType::Move), 0);
        let nav = &mut store.get_mut(id).unwrap().navigation;
        nav.settle_destination_setter();
        nav.path_runtime_mut().set_path_blocked_for_test(true);
        assert!(nav.nav_com().is_some());
        assert!(store.status_at(slot).is_live_on_map(true));
        assert_eq!(store.mission_at(slot).queued(), MissionId::NONE);
        let jam = WaitingRequest::Code2Ladder { urgency: 2 };
        let parked = |sim: &Simulation, request| {
            let dummy = sim.effective_shared_cell_dummy();
            let view = parallel_ai::make_view(sim, &rules, &dummy);
            traffic_wait(&view, request, slot, id)
        };
        let waits = |sim: &Simulation| parked(sim, jam).is_some();
        // A newly spawned unit still owes its first rank check. It cannot
        // park until an ordinary turn has sampled that rank.
        assert!(!waits(&sim));
        let actor = sim.substrate.entities.get_mut(id).unwrap();
        assert!(actor.veterancy.rank_changed());
        assert_eq!(
            actor
                .veterancy
                .sample_promotion(&mut Default::default(), rules.general.elite_flash_timer),
            None,
        );
        assert!(waits(&sim));
        if !extra.is_empty() {
            use crate::sim::combat::gattling::GattlingState;
            assert!(rules.object("TEST").unwrap().is_gattling);
            for (stage, value, sound) in [(1, 0, false), (0, 3, false), (0, 0, true)] {
                sim.substrate
                    .entities
                    .set_gattling(id, GattlingState::from_fields(stage, value, sound));
                assert!(!waits(&sim));
            }
            sim.substrate.entities.set_gattling(id, Default::default());
            assert!(waits(&sim));
        }
        for request in [
            WaitingRequest::NoQueue,
            WaitingRequest::RetryRecursion,
            WaitingRequest::StraightReentry { allow_retry: true },
            WaitingRequest::StraightReentry { allow_retry: false },
        ] {
            assert_eq!(parked(&sim, request), Some(request));
        }
        sim.substrate
            .entities
            .attack_target_mut_for_test(id)
            .unwrap()
            .set_for_test(Some(TargetKind::Cell(15, 10)));
        assert!(!waits(&sim));
        sim.substrate
            .entities
            .attack_target_mut_for_test(id)
            .unwrap()
            .set_for_test(None);
        assert!(waits(&sim));
        sim.substrate.entities.count_held_move(slot, id, 73, true);
        assert!(sim.substrate.entities.held_move_at(slot, true));
        assert!(!sim.substrate.entities.held_move_at(slot, false));
        assert!(waits(&sim));

        // A reserved shot and a restarted animation both make the
        // local clocks live again, even if the driver stays blocked.
        let store = &mut sim.substrate.entities;
        store.debit_estimated_health(id, 12);
        store.stage_mut_for_test(id).unwrap().restart(4, 73, 2);
        let mut stage = store.stage_at(slot);
        let mut estimate = store.estimated_health_at(slot);
        for frame in 74..110 {
            store.count_held_move(slot, id, frame, true);
            stage.advance(frame as i32);
            estimate.recover(300, frame);
            assert_eq!(store.estimated_health_at(slot), estimate);
            assert_eq!(store.stage_at(slot), stage);
        }
        assert_eq!(estimate.get(), 300);
        assert!(waits(&sim));
        sim.substrate
            .entities
            .health_mut_for_test(id)
            .unwrap()
            .set_for_test(250);
        assert!(!sim.substrate.entities.held_move_at(slot, true));
        assert!(!waits(&sim));
        sim.substrate.entities.debit_estimated_health(id, 50);
        assert!(waits(&sim));
        sim.substrate.entities.count_held_move(slot, id, 73, true);
        {
            let dummy = sim.effective_shared_cell_dummy();
            let mut view = parallel_ai::make_view(&sim, &rules, &dummy);
            assert!(traffic_wait(&view, jam, slot, id).is_some());
            view.healing.house = true;
            assert!(traffic_wait(&view, jam, slot, id).is_none());
            view.healing.house = false;
            view.healing.personal = true;
            assert!(traffic_wait(&view, jam, slot, id).is_none());
        }
        sim.substrate.entities.debit_estimated_health(id, 10);
        assert!(!sim.substrate.entities.held_move_at(slot, true));
        assert!(!waits(&sim));
        sim.substrate
            .entities
            .health_mut_for_test(id)
            .unwrap()
            .set_for_test(300);
        assert!(waits(&sim));
        sim.substrate.entities.count_held_move(slot, id, 73, true);
        {
            let dummy = sim.effective_shared_cell_dummy();
            let mut view = parallel_ai::make_view(&sim, &rules, &dummy);
            view.healing.house = true;
            assert!(traffic_wait(&view, jam, slot, id).is_some());
            view.healing.house = false;
            view.healing.personal = true;
            assert!(traffic_wait(&view, jam, slot, id).is_some());
        }
        sim.substrate
            .entities
            .get_mut(id)
            .unwrap()
            .navigation
            .path_runtime_mut()
            .set_path_blocked_for_test(false);
        assert!(!waits(&sim));
        sim.substrate
            .entities
            .get_mut(id)
            .unwrap()
            .navigation
            .path_runtime_mut()
            .set_path_blocked_for_test(true);
        crate::sim::mission::authority::queue_mission(
            &mut sim.substrate.entities,
            id,
            MissionType::Guard,
        );
        assert!(!waits(&sim));
    }
    #[test]
    fn actor_pages_match_separate_admission_using_published_answers() {
        let Some(fixture) = crate::rules::retail_ini_fixture::retail_battle_rules() else {
            return;
        };
        let rules = &fixture.rules;
        let mut sim = rival_arena(rules, 488);
        sim.sleep_idle_objects(true);
        sim.batch_target_scans();
        sim.batch_path_searches();
        for n in 0..270 {
            let id = sim
                .spawn_object(
                    "MTNK",
                    if n < 243 { "Americans" } else { "Russians" },
                    3 + n % 26,
                    4 + n / 26,
                    0,
                    rules,
                )
                .unwrap();
            sim.substrate
                .entities
                .mission_mut_for_test(id)
                .unwrap()
                .set_current_for_test(MissionId::from_known(MissionType::Guard), 0);
            sim.substrate
                .entities
                .passive_scan_mut_for_test(id)
                .unwrap()
                .timer_mut_for_test()
                .arm(5, if n % 4 == 0 { 150 } else { 15 });
        }
        sim.session.set_binary_frame_for_test(100);
        sim.interner.cover_types(rules);
        let dummy = crate::sim::world::sim_state_access::effective_shared_cell_dummy(
            sim.map.resolved_terrain.as_ref(),
            &sim.map.shared_cell_dummy,
        );
        let mut plans = Batch::default();
        sim.prepare_actor_pass(rules, None, Some((&dummy, true)), &mut plans);
        let expected = parallel_ai::compute_pre_move_batch(
            &parallel_ai::make_view(&sim, rules, &dummy),
            sim.substrate.logic.as_slice(),
        );
        assert_eq!(plans.ordered().collect::<Vec<_>>(), expected);
        assert!(expected.len() > 256);
    }
}
