//! Doctrine, opening plans, triggers and economy rules: pure and SDK-free.
//!
//! Everything here is integer logic over a small snapshot (`WorldView`), so
//! it is deterministic, cheap to unit test (`rustc --edition=2024 --test
//! src/strategic/plan.rs`) and safe to call from the active scheduler. The
//! adapter fills the snapshot and executes the resulting requests; plans
//! never issue orders themselves.

// Declarative vocabulary: some trigger/action variants are exercised by the
// unit tests before a gameplay consumer uses them.
#![allow(dead_code)]

// Slot indices mirror runtime/state.rs (compile-time asserted there).
pub(crate) const SLOT_POWER: usize = 2;
pub(crate) const SLOT_BARRACKS: usize = 3;
pub(crate) const SLOT_REFINERY: usize = 4;
pub(crate) const SLOT_WAR_FACTORY: usize = 5;
pub(crate) const SLOT_RADAR: usize = 6;
pub(crate) const SLOT_LAB: usize = 7;
pub(crate) const SLOT_DEFENSE: usize = 12;
pub(crate) const SLOT_DEPOT: usize = 23;
pub(crate) const SLOT_NAPSIS: usize = 99;

pub(crate) const SIDE_SOVIET: i64 = 0;
pub(crate) const SIDE_ALLIED: i64 = 1;
pub(crate) const SIDE_YURI: i64 = 2;

/// Ore-field survey and economy rule constants.
pub(crate) const ORE_SCAN_FROM: i64 = 2400;
pub(crate) const ORE_SCAN_UNTIL: i64 = 15000;
pub(crate) const ORE_SCAN_INTERVAL: i64 = 3000;
pub(crate) const RESELL_IDLE_FRAMES: i64 = 240;
pub(crate) const RESELL_MONEY_MIN: i64 = 2000;
pub(crate) const RESELL_MAX_HARVESTERS: i64 = 16;
pub(crate) const HARVESTERS_PER_REFINERY: i64 = 3;
pub(crate) const HARVESTER_WAR_CAP: i64 = 12;
pub(crate) const HARVESTER_WAR_CAP_ALLIED: i64 = 10;

/// Tunables that used to be scattered compile-time switches. Plans, triggers
/// and rules take a `Doctrine` value, so unit tests can exercise variants
/// without rebuilding the Wasm.
#[derive(Clone, Copy)]
pub(crate) struct Doctrine {
    pub open_bar_first: bool,
    pub scout_dogs: i64,
    pub dog_from: i64,
    pub dog_until: i64,
    pub oil_engineers: i64,
    pub eco_ref_cap_on: bool,
    pub ore_cells_per_ref: i64,
    pub ore_radius: i32,
    pub ref_cap_max: i64,
    pub harv_per_ref: i64,
    pub resell_on: bool,
    pub yuri_cap: bool,
    pub take_sov_inf: bool,
    pub yuri_harv: bool,
    pub sov_train_order: bool,
    pub yuri_bar_first: bool,
    pub lease_arbiter: bool,
    pub defend_recall_all: bool,
    pub wave_threat_keep: bool,
}

/// Default doctrine: human-like opening (Soviet barracks first, one early
/// scout dog, ore-field refinery cap) and economy management. See
/// docs/ironmarshal/AI-2.0-VALIDATION.md for the ablation evidence.
pub(crate) const DOCTRINE: Doctrine = Doctrine {
    open_bar_first: true,
    scout_dogs: 1,
    dog_from: 0,
    dog_until: 6000,
    oil_engineers: 3,
    eco_ref_cap_on: true,
    ore_cells_per_ref: 25,
    ore_radius: 28,
    ref_cap_max: 5,
    harv_per_ref: 4,
    resell_on: true,
    yuri_cap: false,
    take_sov_inf: true,
    yuri_harv: true,
    sov_train_order: true,
    yuri_bar_first: true,
    lease_arbiter: true,
    defend_recall_all: true,
    wave_threat_keep: true,
};

/// Build-order plans as (slot, standing target) lists. The opening steps
/// (power, barracks, refinery, war factory) are the same goals described by
/// `OPENING_PLAN`; later steps are the mid-game economy and production plan.
const ORDER_SOVIET_BAR_FIRST: [(usize, i64); 22] = [
    (SLOT_POWER, 1), (SLOT_BARRACKS, 1), (SLOT_REFINERY, 1), (SLOT_WAR_FACTORY, 1),
    (SLOT_POWER, 2), (SLOT_REFINERY, 2), (SLOT_WAR_FACTORY, 2), (SLOT_RADAR, 1),
    (SLOT_POWER, 3), (SLOT_DEFENSE, 2), (SLOT_REFINERY, 3), (SLOT_LAB, 1),
    (SLOT_WAR_FACTORY, 3), (SLOT_REFINERY, 4), (SLOT_WAR_FACTORY, 4), (SLOT_DEFENSE, 3),
    (SLOT_REFINERY, 5), (SLOT_WAR_FACTORY, 5), (SLOT_WAR_FACTORY, 6), (SLOT_REFINERY, 6),
    (SLOT_POWER, 5), (SLOT_WAR_FACTORY, 7),
];

const ORDER_SOVIET: [(usize, i64); 22] = [
    (SLOT_POWER, 1), (SLOT_REFINERY, 1), (SLOT_BARRACKS, 1), (SLOT_WAR_FACTORY, 1),
    (SLOT_POWER, 2), (SLOT_REFINERY, 2), (SLOT_WAR_FACTORY, 2), (SLOT_RADAR, 1),
    (SLOT_POWER, 3), (SLOT_DEFENSE, 2), (SLOT_REFINERY, 3), (SLOT_LAB, 1),
    (SLOT_WAR_FACTORY, 3), (SLOT_REFINERY, 4), (SLOT_WAR_FACTORY, 4), (SLOT_DEFENSE, 3),
    (SLOT_REFINERY, 5), (SLOT_WAR_FACTORY, 5), (SLOT_WAR_FACTORY, 6), (SLOT_REFINERY, 6),
    (SLOT_POWER, 5), (SLOT_WAR_FACTORY, 7),
];

const ORDER_ALLIED: [(usize, i64); 22] = [
    (SLOT_POWER, 1), (SLOT_REFINERY, 1), (SLOT_BARRACKS, 1), (SLOT_WAR_FACTORY, 1),
    (SLOT_POWER, 2), (SLOT_RADAR, 1), (SLOT_DEFENSE, 2), (SLOT_LAB, 1),
    (SLOT_REFINERY, 2), (SLOT_WAR_FACTORY, 2), (SLOT_DEPOT, 1), (SLOT_RADAR, 4),
    (SLOT_DEFENSE, 4), (SLOT_POWER, 3), (SLOT_WAR_FACTORY, 3), (SLOT_REFINERY, 3),
    (SLOT_WAR_FACTORY, 4), (SLOT_REFINERY, 4), (SLOT_POWER, 4), (SLOT_WAR_FACTORY, 5),
    (SLOT_POWER, 5), (SLOT_REFINERY, 5),
];

// Slot 99 = NAPSIS psychic beacon: member of retail PrerequisiteRadar group
// (unlike YAGRND) and buildable by YuriCountry, unlocking YATECH lab.
const ORDER_YURI: [(usize, i64); 22] = [
    (SLOT_POWER, 1), (SLOT_REFINERY, 1), (SLOT_BARRACKS, 1), (SLOT_WAR_FACTORY, 1),
    (SLOT_POWER, 2), (SLOT_RADAR, 1), (SLOT_NAPSIS, 1), (SLOT_LAB, 1),
    (SLOT_WAR_FACTORY, 2), (SLOT_POWER, 3), (SLOT_REFINERY, 3), (SLOT_WAR_FACTORY, 3),
    (SLOT_REFINERY, 4), (SLOT_WAR_FACTORY, 4), (SLOT_POWER, 4), (SLOT_WAR_FACTORY, 5),
    (SLOT_POWER, 4), (SLOT_POWER, 4), (SLOT_POWER, 4), (SLOT_POWER, 4),
    (SLOT_POWER, 4), (SLOT_POWER, 4),
];

const ORDER_YURI_BAR_FIRST: [(usize, i64); 22] = [
    (SLOT_POWER, 1), (SLOT_BARRACKS, 1), (SLOT_REFINERY, 1), (SLOT_WAR_FACTORY, 1),
    (SLOT_POWER, 2), (SLOT_RADAR, 1), (SLOT_NAPSIS, 1), (SLOT_LAB, 1),
    (SLOT_WAR_FACTORY, 2), (SLOT_POWER, 3), (SLOT_REFINERY, 3), (SLOT_WAR_FACTORY, 3),
    (SLOT_REFINERY, 4), (SLOT_WAR_FACTORY, 4), (SLOT_POWER, 4), (SLOT_WAR_FACTORY, 5),
    (SLOT_POWER, 4), (SLOT_POWER, 4), (SLOT_POWER, 4), (SLOT_POWER, 4),
    (SLOT_POWER, 4), (SLOT_POWER, 4),
];

/// Build plan selected at match start by side and doctrine. The barracks-first
/// opening applies to the Soviet and Yuri sides; Allied keeps its tested
/// refinery-first order (Allied barracks-first flipped the "all" cell to LOSS).
pub(crate) fn build_order(side: i64, d: &Doctrine) -> &'static [(usize, i64)] {
    if side == SIDE_ALLIED {
        &ORDER_ALLIED
    } else if side == SIDE_YURI {
        if d.open_bar_first && d.yuri_bar_first {
            &ORDER_YURI_BAR_FIRST
        } else {
            &ORDER_YURI
        }
    } else if d.open_bar_first {
        &ORDER_SOVIET_BAR_FIRST
    } else {
        &ORDER_SOVIET
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Metric {
    Power,
    Barracks,
    Refineries,
    Harvesters,
    WarFactories,
    Dogs,
    Threat,
    Money,
    QueueIdleFrames,
    OreCells,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Event {
    ThreatNear,
    QueueIdle,
    RefsAtCap,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum OpeningPhase {
    #[default]
    Start,
    PowerDone,
    BarracksDone,
    RefineryDone,
    WarFactoryDone,
}

impl OpeningPhase {
    pub(crate) const fn code(self) -> i64 {
        match self {
            OpeningPhase::Start => 0,
            OpeningPhase::PowerDone => 1,
            OpeningPhase::BarracksDone => 2,
            OpeningPhase::RefineryDone => 3,
            OpeningPhase::WarFactoryDone => 4,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            OpeningPhase::Start => "start",
            OpeningPhase::PowerDone => "power_done",
            OpeningPhase::BarracksDone => "barracks_done",
            OpeningPhase::RefineryDone => "refinery_done",
            OpeningPhase::WarFactoryDone => "war_factory_done",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Trigger {
    MatchStart,
    FrameWindow { from: i64, to: i64 },
    Side(i64),
    SideNot(i64),
    Phase(OpeningPhase),
    AtLeast(Metric, i64),
    Below(Metric, i64),
    Event(Event),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepId {
    Power,
    Barracks,
    ScoutDog,
    Refinery,
    WarFactory,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PlanAction {
    Build { slot: usize, target: i64 },
    ScoutDog,
}

/// How a plan step reacts to its trigger conjunction: continuously while it
/// holds (`While`), only on the false-to-true transition (`Edge`), or once per
/// plan state until reset (`Once`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TriggerMode {
    Once,
    While,
    Edge,
}

/// A plan step is active when all of its triggers hold. Four slots keep the
/// table fixed-size and copyable in `no_std`.
#[derive(Clone, Copy)]
pub(crate) struct PlanStep {
    pub id: StepId,
    pub action: PlanAction,
    pub triggers: [Option<Trigger>; 4],
    pub mode: TriggerMode,
}

/// Plan progress: whether the match plan has started, the current opening
/// phase, and per-step edge/once memory for up to eight steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PlanState {
    pub started: bool,
    pub phase: OpeningPhase,
    pub prev: [bool; 8],
    pub done: [bool; 8],
}

impl PlanState {
    /// Evaluate a step with its trigger mode and update the edge/once memory.
    /// `While` steps fire whenever the triggers hold; `Edge` steps fire on
    /// the first evaluation where they hold; `Once` steps fire at most once
    /// per `PlanState` until the state is reset.
    pub(crate) fn step_active(
        &mut self,
        index: usize,
        step: &PlanStep,
        view: &WorldView,
    ) -> bool {
        let cond = step.fired(view, self);
        let (prev, done) = if index < 8 {
            (self.prev[index], self.done[index])
        } else {
            (false, false)
        };
        let active = match step.mode {
            TriggerMode::While => cond,
            TriggerMode::Edge => cond && !prev,
            TriggerMode::Once => cond && !done,
        };
        if index < 8 {
            self.prev[index] = cond;
            if active && step.mode == TriggerMode::Once {
                self.done[index] = true;
            }
        }
        active
    }
}

/// Read-only snapshot built once per visit by the adapter; unused fields stay
/// at their defaults.
#[derive(Clone, Copy, Default)]
pub(crate) struct WorldView {
    pub side: i64,
    pub frame: i64,
    pub money: i64,
    pub power: i64,
    pub barracks: i64,
    pub refineries: i64,
    pub harvesters: i64,
    pub effective_harvesters: i64,
    pub war_factories: i64,
    pub dogs: i64,
    pub threat: i64,
    pub queue_idle_frames: i64,
    pub ore_cells: i64,
    pub refinery_cap: i64,
    pub war_harvester_target: i64,
    pub harvester_cap: i64,
    pub resell_busy: bool,
}

impl WorldView {
    pub(crate) const fn metric(&self, metric: Metric) -> i64 {
        match metric {
            Metric::Power => self.power,
            Metric::Barracks => self.barracks,
            Metric::Refineries => self.refineries,
            Metric::Harvesters => self.harvesters,
            Metric::WarFactories => self.war_factories,
            Metric::Dogs => self.dogs,
            Metric::Threat => self.threat,
            Metric::Money => self.money,
            Metric::QueueIdleFrames => self.queue_idle_frames,
            Metric::OreCells => self.ore_cells,
        }
    }

    pub(crate) fn event(&self, event: Event) -> bool {
        match event {
            Event::ThreatNear => self.threat >= 2,
            Event::QueueIdle => self.queue_idle_frames >= RESELL_IDLE_FRAMES,
            Event::RefsAtCap => self.refineries >= self.refinery_cap,
        }
    }
}

impl Trigger {
    pub(crate) fn evaluate(&self, view: &WorldView, state: &PlanState) -> bool {
        match *self {
            Trigger::MatchStart => state.started,
            Trigger::FrameWindow { from, to } => view.frame >= from && view.frame <= to,
            Trigger::Side(side) => view.side == side,
            Trigger::SideNot(side) => view.side != side,
            Trigger::Phase(phase) => state.phase == phase,
            Trigger::AtLeast(metric, value) => view.metric(metric) >= value,
            Trigger::Below(metric, value) => view.metric(metric) < value,
            Trigger::Event(event) => view.event(event),
        }
    }
}

impl PlanStep {
    pub(crate) fn fired(&self, view: &WorldView, state: &PlanState) -> bool {
        let mut any = false;
        for slot in self.triggers {
            if let Some(trigger) = slot {
                any = true;
                if !trigger.evaluate(view, state) {
                    return false;
                }
            }
        }
        any
    }
}

/// Opening phase derived from standing buildings: power -> barracks ->
/// refinery -> war factory.
pub(crate) fn opening_phase(view: &WorldView) -> OpeningPhase {
    if view.power == 0 {
        OpeningPhase::Start
    } else if view.barracks == 0 {
        OpeningPhase::PowerDone
    } else if view.refineries == 0 {
        OpeningPhase::BarracksDone
    } else if view.war_factories == 0 {
        OpeningPhase::RefineryDone
    } else {
        OpeningPhase::WarFactoryDone
    }
}

/// Opening plan for the human-like Soviet start: power, barracks, one scout
/// dog while the refinery goes up, refinery, war factory. The dog step is a
/// parallel trigger (barracks standing, within the early frame window, no dog
/// yet); the build steps are the prefix of `build_order`.
pub(crate) const OPENING_PLAN: [PlanStep; 5] = [
    PlanStep {
        id: StepId::Power,
        action: PlanAction::Build { slot: SLOT_POWER, target: 1 },
        triggers: [
            Some(Trigger::MatchStart),
            Some(Trigger::Below(Metric::Power, 1)),
            None,
            None,
        ],
        mode: TriggerMode::While,
    },
    PlanStep {
        id: StepId::Barracks,
        action: PlanAction::Build { slot: SLOT_BARRACKS, target: 1 },
        triggers: [
            Some(Trigger::Phase(OpeningPhase::PowerDone)),
            Some(Trigger::Below(Metric::Barracks, 1)),
            None,
            None,
        ],
        mode: TriggerMode::While,
    },
    PlanStep {
        id: StepId::ScoutDog,
        action: PlanAction::ScoutDog,
        triggers: [
            Some(Trigger::FrameWindow { from: 0, to: 6000 }),
            Some(Trigger::AtLeast(Metric::Barracks, 1)),
            Some(Trigger::Below(Metric::Dogs, 1)),
            None,
        ],
        mode: TriggerMode::While,
    },
    PlanStep {
        id: StepId::Refinery,
        action: PlanAction::Build { slot: SLOT_REFINERY, target: 1 },
        triggers: [
            Some(Trigger::Phase(OpeningPhase::BarracksDone)),
            Some(Trigger::Below(Metric::Refineries, 1)),
            None,
            None,
        ],
        mode: TriggerMode::While,
    },
    PlanStep {
        id: StepId::WarFactory,
        action: PlanAction::Build { slot: SLOT_WAR_FACTORY, target: 1 },
        triggers: [
            Some(Trigger::Phase(OpeningPhase::RefineryDone)),
            Some(Trigger::Below(Metric::WarFactories, 1)),
            None,
            None,
        ],
        mode: TriggerMode::While,
    },
];

/// Doctrine-driven scout step: every side, inside the configured frame
/// window, once a barracks stands and while the scout count is below target.
pub(crate) fn opening_dog_step(d: &Doctrine) -> PlanStep {
    PlanStep {
        id: StepId::ScoutDog,
        action: PlanAction::ScoutDog,
        triggers: [
            Some(Trigger::FrameWindow { from: d.dog_from, to: d.dog_until }),
            Some(Trigger::AtLeast(Metric::Barracks, 1)),
            Some(Trigger::Below(Metric::Dogs, d.scout_dogs)),
            None,
        ],
        mode: TriggerMode::While,
    }
}

/// Hard harvester cap per standing refinery. With no refinery standing the
/// legacy limit of three applies.
pub(crate) fn harv_cap(refineries: i64, d: &Doctrine) -> i64 {
    if refineries > 0 { refineries * d.harv_per_ref } else { 3 }
}

/// Harvesters the war factory keeps building for the economy (three per
/// refinery, capped at twelve).
pub(crate) fn train_harvester_target(refineries: i64) -> i64 {
    (refineries * HARVESTERS_PER_REFINERY).min(HARVESTER_WAR_CAP).max(3)
}

/// Harvester target used by the build-sell fallback: Allied caps at ten,
/// other sides at twelve.
pub(crate) fn resell_harvester_target(side: i64, refineries: i64) -> i64 {
    let cap = if side == SIDE_ALLIED { HARVESTER_WAR_CAP_ALLIED } else { HARVESTER_WAR_CAP };
    (refineries * HARVESTERS_PER_REFINERY).min(cap).max(3)
}

/// Highest harvester count the build-sell fallback may reach for a refinery
/// count (hard cap four per refinery, at most sixteen).
pub(crate) fn resell_max_harvesters(refineries: i64, d: &Doctrine) -> i64 {
    (refineries * d.harv_per_ref).min(RESELL_MAX_HARVESTERS)
}

/// Visible ore cells that justify one harvester (partial loads and field
/// congestion show up once the nearby patch is nearly drained).
pub(crate) const ECO_ORE_CELLS_PER_HARVESTER: i64 = 2;
/// Total Yuri mines (deployed refineries plus mobile Slave Miners).
pub(crate) const YURI_MINE_TARGET: i64 = 20;
/// Mobile Slave Miners allowed in the field; when the field is full the war
/// factory builds army instead of endlessly adding mobile miners.
pub(crate) const YURI_MOBILE_SMIN_TARGET: i64 = 3;
pub(crate) const EXPAND_MIN_REFINERIES: i64 = 2;

/// Ore-aware harvester target: never above the war-factory target, and
/// capped by visible ore cells (at least one harvester per refinery).
/// A negative count means the survey is not known yet (no cap).
pub(crate) fn eco_harvester_target_from(base: i64, refineries: i64, ore_cells: i64) -> i64 {
    if ore_cells < 0 || refineries <= 0 {
        return base;
    }
    let supported = (ore_cells / ECO_ORE_CELLS_PER_HARVESTER).max(refineries);
    base.min(supported)
}

/// Ore-aware war-factory harvester target for the current survey.
pub(crate) fn eco_harvester_target(refineries: i64, ore_cells: i64) -> i64 {
    eco_harvester_target_from(train_harvester_target(refineries), refineries, ore_cells)
}

/// Dynamic refinery cap from the current visible ore survey (same cells
/// per refinery as the opening cap, clamped to the doctrine cap).
pub(crate) fn eco_ref_cap_now(ore_cells: i64, d: &Doctrine) -> i64 {
    if ore_cells < 0 { d.ref_cap_max } else { ref_cap_for_cells(ore_cells, d) }
}

/// Yuri mine target: YAREFN and SMIN are one mine type, so the total
/// standing/deployed/pending mines count toward this target.
pub(crate) fn yuri_mine_target(yuri_harv: bool, refineries: i64) -> i64 {
    if yuri_harv { YURI_MINE_TARGET } else { refineries }
}

/// Refineries allowed for the surveyed ore cells (one per
/// `ore_cells_per_ref`, rounded up, clamped to one..=`ref_cap_max`).
pub(crate) fn ref_cap_for_cells(ore_cells: i64, d: &Doctrine) -> i64 {
    ((ore_cells + d.ore_cells_per_ref - 1) / d.ore_cells_per_ref).clamp(1, d.ref_cap_max)
}

/// Ore cells needed to reach `ref_cap_max`; the survey can stop counting
/// once this many cells are seen.
pub(crate) fn ore_cells_for_max_cap(d: &Doctrine) -> i64 {
    (d.ref_cap_max - 1) * d.ore_cells_per_ref + 1
}

/// Early ore survey schedule: latch the visible ore-field size while the
/// opening vision is fresh.
pub(crate) fn ore_scan_due(frame: i64, last_scan: i64) -> bool {
    frame >= ORE_SCAN_FROM && frame <= ORE_SCAN_UNTIL && frame - last_scan >= ORE_SCAN_INTERVAL
}

/// Build-sell refinery rule: refinery count has reached its target, the war
/// factory target (three harvesters per refinery) is not met yet, the hard
/// four-per-refinery cap still has room, the building queue is idle and
/// there is enough money to afford the temporary refinery.
pub(crate) fn resell_eligible(view: &WorldView, d: &Doctrine) -> bool {
    d.resell_on
        && view.side != SIDE_YURI
        && !view.resell_busy
        && view.refineries > 0
        && view.refineries >= view.refinery_cap
        && view.effective_harvesters < view.war_harvester_target
        && view.harvesters < view.harvester_cap
        && view.money >= RESELL_MONEY_MIN
        && view.queue_idle_frames >= RESELL_IDLE_FRAMES
}

/// Unit-order channels. Higher priority owners can preempt lower ones; an
/// active lease blocks lower-priority requesters until it expires or a
/// higher-priority owner claims the unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum OrderOwner {
    #[default]
    None,
    Scout,
    Escort,
    Strike,
    Defense,
    Recovery,
    Bridge,
}

impl OrderOwner {
    pub(crate) const fn code(self) -> i64 {
        match self {
            OrderOwner::None => 0,
            OrderOwner::Scout => 1,
            OrderOwner::Escort => 2,
            OrderOwner::Strike => 3,
            OrderOwner::Defense => 4,
            OrderOwner::Recovery => 5,
            OrderOwner::Bridge => 6,
        }
    }

    pub(crate) const fn from_code(code: i64) -> OrderOwner {
        match code {
            1 => OrderOwner::Scout,
            2 => OrderOwner::Escort,
            3 => OrderOwner::Strike,
            4 => OrderOwner::Defense,
            5 => OrderOwner::Recovery,
            6 => OrderOwner::Bridge,
            _ => OrderOwner::None,
        }
    }

    pub(crate) const fn priority(self) -> i64 {
        match self {
            OrderOwner::None => 0,
            OrderOwner::Scout => 10,
            OrderOwner::Escort => 20,
            OrderOwner::Defense => 40,
            OrderOwner::Strike => 40,
            OrderOwner::Recovery => 50,
            OrderOwner::Bridge => 45,
        }
    }
}

/// One unit's order-channel lease: owner plus expiry frame. Pure value type;
/// the adapter keeps a fixed table of these in runtime statics.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct OrderLease {
    pub handle: i64,
    pub owner: OrderOwner,
    pub until: i64,
}

impl OrderLease {
    pub(crate) fn active(&self, frame: i64) -> bool {
        self.handle != 0 && self.owner != OrderOwner::None && frame < self.until
    }

    pub(crate) fn can_claim(&self, requester: OrderOwner, frame: i64) -> bool {
        if requester == OrderOwner::None {
            return false;
        }
        !self.active(frame)
            || self.owner == requester
            || requester.priority() >= self.owner.priority()
    }

    pub(crate) fn claim(&mut self, handle: i64, owner: OrderOwner, frame: i64, frames: i64) {
        self.handle = handle;
        self.owner = owner;
        self.until = frame + frames;
    }

    pub(crate) fn release(&mut self, owner: OrderOwner) {
        if self.owner == owner {
            self.owner = OrderOwner::None;
            self.until = 0;
        }
    }
}

/// Home-defense recall radius: 30 cells normally, the whole map when the base
/// is under heavy attack (four or more visible attackers) or no defender is
/// near home while at least one attacker is inside the threat ring.
pub(crate) fn defend_recall_radius2(threat: i64, near_units: i64) -> i64 {
    if threat >= 4 || (threat >= 2 && near_units == 0) {
        i64::MAX
    } else {
        900
    }
}

/// Tanks committed to a ground wave: keep a quarter home normally, half when
/// the base is under visible threat, always send at least one.
pub(crate) fn wave_send_count(ready: i64, threat_near: i64) -> i64 {
    if ready <= 0 {
        return 0;
    }
    let mut keep = (ready / 4).max(1);
    if threat_near >= 2 {
        keep = keep.max(ready / 2);
    }
    (ready - keep).max(1)
}

/// Maximum Kirov slots in one 2D formation grid.
pub(crate) const KIROV_FORMATION_MAX: usize = 64;

fn isqrt_floor(v: i64) -> i64 {
    if v <= 0 {
        return 0;
    }
    let mut r = 0i64;
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

fn round_div2(v: i64) -> i64 {
    if v >= 0 { (v + 1) / 2 } else { -((-v + 1) / 2) }
}

/// 2D Kirov formation offsets (cells from the goal cell): a cols x rows grid
/// centered on the goal, lateral axis perpendicular to the approach direction
/// `(dx, dy)` and depth along it. Deterministic integer math; the caller
/// maps offsets to map cells and validates bounds.
pub(crate) fn kirov_formation_offsets(
    n: usize,
    spacing: i64,
    dx: i64,
    dy: i64,
) -> (usize, usize, [(i64, i64); KIROV_FORMATION_MAX]) {
    let n = n.min(KIROV_FORMATION_MAX);
    let mut out = [(0i64, 0i64); KIROV_FORMATION_MAX];
    if n == 0 {
        return (0, 0, out);
    }
    let mut cols = 1usize;
    while cols * cols < n {
        cols += 1;
    }
    let rows = (n + cols - 1) / cols;
    let (dx, dy) = if dx == 0 && dy == 0 { (1, 0) } else { (dx, dy) };
    let len = isqrt_floor(dx * dx + dy * dy).max(1);
    let fx = dx * 1024 / len;
    let fy = dy * 1024 / len;
    let lx = -fy;
    let ly = fx;
    for (i, slot) in out[..n].iter_mut().enumerate() {
        let col = (i % cols) as i64;
        let row = (i / cols) as i64;
        let lat2 = 2 * col - (cols as i64 - 1);
        let dep2 = 2 * row - (rows as i64 - 1);
        let lat = round_div2(lat2 * spacing);
        let dep = round_div2(dep2 * spacing);
        *slot = ((lx * lat + fx * dep) / 1024, (ly * lat + fy * dep) / 1024);
    }
    (cols, rows, out)
}

/// Build-channel request resolved by the arbiter: power closed loop first,
/// then the next build-order plan step, then the build-sell economy rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BuildIntent {
    Power,
    Plan(usize),
    Resell,
    Idle,
}

pub(crate) fn choose_build(power_needed: bool, plan_slot: i64, resell_ready: bool) -> BuildIntent {
    if power_needed {
        BuildIntent::Power
    } else if plan_slot >= 0 {
        BuildIntent::Plan(plan_slot as usize)
    } else if resell_ready {
        BuildIntent::Resell
    } else {
        BuildIntent::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_soviet() -> WorldView {
        WorldView {
            side: SIDE_SOVIET,
            frame: 1000,
            dogs: 0,
            barracks: 1,
            ..WorldView::default()
        }
    }

    #[test]
    fn dog_step_fires_for_every_side_in_window_with_barracks_and_no_dog() {
        let d = DOCTRINE;
        let step = opening_dog_step(&d);
        let state = PlanState { started: true, ..PlanState::default() };
        assert!(step.fired(&view_soviet(), &state));
        assert!(step.fired(&WorldView { side: SIDE_ALLIED, ..view_soviet() }, &state));
        assert!(step.fired(&WorldView { side: SIDE_YURI, ..view_soviet() }, &state));
        assert!(!step.fired(&WorldView { barracks: 0, ..view_soviet() }, &state));
        assert!(!step.fired(&WorldView { dogs: 1, ..view_soviet() }, &state));
        assert!(!step.fired(&WorldView { frame: 6001, ..view_soviet() }, &state));
        let off = Doctrine { scout_dogs: 0, ..d };
        assert!(!opening_dog_step(&off).fired(&view_soviet(), &state));
    }

    #[test]
    fn opening_phase_follows_standing_buildings() {
        let mut v = WorldView::default();
        assert_eq!(opening_phase(&v), OpeningPhase::Start);
        v.power = 1;
        assert_eq!(opening_phase(&v), OpeningPhase::PowerDone);
        v.barracks = 1;
        assert_eq!(opening_phase(&v), OpeningPhase::BarracksDone);
        v.refineries = 1;
        assert_eq!(opening_phase(&v), OpeningPhase::RefineryDone);
        v.war_factories = 1;
        assert_eq!(opening_phase(&v), OpeningPhase::WarFactoryDone);
    }

    #[test]
    fn opening_plan_matches_soviet_bar_first_prefix() {
        let order = build_order(SIDE_SOVIET, &DOCTRINE);
        let mut i = 0usize;
        for step in OPENING_PLAN.iter() {
            if let PlanAction::Build { slot, target } = step.action {
                assert_eq!(order[i], (slot, target));
                i += 1;
            }
        }
        assert_eq!(i, 4);
        let classic = build_order(SIDE_SOVIET, &Doctrine { open_bar_first: false, ..DOCTRINE });
        assert_eq!(classic[0], (SLOT_POWER, 1));
        assert_eq!(classic[1], (SLOT_REFINERY, 1));
        assert_eq!(build_order(SIDE_ALLIED, &DOCTRINE)[1], (SLOT_REFINERY, 1));
        assert_eq!(build_order(SIDE_YURI, &DOCTRINE)[1], (SLOT_BARRACKS, 1));
        let yuri_classic =
            build_order(SIDE_YURI, &Doctrine { open_bar_first: false, ..DOCTRINE });
        assert_eq!(yuri_classic[1], (SLOT_REFINERY, 1));
    }

    #[test]
    fn refinery_cap_scales_with_surveyed_ore_cells() {
        let d = DOCTRINE;
        assert_eq!(ref_cap_for_cells(0, &d), 1);
        assert_eq!(ref_cap_for_cells(25, &d), 1);
        assert_eq!(ref_cap_for_cells(26, &d), 2);
        assert_eq!(ref_cap_for_cells(120, &d), 5);
        assert_eq!(ref_cap_for_cells(257, &d), 5);
        assert_eq!(ore_cells_for_max_cap(&d), 101);
        assert_eq!(ref_cap_for_cells(ore_cells_for_max_cap(&d), &d), d.ref_cap_max);
        assert!(ore_scan_due(2400, -100000));
        assert!(!ore_scan_due(2399, -100000));
        assert!(!ore_scan_due(3000, 2400));
        assert!(!ore_scan_due(15001, -100000));
    }

    #[test]
    fn economy_caps_and_resell_rule() {
        let d = DOCTRINE;
        assert_eq!(harv_cap(0, &d), 3);
        assert_eq!(harv_cap(3, &d), 12);
        assert_eq!(train_harvester_target(5), 12);
        assert_eq!(resell_harvester_target(SIDE_ALLIED, 5), 10);
        assert_eq!(resell_harvester_target(SIDE_SOVIET, 5), 12);
        assert_eq!(resell_max_harvesters(5, &d), 16);
        assert_eq!(resell_max_harvesters(2, &d), 8);
        let ready = WorldView {
            side: SIDE_SOVIET,
            frame: 1000,
            money: 2000,
            refineries: 5,
            harvesters: 10,
            effective_harvesters: 10,
            war_harvester_target: 12,
            refinery_cap: 5,
            harvester_cap: 16,
            queue_idle_frames: 240,
            ..WorldView::default()
        };
        assert!(resell_eligible(&ready, &d));
        assert!(!resell_eligible(&WorldView { resell_busy: true, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { side: SIDE_YURI, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { money: 1999, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { queue_idle_frames: 239, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { refineries: 4, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { effective_harvesters: 12, ..ready }, &d));
        assert!(!resell_eligible(&WorldView { harvesters: 16, effective_harvesters: 11, ..ready }, &d));
        assert!(!resell_eligible(&ready, &Doctrine { resell_on: false, ..d }));
    }

    #[test]
    fn ore_aware_harvester_and_refinery_caps() {
        let d = DOCTRINE;
        assert_eq!(eco_harvester_target(3, -1), 9);
        assert_eq!(eco_harvester_target(3, 96), 9);
        assert_eq!(eco_harvester_target(3, 44), 9);
        assert_eq!(eco_harvester_target(5, 18), 9);
        assert_eq!(eco_harvester_target(3, 10), 5);
        assert_eq!(eco_harvester_target(3, 4), 3);
        assert_eq!(eco_harvester_target(0, 10), 3);
        assert_eq!(eco_harvester_target_from(10, 5, 36), 10);
        assert_eq!(eco_harvester_target_from(10, 5, -1), 10);
        assert_eq!(eco_ref_cap_now(-1, &d), d.ref_cap_max);
        assert_eq!(eco_ref_cap_now(0, &d), 1);
        assert_eq!(eco_ref_cap_now(44, &d), 2);
        assert_eq!(eco_ref_cap_now(120, &d), 5);
        assert_eq!(yuri_mine_target(true, 4), YURI_MINE_TARGET);
        assert_eq!(yuri_mine_target(false, 4), 4);
    }

    #[test]
    fn trigger_modes_while_edge_once() {
        let mut step = opening_dog_step(&DOCTRINE);
        let mut state = PlanState { started: true, ..PlanState::default() };
        let view = view_soviet();
        step.mode = TriggerMode::While;
        assert!(state.step_active(0, &step, &view));
        assert!(state.step_active(0, &step, &view));
        step.mode = TriggerMode::Edge;
        let mut edge = PlanState { started: true, ..PlanState::default() };
        assert!(edge.step_active(1, &step, &view));
        assert!(!edge.step_active(1, &step, &view));
        assert!(!edge.step_active(1, &step, &WorldView { dogs: 1, ..view }));
        assert!(edge.step_active(1, &step, &view));
        step.mode = TriggerMode::Once;
        let mut once = PlanState { started: true, ..PlanState::default() };
        assert!(once.step_active(2, &step, &view));
        assert!(!once.step_active(2, &step, &view));
        assert!(!once.step_active(2, &step, &WorldView { dogs: 1, ..view }));
        assert!(!once.step_active(2, &step, &view));
    }

    #[test]
    fn order_leases_follow_priority_and_expiry() {
        let mut lease = OrderLease::default();
        assert!(lease.can_claim(OrderOwner::Scout, 100));
        lease.claim(42, OrderOwner::Strike, 100, 300);
        assert!(lease.active(200));
        assert!(!lease.active(400));
        assert!(!lease.can_claim(OrderOwner::Scout, 200));
        assert!(!lease.can_claim(OrderOwner::Escort, 200));
        assert!(lease.can_claim(OrderOwner::Strike, 200));
        assert!(lease.can_claim(OrderOwner::Defense, 200));
        assert!(lease.can_claim(OrderOwner::Recovery, 200));
        assert!(lease.can_claim(OrderOwner::Bridge, 200));
        assert!(lease.can_claim(OrderOwner::Scout, 400));
        lease.release(OrderOwner::Defense);
        assert!(lease.active(200));
        lease.release(OrderOwner::Strike);
        assert!(!lease.active(200));
        assert_eq!(OrderOwner::from_code(OrderOwner::Defense.code()), OrderOwner::Defense);
        assert_eq!(OrderOwner::from_code(OrderOwner::Bridge.code()), OrderOwner::Bridge);
        assert!(OrderOwner::Defense.priority() >= OrderOwner::Strike.priority());
        assert!(OrderOwner::Bridge.priority() > OrderOwner::Defense.priority());
        assert!(OrderOwner::Recovery.priority() > OrderOwner::Bridge.priority());
        assert!(OrderOwner::Strike.priority() > OrderOwner::Escort.priority());
        assert!(OrderOwner::Escort.priority() > OrderOwner::Scout.priority());
        let mut bridge = OrderLease::default();
        bridge.claim(7, OrderOwner::Bridge, 100, 300);
        assert!(!bridge.can_claim(OrderOwner::Defense, 200));
        assert!(!bridge.can_claim(OrderOwner::Strike, 200));
        assert!(bridge.can_claim(OrderOwner::Recovery, 200));
    }

    #[test]
    fn battlefield_rules_scale_recall_and_wave_commitment() {
        assert_eq!(defend_recall_radius2(2, 3), 900);
        assert_eq!(defend_recall_radius2(2, 0), i64::MAX);
        assert_eq!(defend_recall_radius2(4, 5), i64::MAX);
        assert_eq!(wave_send_count(8, 0), 6);
        assert_eq!(wave_send_count(8, 2), 4);
        assert_eq!(wave_send_count(1, 0), 1);
        assert_eq!(wave_send_count(0, 0), 0);
    }

    #[test]
    fn build_arbiter_priority() {
        assert_eq!(choose_build(true, 5, true), BuildIntent::Power);
        assert_eq!(choose_build(false, 5, true), BuildIntent::Plan(5));
        assert_eq!(choose_build(false, -1, true), BuildIntent::Resell);
        assert_eq!(choose_build(false, -1, false), BuildIntent::Idle);
    }
    #[test]
    fn kirov_formation_offsets_are_2d_and_oriented() {
        let (cols, rows, o) = kirov_formation_offsets(8, 3, 100, 0);
        assert_eq!((cols, rows), (3, 3));
        assert_eq!(o[0], (-3, -3));
        let mut unique = [(0i64, 0i64); 8];
        unique.copy_from_slice(&o[..8]);
        unique.sort();
        for i in 1..8 {
            assert_ne!(unique[i], unique[i - 1]);
        }
        let xs: Vec<i64> = o[..8].iter().map(|p| p.0).collect();
        let ys: Vec<i64> = o[..8].iter().map(|p| p.1).collect();
        assert!(xs.iter().any(|&v| v < 0) && xs.iter().any(|&v| v > 0));
        assert!(ys.iter().any(|&v| v < 0) && ys.iter().any(|&v| v > 0));
        let (_, _, rot) = kirov_formation_offsets(8, 3, 0, 100);
        assert_eq!(rot[0], (3, -3));
        let (_, _, diag) = kirov_formation_offsets(8, 3, 100, 100);
        let mut d = [(0i64, 0i64); 8];
        d.copy_from_slice(&diag[..8]);
        d.sort();
        for i in 1..8 {
            assert_ne!(d[i], d[i - 1]);
        }
        assert_eq!(kirov_formation_offsets(1, 3, 10, 0).2[0], (0, 0));
        assert_eq!(kirov_formation_offsets(0, 3, 10, 0).0, 0);
    }

}
