//! A* pathfinding on the isometric grid.
//!
//! PathGrid stores per-cell walkability and bridge metadata (ground_walkable,
//! bridge_walkable, transition, height levels). A* reads its heights and bridge
//! flags for node heights and closed lists.
//!
//! Every search asks the Foot's Unit/Infantry `+0x1AC` receiver for each
//! neighbor; its native cost class drives expansion and edge cost here. The
//! same admitted search owns its temporary markers through reconstruction and
//! both finishing passes.
//!
//! ## Dependency rules
//! - Part of sim/ — depends on map/ (resolved terrain for walkability).
//! - sim/ NEVER depends on render/, ui/, audio/, net/.

#[cfg(all(test, tests_sim_pathfinding))]
use super::blockers::BlockerNeighborCounts;
use super::blockers::BlockerView;
use super::search_table::SearchTable;
use super::zone_hierarchy::{MarkedZones, ZoneLevelGraph};
use super::zone_map::ZoneId;
use super::zone_search::PathSearchFailure;
use crate::map::bridge_facts::BRIDGE_FLAG_ANCHOR_SELF;
use crate::map::resolved_terrain::ResolvedTerrainGrid;
use crate::map::tube_facts::TubeId;
use crate::rules::terrain_rules::LandType;
use crate::sim::sim_geo::{BridgeOverlayLookup, MovementLayer, NoBridgeOverlays};
use crate::util::direction::DIRECTION_DELTAS;
use crate::util::native_x87::{
    NativeF32Bits, NativeF64Bits, X87Chop53, X87Ordering, chop_sum_f32, sqrt_approx_square_bits_in,
    sqrt_approx_table_ref,
};
use std::cell::{Cell, RefCell};

#[path = "bridge_route.rs"]
mod bridge_route;
#[path = "corner.rs"]
mod corner;
#[path = "corridor.rs"]
mod corridor;
#[path = "passage.rs"]
mod passage;
pub use passage::{Approach as FileApproachKind, FileApproach, Passage};
#[path = "quad_heap.rs"]
mod quad_heap;
use quad_heap::QuadHeap;

/// Packed 4-byte closed-cell descriptor:
/// - bits `0..20`: parent cell index (`< 1 << 20`, up to 1024x1024 grids)
/// - bit `20`: parent bridge-layer flag (`CAME_FROM_BRIDGE`)
/// - bit `21`: no-parent / start sentinel (`DESCRIPTOR_NO_PARENT`)
/// - bits `22..32`: signed 10-bit path height (`-512..=511`)
///
/// Keeping each descriptor in 4 bytes instead of 12 shrinks a 500x500
/// thread-local closed table from 3 MB to 1 MB so parallel path workers stay
/// L2-resident. The closed `g` cost (only queried at the goal cell or at tube
/// exits) is stored separately.
#[derive(Clone, Copy)]
struct PathDescriptor(u32);

const DESCRIPTOR_NO_PARENT: u32 = 1 << 21;
const DESCRIPTOR_PARENT_MASK: u32 = (1 << 21) - 1;
const DESCRIPTOR_HEIGHT_SHIFT: u32 = 22;

impl PathDescriptor {
    const UNVISITED: Self = Self(DESCRIPTOR_NO_PARENT);

    #[inline(always)]
    fn new(parent_encoded: u32, height: i16) -> Self {
        debug_assert!(
            (-512..=511).contains(&height),
            "A* descriptor height {height} exceeds 10-bit signed range"
        );
        let parent_bits = if parent_encoded == u32::MAX {
            DESCRIPTOR_NO_PARENT
        } else {
            debug_assert_eq!(parent_encoded & !DESCRIPTOR_PARENT_MASK, 0);
            parent_encoded
        };
        Self(parent_bits | (((height as i32) << DESCRIPTOR_HEIGHT_SHIFT) as u32))
    }

    #[inline(always)]
    fn parent_encoded(self) -> u32 {
        if self.0 & DESCRIPTOR_NO_PARENT != 0 {
            u32::MAX
        } else {
            self.0 & DESCRIPTOR_PARENT_MASK
        }
    }

    #[inline(always)]
    fn height(self) -> i16 {
        ((self.0 as i32) >> DESCRIPTOR_HEIGHT_SHIFT) as i16
    }
}

/// One layer's closed list: a (cell, layer) is closed in the running search
/// while it holds a descriptor. Closing writes the descriptor
/// (close-on-generation), so a closed cell's parent and height are current.
type ClosedLayer = SearchTable<PathDescriptor>;

/// The open list, unbounded. Residual: `AStar_create_node` takes each node
/// from a pool of 65,536 (`PathfinderClass+0x10`, allocated at `0x0042A7E0`)
/// with no bound check (`0x0042A466..0x0042A479`), so gamemd's 65,537th node
/// lands on the pool's count and the search corrupts memory from there on.
/// The open list's native size, `0x10000` (`0x0042A760`), can only bind after
/// that. VERA creates nodes on demand and bounds neither. Trigger: a search
/// creating more than 65,536 nodes, one per reached cell and layer. Effect:
/// the search goes on where gamemd's corrupts memory. Frequency: searches
/// reaching more than about 65,000 cells, such as long routes on the 500x500
/// scale map (about 125,000 cells). Downstream risk: none within VERA.
type OpenList = crate::util::native_heap::NativeHeap<AStarNode>;
const OPEN_LIST_SIZE: usize = usize::MAX;

/// Reusable scratch for `astar_search`. Lives in a thread-local so repeated
/// repaths share one set of full-map-sized buffers instead of allocating them
/// per call (was the dominant heap pressure source during repath storms —
/// engineer micro, scatter cascades).
///
/// A search touches only the cells it reaches, so `reset` clears only the
/// closed lists' one bit per cell, not their entries (see `SearchTable`). The
/// buffers grow when a map is bigger than any before; the open list is
/// cleared but keeps capacity. Use through `with_pathfind_workspace` only; it
/// asserts non-reentrancy so a future recursive A* caller fails loudly instead
/// of silently sharing buffers.
struct PathfindWorkspace {
    ground: ClosedLayer,
    bridge: ClosedLayer,
    /// Closed-node `g` costs, resized and written only on maps with tubes
    /// (maps without tubes only ever query closed `g` at the single goal cell).
    ground_g: Vec<f32>,
    bridge_g: Vec<f32>,
    /// The stock search's open list.
    open: OpenList,
    /// The corridor search's open list, whose order between equal totals is
    /// the push order ([`QuadHeap`]).
    corridor_open: QuadHeap,
}

impl Default for PathfindWorkspace {
    fn default() -> Self {
        Self {
            ground: ClosedLayer::default(),
            bridge: ClosedLayer::default(),
            ground_g: Vec::new(),
            bridge_g: Vec::new(),
            open: OpenList::new(OPEN_LIST_SIZE),
            corridor_open: QuadHeap::default(),
        }
    }
}

impl PathfindWorkspace {
    fn reset(&mut self, total_cells: usize, need_bridge: bool, need_tube_g: bool, widen: bool) {
        self.ground.begin(total_cells, PathDescriptor::UNVISITED);
        if need_bridge {
            self.bridge.begin(total_cells, PathDescriptor::UNVISITED);
        }
        if need_tube_g {
            if self.ground_g.len() < total_cells {
                self.ground_g.resize(total_cells, 0.0);
            }
            if need_bridge && self.bridge_g.len() < total_cells {
                self.bridge_g.resize(total_cells, 0.0);
            }
        }
        if widen {
            self.corridor_open.clear();
        } else {
            self.open.clear();
        }
    }
}

thread_local! {
    /// Thread-local reusable A* scratch. Safe because:
    ///   - each thread has its own (the batched path searches,
    ///     `movement::path_batch`, run A* on worker threads),
    ///   - A* never recursively invokes A* (no reentrancy),
    ///   - the workspace holds zero hashed sim state — pure scratch.
    /// `try_borrow_mut` panics with a clear message if either invariant is
    /// ever broken by a future refactor.
    static PATHFIND_WORKSPACE: RefCell<PathfindWorkspace> =
        RefCell::new(PathfindWorkspace::default());
}

/// Run `body` with exclusive mutable access to the thread-local A* workspace,
/// reset for a search over `total_cells` cells.
fn with_pathfind_workspace<R>(
    total_cells: usize,
    need_bridge: bool,
    need_tube_g: bool,
    widen: bool,
    body: impl FnOnce(&mut PathfindWorkspace) -> R,
) -> R {
    PATHFIND_WORKSPACE.with(|cell| {
        let mut ws = cell
            .try_borrow_mut()
            .expect("PATHFIND_WORKSPACE re-entered — A* is not allowed to call A* recursively");
        ws.reset(total_cells, need_bridge, need_tube_g, widen);
        body(&mut ws)
    })
}

thread_local! {
    /// The expansions this thread's finished searches ([`astar_search`])
    /// have made, for [`search_steps`].
    static SEARCH_STEPS: Cell<u64> = const { Cell::new(0) };
}

/// The expansions this thread's finished searches have made. VERA-only: the
/// path batch measures a search's work by the difference across it. Work
/// that waits on the worker pool may run other items on this thread, whose
/// searches would count too.
pub fn search_steps() -> u64 {
    SEARCH_STEPS.with(Cell::get)
}

/// The expansions between two asks of [`SearchFootEntry::keeps_searching`].
const PROGRESS_STRIDE: u32 = 128;

/// The expansions a search may make. `AStar_main_loop` takes its limit as an
/// argument and resolves a negative one to `0xFFF7` (`0x00429D51..0x00429D59`);
/// both callers (`0x004CBC1E`, `0x00504D9B`) pass -1. The loop tests it
/// before each node's goal test (`0x00429D6D..0x00429D79`).
pub const MAX_SEARCH_NODES: u32 = 0xFFF7;

/// A stock route found after exactly this many expansions is refused (`CMP
/// ECX,0x2710` at `0x0042A3E2`), whether at the goal or at the blocked-goal
/// tail.
const REFUSED_EXPANSION_COUNT: u32 = 10_000;

/// Code-2 (friendly moving) cost multipliers of `AStar_compute_edge_cost`
/// (`0x00429830`). See [`code2_multiplier`].
const CODE2_MULT_CLEARING: i32 = 1; // the class base: the chain clears
const CODE2_MULT_JAM: i32 = 4; // a nonzero urgency, or a jammed chain
const CODE2_MULT_ROUTE_AROUND: i32 = 1000; // urgency 2: route around

/// The objects the urgency-0 chain tests before it jams: its loop counter
/// runs to 10 (`0x00429978..0x0042997E`).
pub const CODE2_CHAIN_MAX_HOPS: usize = 10;

/// The code-2 multiplier of `AStar_compute_edge_cost @ 0x00429830`
/// (`0x00429878..0x004299A6`). A nonzero urgency (`PathfinderClass+0x3C`)
/// jams (4.0), and urgency 2 routes around (1000.0); urgency 0 asks
/// `chain_jams` whether the traffic ahead jams (4.0) or clears, keeping the
/// class base (1.0).
pub fn code2_multiplier<E>(
    urgency: u8,
    chain_jams: impl FnOnce() -> Result<bool, E>,
) -> Result<i32, E> {
    Ok(match urgency {
        0 if chain_jams()? => CODE2_MULT_JAM,
        0 => CODE2_MULT_CLEARING,
        2 => CODE2_MULT_ROUTE_AROUND,
        _ => CODE2_MULT_JAM,
    })
}

/// Temporary A* marker cost multiplier for `CellClass+0x140 & 0x40000`.
/// The original toggles this bit around one search; Rust models it as a
/// search-scoped overlay instead of mutating persistent `PathGrid` cells.
const SEARCH_MARKER_COST_MULTIPLIER: i32 = 4;

/// Search-scoped destination-cell cost overlay for the gamemd.exe temporary
/// `CellClass+0x140 & 0x40000` A* marker.
///
/// Marking uses XOR parity: toggling the same cell twice cancels it, matching
/// the original bitwise lifecycle and peer-path replay behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchMarkerOverlay {
    /// The marked cells as `x << 16 | y`, ascending. A* asks about most
    /// candidates it creates, so a lookup is a binary search of one small
    /// array, and a cell outside the marked range is answered at once.
    cells: Vec<u32>,
}

impl SearchMarkerOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(cell: (u16, u16)) -> u32 {
        u32::from(cell.0) << 16 | u32::from(cell.1)
    }

    #[inline]
    pub fn toggle(&mut self, cell: (u16, u16)) {
        match self.cells.binary_search(&Self::key(cell)) {
            Ok(at) => {
                self.cells.remove(at);
            }
            Err(at) => self.cells.insert(at, Self::key(cell)),
        }
    }

    #[inline]
    pub fn contains(&self, cell: (u16, u16)) -> bool {
        let key = Self::key(cell);
        match (self.cells.first(), self.cells.last()) {
            (Some(&first), Some(&last)) if (first..=last).contains(&key) => {
                self.cells.binary_search(&key).is_ok()
            }
            _ => false,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// IronMarshal congestion density field (opt-in; see
/// `docs/ironmarshal/BENCH.md`): a snapshot of how crowded each cell's
/// neighbourhood is, priced into A* edge costs so routes spread around
/// jams instead of piling into them. Each live mobile ground unit stamps
/// a 5x5 kernel (Chebyshev distance 0/1/2 weighs 4/2/1); entering a cell
/// costs an extra `alpha * min(density, 16) / 4`, with
/// `alpha = alpha_quarters / 4`. The extra is an exact multiple of 1/16,
/// so binary32 edge costs stay exact and searches deterministic. It
/// prices routes only: admission is unchanged, an occupied cell is still
/// not enterable. Absent (`None` in [`AStarOptions`]) is the upstream
/// behaviour, bit for bit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CongestionField {
    width: u16,
    height: u16,
    alpha_quarters: u8,
    density: Vec<u8>,
    /// IronMarshal M4b flat-ground yield order (opt-in, `--yield` in
    /// sim-bench): whether the yield pricing below is on, and its
    /// oncoming-flow strength beta in quarters. Beta 0 keeps only the
    /// keep-right lane preference.
    yield_on: bool,
    yield_beta_quarters: u8,
    /// M4.2 exit-clear flow strength when yield itself is off:
    /// prices only the stamped corridor flow, without turning
    /// on keep-right or unit-flow pricing map-wide.
    clear_beta_quarters: u8,
    /// M4.2: bridge segments whose exit corridor is priced;
    /// keep-right lane pricing applies to trips crossing one
    /// even when M4b yield is off, and nowhere else.
    clear_segments: Vec<((u16, u16, u16, u16), bool)>,
    /// Summed travel heading of the units around each cell, stamped
    /// with the same 5x5 kernel as the density. A step against the
    /// local flow is priced, a step with it is not, so two columns
    /// meeting on open ground sort into lanes instead of widening
    /// into each other the way direction-blind density pricing made
    /// them do (see `docs/ironmarshal/BENCH.md`, M3 sweep).
    flow_x: Vec<i16>,
    flow_y: Vec<i16>,
    /// IronMarshal M4c interface direction commitment (opt-in,
    /// `--interface-lock` in sim-bench): on each travel axis one
    /// direction holds the right of way and the other pays a
    /// strong oncoming-flow price, so the yielding column routes
    /// aside instead of both columns detouring into each other
    /// (symmetric yield pricing, M4b). `interface_phase` flips
    /// the committed direction every period (ageing), derived
    /// from the simulation tick, so a load that re-enables the
    /// mode resumes the same phase.
    interface_on: bool,
    interface_phase: bool,
    interface_gate: u8,
    /// M4c lane commitment: minimum right-of-line offset in
    /// quarter cells a long trip must keep (see
    /// `interface_lane_blocks`).
    interface_lane_q: Option<i32>,
    interface_budget: u64,
    interface_hold: bool,
    /// M4d scoped hold: minimum remaining trip (Manhattan
    /// cells to destination) for the batch hold to apply;
    /// 0 keeps the M4c behaviour (the entry gate's >16 long
    /// trip test only). Short trips (bridge crossings) are
    /// exempt: holding a column whose whole trip is a bridge
    /// deck just freezes it in the exit corridor.
    interface_hold_trip: i32,
    /// M4d scoped hold: hold only plain Move orders, never
    /// attack-move or other combat missions. Batching a
    /// logistics move is acceptable; freezing half an
    /// attacking army on an axis phase is not.
    interface_hold_move_only: bool,
    /// M4d scoped hold: density cap. A unit whose stamped
    /// neighbourhood density exceeds this is exempt: batching
    /// a mass army already packed shoulder to shoulder
    /// (Death march, 1000 a side) freezes half of it and
    /// floods the path batch, while a column still in open
    /// order (flat120, 100 a side) batches cleanly. 0 is no
    /// cap (M4c behaviour).
    interface_hold_density: u8,
    /// Stage 6 player-order exemption: this per-house view
    /// belongs to an active human player's house, whose
    /// explicit move/patrol orders are never batch-held
    /// (player intent outranks traffic batching, the same
    /// semantics as convoy owner-order cancellation). The
    /// global field and computer/passive houses' views keep
    /// the hold, so AI columns still batch and the bench
    /// matrix (passive harness houses) is unchanged.
    interface_hold_exempt: bool,
    /// IronMarshal M4e faction awareness: this snapshot is one
    /// house's view -- density/flow stamped from allied units
    /// only, and `contact` stamped (radius 6) from enemy units.
    /// A held unit with enemy contact is released from the
    /// batch hold instead of queueing under fire.
    faction: bool,
    contact: Vec<u8>,
    /// IronMarshal M4g adaptive grading (opt-in, `--adaptive`):
    /// the density cap becomes a smooth phase-fraction gate
    /// instead of a cliff, and batch-held units suppress
    /// re-path escalation (see `interface_hold_waiting`).
    adaptive: bool,
    /// Position inside the current interface period, permille.
    interface_phase_frac: u16,
    /// Live mobile units stamped into this snapshot: the
    /// scale grade for the hold (see `rebuild`).
    unit_count: u32,
}

impl CongestionField {
    pub fn new(width: u16, height: u16, alpha_quarters: u8) -> Self {
        let cells = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            alpha_quarters,
            density: vec![0; cells],
            yield_on: false,
            yield_beta_quarters: 0,
            clear_beta_quarters: 0,
            clear_segments: Vec::new(),
            flow_x: vec![0; cells],
            flow_y: vec![0; cells],
            interface_on: false,
            interface_phase: false,
            interface_gate: 0,
            interface_lane_q: None,
            interface_budget: 1,
            interface_hold: false,
            interface_hold_trip: 0,
            interface_hold_move_only: false,
            interface_hold_density: 0,
            interface_hold_exempt: false,
            faction: false,
            contact: vec![0; cells],
            adaptive: false,
            interface_phase_frac: 0,
            unit_count: 0,
        }
    }

    pub fn set_faction(&mut self, faction: bool) {
        self.faction = faction;
    }

    pub fn faction_on(&self) -> bool {
        self.faction
    }

    /// Stamp enemy contact around `cell` (Chebyshev radius 6,
    /// about a tank gun's reach): a batch-held unit standing in
    /// contact is released by `interface_hold_blocks`.
    pub fn stamp_contact(&mut self, cell: (u16, u16)) {
        for dy in -6i32..=6 {
            for dx in -6i32..=6 {
                let (x, y) = (i32::from(cell.0) + dx, i32::from(cell.1) + dy);
                if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
                    continue;
                }
                let index = y as usize * usize::from(self.width) + x as usize;
                self.contact[index] = 1;
            }
        }
    }

    /// Turn the M4b yield pricing on at strength `beta_quarters`
    /// (beta x 4; 0 is keep-right only).
    pub fn set_yield(&mut self, beta_quarters: u8) {
        self.yield_on = true;
        self.yield_beta_quarters = beta_quarters;
    }

    pub fn yield_on(&self) -> bool {
        self.yield_on
    }

    /// Turn the M4c interface direction commitment on for this
    /// snapshot; `phase` selects which direction of each axis
    /// yields this period.
    pub fn set_interface(&mut self, phase: bool, gate: u8) {
        self.interface_on = true;
        self.interface_phase = phase;
        self.interface_gate = gate;
    }

    /// M4c admission half: a yielding-direction step into a cell
    /// whose stamped flow runs strongly against it is refused
    /// (code 2, the friendly-queue class), so the yielding
    /// column queues before the interface while the committed
    /// direction passes. Pricing alone measured weak on
    /// flat120 (97/200 best, and worse stacked on yield): both
    /// columns were already interlocked before prices could
    /// separate them. `interface_gate` is the against-flow
    /// threshold; 0 is pricing only.
    pub fn interface_blocks(&self, from: (u16, u16), to: (u16, u16)) -> bool {
        if !self.interface_on || self.interface_gate == 0 {
            return false;
        }
        if to.0 >= self.width || to.1 >= self.height {
            return false;
        }
        let step = (
            i32::from(to.0) - i32::from(from.0),
            i32::from(to.1) - i32::from(from.1),
        );
        if step == (0, 0) || step.0.abs() > 1 || step.1.abs() > 1 {
            return false;
        }
        let canonical = step.0 > 0 || (step.0 == 0 && step.1 > 0);
        if canonical == self.interface_phase {
            return false;
        }
        let index = usize::from(to.1) * usize::from(self.width) + usize::from(to.0);
        let against =
            -(step.0 * i32::from(self.flow_x[index]) + step.1 * i32::from(self.flow_y[index]));
        against >= i32::from(self.interface_gate)
    }

    pub fn interface_on(&self) -> bool {
        self.interface_on
    }

    pub fn set_interface_lane(&mut self, lane_q: i32) {
        self.interface_lane_q = Some(lane_q);
    }

    pub fn set_interface_budget(&mut self, budget: u64) {
        self.interface_budget = budget.max(1);
    }

    pub fn interface_budget(&self) -> u64 {
        self.interface_budget
    }

    pub fn set_interface_hold(&mut self, hold: bool) {
        self.interface_hold = hold;
    }

    pub fn interface_hold_on(&self) -> bool {
        self.interface_hold
    }

    pub fn set_interface_hold_trip(&mut self, trip: i32) {
        self.interface_hold_trip = trip;
    }

    pub fn set_interface_hold_move_only(&mut self, move_only: bool) {
        self.interface_hold_move_only = move_only;
    }

    pub fn interface_hold_move_only(&self) -> bool {
        self.interface_hold_move_only
    }

    pub fn set_interface_hold_density(&mut self, density: u8) {
        self.interface_hold_density = density;
    }

    pub fn set_interface_hold_exempt(&mut self, exempt: bool) {
        self.interface_hold_exempt = exempt;
    }

    pub fn interface_hold_exempt(&self) -> bool {
        self.interface_hold_exempt
    }

    pub fn set_adaptive(&mut self, adaptive: bool) {
        self.adaptive = adaptive;
    }

    pub fn adaptive_on(&self) -> bool {
        self.adaptive
    }

    /// M4g density grading. Non-adaptive is the M4d hard cap:
    /// neighbourhood density above the cap exempts the unit.
    /// Adaptive smooths the cliff (validation: cap 25/26/27
    /// swung flat arrivals 106/133/116): density at or below
    /// cap-4 holds for the whole phase, cap+4 or above never
    /// holds, and the band between holds for a phase fraction
    /// that shrinks linearly with density, so a one-point cap
    /// change moves only a slice of the phase instead of
    /// flipping whole columns.
    fn density_exempts(&self, density: u8) -> bool {
        let mut cap = i32::from(self.interface_hold_density);
        let density = i32::from(density);
        if !self.adaptive {
            return density > cap;
        }
        // M4j faction density grade: a per-house field stamps
        // allied density only, roughly half the global packing
        // the cap was calibrated on, so in a medium army the
        // exemption almost never fires and the held column
        // re-paths against the hold (Death march400
        // adaptive+faction requests 14,938 vs adaptive
        // 10,302, off 7,896; cap 13 by hand measured 10,987).
        // Halving the cap in the medium band restores the
        // exemption share; small crossings (<=240, flat120
        // faction arrivals 106 measured worse at cap 13) and
        // mass armies (>900) keep the calibrated cap.
        if self.faction && (241..=900).contains(&self.unit_count) {
            cap /= 2;
        }
        if density <= cap - 4 {
            return false;
        }
        if density > cap {
            return true;
        }
        // The 4 density points below the cap hold for a
        // shrinking share of the phase instead of the whole
        // phase, so a one-point cap change moves a slice of
        // the phase (validation cliff: cap 25/26/27 swung
        // arrivals 106/133/116). Above the cap stays exempt:
        // holding the densest core measured worse, it is the
        // packed mass the cap exists to release. Scaled by
        // the army-size grade.
        i32::from(self.interface_phase_frac) * 5 >= (cap + 1 - density) * self.hold_scale_permille()
    }

    /// M4g army-size grade for the batch hold, permille of
    /// the phase the hold may occupy. Validation: a 200-unit
    /// crossing column and a 2,000-unit march batch cleanly,
    /// a 400-unit march floods re-paths -- a medium army has
    /// room to flow around the interface and batching only
    /// freezes it, while a small column interlocks whole and
    /// a mass army saturates the map either way. The share
    /// ramps down across 240..320 live mobile units, rests
    /// at zero through the medium band, and ramps back up
    /// across 900..1,400.
    fn hold_scale_permille(&self) -> i32 {
        if !self.adaptive {
            return 1000;
        }
        let count = i32::try_from(self.unit_count).unwrap_or(i32::MAX);
        match count {
            ..=240 => 1000,
            241..=320 => (320 - count) * 1000 / 80,
            321..=900 => 0,
            901..=1400 => (count - 900) * 1000 / 500,
            _ => 1000,
        }
    }

    /// M4g: whether a unit at `cell` bound for `dest` is in
    /// the batch-held column this phase. Held units must not
    /// escalate re-paths: validation measured the 400-unit
    /// march request flood (7,896 -> 45,380) as held units
    /// re-pathing against the hold, while the 200-unit
    /// crossing and 2,000-unit march stayed healthy. The
    /// movement ladders consult this and simply wait out the
    /// phase, like bridge-lock waiters.
    pub fn interface_hold_waiting(&self, cell: (u16, u16), dest: (u16, u16)) -> bool {
        if !self.adaptive
            || !self.interface_on
            || !self.interface_hold
            || self.interface_hold_exempt
        {
            return false;
        }
        if self.hold_scale_permille() == 0 {
            return false;
        }
        // Small columns keep the re-path shuffle that helps
        // them sort at the interface (flat120 enemy measured
        // worse with suppression); the flood suppression
        // exists for is a medium/mass-army effect.
        if self.unit_count <= 240 {
            return false;
        }
        let toward = (
            i32::from(dest.0) - i32::from(cell.0),
            i32::from(dest.1) - i32::from(cell.1),
        );
        if toward.0.abs() + toward.1.abs() <= self.interface_hold_trip.max(16) {
            return false;
        }
        // Canonical advancing step: the diagonal step toward
        // the destination, whose canonical sign
        // `interface_hold_blocks` reads from its x component
        // first. (Dominant-axis reading missed diagonal
        // marches, whose held units kept re-pathing.)
        let canonical = if toward.0 != 0 {
            toward.0 > 0
        } else {
            toward.1 > 0
        };
        if canonical == self.interface_phase {
            return false;
        }
        if cell.0 >= self.width || cell.1 >= self.height {
            return false;
        }
        let index = usize::from(cell.1) * usize::from(self.width) + usize::from(cell.0);
        if self.faction && self.contact[index] > 0 {
            return false;
        }
        if self.interface_hold_density > 0 && self.density_exempts(self.density[index]) {
            return false;
        }
        true
    }

    /// M4c batch hold, movement half: during a phase, the
    /// yielding direction may not take an advancing step at
    /// all, so its column waits where it stands while the
    /// committed direction crosses open ground; the phase
    /// flip releases it. Movement-only (searches still route
    /// normally), like M4.3 metering.
    pub fn interface_hold_blocks(
        &self,
        from: (u16, u16),
        to: (u16, u16),
        dest: (u16, u16),
    ) -> bool {
        if !self.interface_on || !self.interface_hold || self.interface_hold_exempt {
            return false;
        }
        let step = (
            i32::from(to.0) - i32::from(from.0),
            i32::from(to.1) - i32::from(from.1),
        );
        if step == (0, 0) || step.0.abs() > 1 || step.1.abs() > 1 {
            return false;
        }
        let canonical = step.0 > 0 || (step.0 == 0 && step.1 > 0);
        if canonical == self.interface_phase {
            return false;
        }
        // M4g army-size grade: in the medium band the hold
        // rests entirely (see `hold_scale_permille`); the
        // density band applies the same share per unit.
        if self.adaptive && self.hold_scale_permille() == 0 {
            return false;
        }
        let toward = (
            i32::from(dest.0) - i32::from(from.0),
            i32::from(dest.1) - i32::from(from.1),
        );
        if step.0 * toward.0 + step.1 * toward.1 <= 0 {
            return false;
        }
        // M4d scope: only long marches are batched. A held
        // unit does not move, so its remaining trip stays
        // above the threshold for the whole phase; the
        // committed column's remaining trip falls below it
        // as it crosses, so the flip does not freeze it
        // mid-interface.
        if toward.0.abs() + toward.1.abs() <= self.interface_hold_trip {
            return false;
        }
        // M4e enemy-contact interrupt: never batch-hold a unit
        // with an enemy in reach; it may move and fight back.
        if self.faction
            && from.0 < self.width
            && from.1 < self.height
            && self.contact[usize::from(from.1) * usize::from(self.width) + usize::from(from.0)] > 0
        {
            return false;
        }
        if self.interface_hold_density > 0
            && from.0 < self.width
            && from.1 < self.height
            && self.density_exempts(
                self.density[usize::from(from.1) * usize::from(self.width) + usize::from(from.0)],
            )
        {
            return false;
        }
        // With a gate threshold set, hold only near the
        // interface itself (stamped opposing flow at the
        // target), so columns advance freely until contact
        // instead of waiting at spawn map-wide.
        if self.interface_gate > 0 {
            if to.0 >= self.width || to.1 >= self.height {
                return false;
            }
            let index = usize::from(to.1) * usize::from(self.width) + usize::from(to.0);
            let against =
                -(step.0 * i32::from(self.flow_x[index]) + step.1 * i32::from(self.flow_y[index]));
            return against >= i32::from(self.interface_gate);
        }
        true
    }

    pub fn interface_lane_on(&self) -> bool {
        self.interface_lane_q.is_some()
    }

    /// M4c lane commitment, admission half: keep-right upgraded
    /// from a price (M4b, max 1/2 a step) to a commitment. A
    /// long trip may not step to a cell less than the lane
    /// offset to the right of its destination line unless the
    /// step improves its lateral offset, so each column is
    /// forced into its right-hand lane before the interface
    /// and the two lanes are disjoint by construction. Steps
    /// that improve the offset are always allowed, so a unit
    /// starting left of its lane can always climb into it.
    pub fn interface_lane_blocks(
        &self,
        from: (u16, u16),
        to: (u16, u16),
        dest: (u16, u16),
    ) -> bool {
        let Some(lane_q) = self.interface_lane_q else {
            return false;
        };
        let (dx, dy) = (
            i32::from(dest.0) - i32::from(from.0),
            i32::from(dest.1) - i32::from(from.1),
        );
        let trip = (
            if dx.abs() >= dy.abs() { dx.signum() } else { 0 },
            if dy.abs() >= dx.abs() { dy.signum() } else { 0 },
        );
        if trip == (0, 0) {
            return false;
        }
        let lateral_q = |cell: (u16, u16)| {
            let offset = (
                i32::from(cell.0) - i32::from(dest.0),
                i32::from(cell.1) - i32::from(dest.1),
            );
            let cross = trip.0 * offset.1 - trip.1 * offset.0;
            cross * 4 / (trip.0.abs() + trip.1.abs())
        };
        let to_q = lateral_q(to);
        to_q < lane_q && to_q <= lateral_q(from)
    }

    pub fn set_clear_beta(&mut self, beta_quarters: u8) {
        self.clear_beta_quarters = beta_quarters;
    }

    pub fn note_clear_segment(&mut self, bounds: (u16, u16, u16, u16), axis_x: bool) {
        self.clear_segments.push((bounds, axis_x));
    }

    fn trip_crosses_clear_segment(&self, start: (u16, u16), goal: (u16, u16)) -> bool {
        self.clear_segments.iter().any(|&(bounds, axis_x)| {
            let (low, high, from, to) = if axis_x {
                (
                    i32::from(bounds.0),
                    i32::from(bounds.2),
                    i32::from(start.0),
                    i32::from(goal.0),
                )
            } else {
                (
                    i32::from(bounds.1),
                    i32::from(bounds.3),
                    i32::from(start.1),
                    i32::from(goal.1),
                )
            };
            (from < low && to > high) || (from > high && to < low)
        })
    }

    /// Whether searches should price steps against the flow
    /// field at all (M4b yield, or M4.2 corridor flow alone).
    pub fn flow_pricing_on(&self) -> bool {
        self.yield_on || self.clear_beta_quarters > 0 || self.interface_on
    }

    /// Stamp one unit at `cell` with the 5x5 kernel.
    pub fn stamp(&mut self, cell: (u16, u16)) {
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let (x, y) = (i32::from(cell.0) + dx, i32::from(cell.1) + dy);
                if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
                    continue;
                }
                let weight = match dx.abs().max(dy.abs()) {
                    0 => 4,
                    1 => 2,
                    _ => 1,
                };
                let index = y as usize * usize::from(self.width) + x as usize;
                self.density[index] = self.density[index].saturating_add(weight);
            }
        }
    }

    /// The extra edge cost of entering `cell`.
    #[inline]
    pub fn edge_extra(&self, cell: (u16, u16)) -> f32 {
        if cell.0 >= self.width || cell.1 >= self.height {
            return 0.0;
        }
        let density =
            self.density[usize::from(cell.1) * usize::from(self.width) + usize::from(cell.0)];
        f32::from(self.alpha_quarters) * f32::from(density.min(16)) / 16.0
    }

    // -- Read-only diagnostics view (the renderer's congestion overlay) --

    /// The field width in cells.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// The field height in cells.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// The stamped density at `cell`: the 5x5 kernel's saturating
    /// sum, the raw number the pricing reads capped at 16. 0 outside
    /// the field.
    pub fn density_at(&self, cell: (u16, u16)) -> u8 {
        if cell.0 >= self.width || cell.1 >= self.height {
            return 0;
        }
        self.density[usize::from(cell.1) * usize::from(self.width) + usize::from(cell.0)]
    }

    /// The stamped enemy-contact flag at `cell` (the faction view's
    /// radius-6 stamp). Always 0 on the global snapshot: contact only
    /// exists on a house's own view.
    pub fn contact_at(&self, cell: (u16, u16)) -> u8 {
        if !self.faction || cell.0 >= self.width || cell.1 >= self.height {
            return 0;
        }
        self.contact[usize::from(cell.1) * usize::from(self.width) + usize::from(cell.0)]
    }

    /// The pricing alpha in quarters: one full density cell costs
    /// this many quarter steps extra.
    pub fn alpha_quarters(&self) -> u8 {
        self.alpha_quarters
    }

    /// The number of mobile units stamped into this snapshot.
    pub fn unit_count(&self) -> u32 {
        self.unit_count
    }

    /// Stamp one unit travelling in `heading` (an eight-way step) at
    /// `cell` into the flow field, with the density kernel's weights.
    /// (A forward-projected cone was tried and made flat120 worse:
    /// it priced the opposing column's whole approach, so searches
    /// spread wider instead of sorting into lanes. See BENCH.md.)
    pub fn stamp_flow(&mut self, cell: (u16, u16), heading: (i8, i8)) {
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let (x, y) = (i32::from(cell.0) + dx, i32::from(cell.1) + dy);
                if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
                    continue;
                }
                let weight = match dx.abs().max(dy.abs()) {
                    0 => 4,
                    1 => 2,
                    _ => 1,
                };
                let index = y as usize * usize::from(self.width) + x as usize;
                self.flow_x[index] =
                    self.flow_x[index].saturating_add(weight * i16::from(heading.0));
                self.flow_y[index] =
                    self.flow_y[index].saturating_add(weight * i16::from(heading.1));
            }
        }
    }

    /// The M4b yield extra for one step `from` -> `to` of a search
    /// from `start` to `goal`: oncoming-flow pricing plus a
    /// keep-right lane preference. Both terms are exact binary
    /// fractions, so edge costs stay exact and searches
    /// deterministic. Prices routes only; admission is unchanged.
    ///
    /// Keep-right is a potential on the signed lateral offset from
    /// the line through `goal` along the trip direction: cells up to
    /// four to the right of the line are cheapest, cells to the left
    /// pay up to 1/2 a step extra. (A 4x stronger gradient was tried
    /// and made flat120 worse: searches spent their expansion budget
    /// hugging the lane instead of routing around the interface.) Anchoring the line at `goal`
    /// (not `start`) keeps the lane absolute across re-plans instead
    /// of drifting further right at every window. Two opposing
    /// columns read the same geographic line from opposite ends, so
    /// each one's right is the other's left and the columns separate
    /// before they meet. In this isometric grid the cross product
    /// `trip x offset` is positive on the screen right-hand side.
    #[inline]
    pub fn yield_extra(
        &self,
        from: (u16, u16),
        to: (u16, u16),
        start: (u16, u16),
        goal: (u16, u16),
    ) -> f32 {
        let mut extra = 0.0;
        // M4g context grade: flat-ground yield pricing is for
        // long marches. A short trip crossing a bridge deck
        // is the bridge lock's context, and map-wide flow
        // pricing there measured harmful on every retail
        // bridge (Deadman allied 66 -> 13 with the full
        // combo always on). Clear-corridor pricing for a
        // trip crossing a graded segment still applies.
        let trip_cells = (i32::from(goal.0) - i32::from(start.0)).abs()
            + (i32::from(goal.1) - i32::from(start.1)).abs();
        let clear_trip = self.trip_crosses_clear_segment(start, goal);
        if self.adaptive && trip_cells <= 48 && !clear_trip {
            return 0.0;
        }
        let beta_quarters = if self.yield_on && !(self.adaptive && trip_cells <= 48) {
            self.yield_beta_quarters
        } else {
            self.clear_beta_quarters
        };
        if (beta_quarters > 0 || self.interface_on) && to.0 < self.width && to.1 < self.height {
            let index = usize::from(to.1) * usize::from(self.width) + usize::from(to.0);
            let step = (
                i32::from(to.0) - i32::from(from.0),
                i32::from(to.1) - i32::from(from.1),
            );
            let against =
                -(step.0 * i32::from(self.flow_x[index]) + step.1 * i32::from(self.flow_y[index]));
            if against > 0 {
                extra += f32::from(beta_quarters) * f32::from(against.min(16) as u8) / 32.0;
            }
            // M4c: the yielding direction of each axis pays a
            // further strong price against the local flow; the
            // committed direction pays nothing extra, so only
            // one column routes aside. Canonical direction of
            // an axis is the step whose first nonzero component
            // is positive; the phase flips which side yields.
            if self.interface_on && !self.interface_hold && against > 0 {
                let canonical = step.0 > 0 || (step.0 == 0 && step.1 > 0);
                if canonical != self.interface_phase {
                    extra += f32::from(against.min(16) as u8) / 4.0;
                }
            }
        }
        // Eight-way trip direction, as `corridor::heading` quantizes.
        let (dx, dy) = (
            i32::from(goal.0) - i32::from(start.0),
            i32::from(goal.1) - i32::from(start.1),
        );
        let trip = (
            if dx.abs() >= dy.abs() { dx.signum() } else { 0 },
            if dy.abs() >= dx.abs() { dy.signum() } else { 0 },
        );
        if ((self.yield_on && !(self.adaptive && trip_cells <= 48)) || clear_trip) && trip != (0, 0)
        {
            // Lateral offset of `to` from the goal line, in quarter
            // cells, positive to the right.
            let offset = (
                i32::from(to.0) - i32::from(goal.0),
                i32::from(to.1) - i32::from(goal.1),
            );
            let cross = trip.0 * offset.1 - trip.1 * offset.0;
            let lateral_q = cross * 4 / (trip.0.abs() + trip.1.abs());
            const CAP_Q: i32 = 16; // four cells of lane offset
            extra += (CAP_Q - lateral_q.clamp(-CAP_Q, CAP_Q)) as f32 / 64.0;
        }
        extra
    }
}

/// The opt-in congestion mode's state: the chosen alpha and the latest
/// density snapshot, rebuilt when the simulation tick moves on. Held by
/// the simulation; the configuration serializes with the world (the
/// snapshot fields below are skipped and rebuilt), so a save/load
/// restores the mode instead of silently dropping it. The
/// configuration also folds into the world hash through
/// [`IronMarshalConfig::fingerprint`]; absent (the default) folds
/// nothing and stays upstream bit for bit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CongestionState {
    alpha_quarters: u8,
    /// M4b yield order: `Some(beta_quarters)` is on (beta 0 keeps
    /// only the keep-right preference), `None` is off.
    yield_beta_quarters: Option<u8>,
    clear_beta_quarters: Option<u8>,
    /// M4c interface commitment flip period in ticks; `Some(0)`
    /// never flips, `None` is off.
    interface_period: Option<u64>,
    interface_gate: u8,
    interface_lane_q: Option<i32>,
    interface_budget: u64,
    interface_hold: bool,
    interface_hold_trip: i32,
    interface_hold_move_only: bool,
    interface_hold_density: u8,
    interface_offset: u64,
    /// M4e faction awareness (opt-in sub-switch): pricing fields
    /// are built per house from allied units only, so a column
    /// is never priced around an enemy it was ordered to attack
    /// (strategic rerouting), and enemy contact releases the
    /// batch hold. Off is the M3/M4b/M4d global field.
    faction: bool,
    /// M4g adaptive grading (opt-in, `--adaptive`).
    adaptive: bool,
    #[serde(skip)]
    built_tick: Option<u64>,
    #[serde(skip)]
    field: Option<CongestionField>,
    #[serde(skip)]
    house_fields: Vec<(u32, CongestionField)>,
}

impl CongestionState {
    pub fn new(alpha_quarters: u8) -> Self {
        Self {
            alpha_quarters,
            yield_beta_quarters: None,
            clear_beta_quarters: None,
            interface_period: None,
            interface_gate: 0,
            interface_lane_q: None,
            interface_budget: 1,
            interface_hold: false,
            interface_hold_trip: 0,
            interface_hold_move_only: false,
            interface_hold_density: 0,
            interface_offset: 0,
            faction: false,
            adaptive: false,
            built_tick: None,
            field: None,
            house_fields: Vec::new(),
        }
    }

    pub fn alpha_quarters(&self) -> u8 {
        self.alpha_quarters
    }

    pub fn set_alpha_quarters(&mut self, alpha_quarters: u8) {
        self.alpha_quarters = alpha_quarters;
        self.built_tick = None;
    }

    pub fn set_yield_beta_quarters(&mut self, beta_quarters: Option<u8>) {
        self.yield_beta_quarters = beta_quarters;
        self.built_tick = None;
    }

    pub fn yield_on(&self) -> bool {
        self.yield_beta_quarters.is_some()
    }

    pub fn set_interface_period(&mut self, period: Option<u64>, gate: u8) {
        self.interface_period = period;
        self.interface_gate = gate;
        self.built_tick = None;
    }

    pub fn set_interface_lane(&mut self, lane_q: Option<i32>) {
        self.interface_lane_q = lane_q;
        self.built_tick = None;
    }

    pub fn set_interface_budget(&mut self, budget: u64) {
        self.interface_budget = budget.max(1);
        self.built_tick = None;
    }

    pub fn set_interface_hold(&mut self, hold: bool) {
        self.interface_hold = hold;
        self.built_tick = None;
    }

    pub fn set_interface_hold_trip(&mut self, trip: i32) {
        self.interface_hold_trip = trip;
        self.built_tick = None;
    }

    pub fn set_interface_hold_move_only(&mut self, move_only: bool) {
        self.interface_hold_move_only = move_only;
        self.built_tick = None;
    }

    pub fn set_interface_hold_density(&mut self, density: u8) {
        self.interface_hold_density = density;
        self.built_tick = None;
    }

    pub fn set_interface_offset(&mut self, offset: u64) {
        self.interface_offset = offset;
        self.built_tick = None;
    }

    pub fn set_faction(&mut self, faction: bool) {
        self.faction = faction;
        self.built_tick = None;
    }

    pub fn faction_on(&self) -> bool {
        self.faction
    }

    pub fn set_adaptive(&mut self, adaptive: bool) {
        self.adaptive = adaptive;
        self.built_tick = None;
    }

    pub fn adaptive_on(&self) -> bool {
        self.adaptive
    }

    pub fn set_clear_beta_quarters(&mut self, beta_quarters: Option<u8>) {
        self.clear_beta_quarters = beta_quarters;
        self.built_tick = None;
    }

    /// Whether either opt-in pricing mode is on.
    pub fn any_on(&self) -> bool {
        self.alpha_quarters > 0
            || self.yield_beta_quarters.is_some()
            || self.clear_beta_quarters.is_some()
            || self.interface_period.is_some()
            || self.interface_lane_q.is_some()
            || self.interface_budget > 1
            || self.adaptive
    }

    /// The current snapshot, if one has been built.
    pub fn field(&self) -> Option<&CongestionField> {
        self.field.as_ref()
    }

    pub fn field_mut(&mut self) -> Option<&mut CongestionField> {
        self.field.as_mut()
    }

    /// The pricing field for one house: its allied-only view
    /// when faction awareness is on and a field was built for
    /// it, else the global field.
    pub fn field_for(&self, house: u32) -> Option<&CongestionField> {
        if self.faction
            && let Some((_, field)) = self.house_fields.iter().find(|(h, _)| *h == house)
        {
            return Some(field);
        }
        self.field.as_ref()
    }

    /// Every built field (global plus per-house), for stamping
    /// shared overlays like the M4.2 exit-clear flow.
    pub fn all_fields_mut(&mut self) -> impl Iterator<Item = &mut CongestionField> {
        self.field
            .iter_mut()
            .chain(self.house_fields.iter_mut().map(|(_, field)| field))
    }

    /// Whether the snapshot is missing or from an earlier tick.
    pub fn stale(&self, tick: u64) -> bool {
        self.built_tick != Some(tick)
    }

    /// Replace the snapshot with one stamped from `units` at `tick`:
    /// each unit's cell, and its eight-way travel heading when it has
    /// a destination (for the M4b flow field).
    pub fn rebuild(
        &mut self,
        tick: u64,
        width: u16,
        height: u16,
        units: impl Iterator<Item = ((u16, u16), Option<(i8, i8)>, u32)>,
        allied: &dyn Fn(u32, u32) -> bool,
        hold_exempt: &dyn Fn(u32) -> bool,
    ) {
        let units: Vec<((u16, u16), Option<(i8, i8)>, u32)> = units.collect();
        let make_field = |state: &Self| {
            let mut field = CongestionField::new(width, height, state.alpha_quarters);
            if let Some(beta_quarters) = state.yield_beta_quarters {
                field.set_yield(beta_quarters);
            }
            if let Some(beta_quarters) = state.clear_beta_quarters {
                field.set_clear_beta(beta_quarters);
            }
            field.set_interface_budget(state.interface_budget);
            field.set_interface_hold(state.interface_hold);
            field.set_interface_hold_trip(state.interface_hold_trip);
            field.set_interface_hold_move_only(state.interface_hold_move_only);
            field.set_interface_hold_density(state.interface_hold_density);
            field.set_faction(state.faction);
            field.set_adaptive(state.adaptive);
            if let Some(lane_q) = state.interface_lane_q {
                field.set_interface_lane(lane_q);
            }
            if let Some(period) = state.interface_period {
                let phase = period > 0 && ((tick + state.interface_offset) / period) % 2 == 1;
                field.set_interface(phase, state.interface_gate);
                if period > 0 {
                    field.interface_phase_frac =
                        (((tick + state.interface_offset) % period) * 1000 / period) as u16;
                }
            }
            field
        };
        let stamp_into = |field: &mut CongestionField,
                          units: &[((u16, u16), Option<(i8, i8)>, u32)]| {
            for &(cell, heading, _) in units {
                field.stamp(cell);
                if (field.yield_on() || field.interface_on())
                    && let Some(heading) = heading
                {
                    field.stamp_flow(cell, heading);
                }
            }
        };
        let mut field = make_field(self);
        field.unit_count = units.len() as u32;
        stamp_into(&mut field, &units);
        self.field = Some(field);
        self.house_fields.clear();
        if self.faction {
            let mut houses: Vec<u32> = units.iter().map(|&(_, _, house)| house).collect();
            houses.sort_unstable();
            houses.dedup();
            for house in houses {
                let mut view = make_field(self);
                view.set_interface_hold_exempt(hold_exempt(house));
                view.unit_count = units.len() as u32;
                for &(cell, heading, other) in &units {
                    if allied(house, other) {
                        view.stamp(cell);
                        if (view.yield_on() || view.interface_on())
                            && let Some(heading) = heading
                        {
                            view.stamp_flow(cell, heading);
                        }
                    } else {
                        view.stamp_contact(cell);
                    }
                }
                self.house_fields.push((house, view));
            }
        }
        self.built_tick = Some(tick);
    }
}

/// IronMarshal compatibility identity: the complete opt-in mechanism
/// configuration of one simulation, in canonical form.
///
/// Every mechanism is opt-in and off by default; the default
/// configuration is upstream behaviour and its fingerprint is 0, so
/// an all-off simulation keeps the upstream identity everywhere
/// (LAN handshake, save header, replay header, world hash). Any
/// mechanism on, or any parameter changed, gives a different
/// fingerprint, so two peers (or a replay, or a save) with different
/// simulation rules are refused at admission instead of desyncing
/// mid-match. Parameters are integers throughout (alpha/beta in
/// quarter units), so the canonical form and fingerprint are stable
/// across platforms and thread counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IronMarshalConfig {
    /// M3 congestion pricing alpha x 4; 0 is off.
    pub congestion_alpha_quarters: u8,
    /// M4b yield beta x 4; `None` is off.
    pub yield_beta_quarters: Option<u8>,
    /// M4.2 exit-clear pricing beta x 4; `None` is off.
    pub clear_beta_quarters: Option<u8>,
    /// M4c interface commitment flip period; `None` is off.
    pub interface_period: Option<u64>,
    pub interface_gate: u8,
    pub interface_lane_q: Option<i32>,
    /// M4c search-budget multiplier; 1 is upstream.
    pub interface_budget: u64,
    pub interface_hold: bool,
    pub interface_hold_trip: i32,
    pub interface_hold_move_only: bool,
    pub interface_hold_density: u8,
    pub interface_offset: u64,
    /// M4e faction awareness on the pricing fields.
    pub pricing_faction: bool,
    /// M4g adaptive grading on the pricing/hold side.
    pub pricing_adaptive: bool,
    /// M4 bridge direction lock batch limit; `None` is off.
    pub bridge_lock_t_max: Option<u64>,
    pub bridge_hold_fire: bool,
    pub bridge_setback: i32,
    pub bridge_clear: i32,
    pub bridge_meter: u32,
    pub bridge_disperse: bool,
    /// M4e faction awareness on the bridge lock (contested).
    pub bridge_faction: bool,
    pub bridge_convoy: bool,
    pub bridge_priority: bool,
    /// M4g adaptive grading on the bridge side.
    pub bridge_adaptive: bool,
}

impl Default for IronMarshalConfig {
    fn default() -> Self {
        Self {
            congestion_alpha_quarters: 0,
            yield_beta_quarters: None,
            clear_beta_quarters: None,
            interface_period: None,
            interface_gate: 0,
            interface_lane_q: None,
            interface_budget: 1,
            interface_hold: false,
            interface_hold_trip: 0,
            interface_hold_move_only: false,
            interface_hold_density: 0,
            interface_offset: 0,
            pricing_faction: false,
            pricing_adaptive: false,
            bridge_lock_t_max: None,
            bridge_hold_fire: false,
            bridge_setback: 0,
            bridge_clear: 0,
            bridge_meter: 0,
            bridge_disperse: false,
            bridge_faction: false,
            bridge_convoy: false,
            bridge_priority: false,
            bridge_adaptive: false,
        }
    }
}

impl IronMarshalConfig {
    /// The validated in-game preset: sim-bench `--adaptive --faction`
    /// (yield 0.5, scoped interface hold, bridge lock with hold-fire,
    /// setback, exit clear, disperse, convoy and priority, adaptive
    /// grading, and faction-aware pricing). The in-game IronMarshal
    /// Pathfinding switch plays exactly this; internal parameters are
    /// not exposed to players.
    pub fn adaptive_faction_preset() -> Self {
        Self {
            yield_beta_quarters: Some(2),
            clear_beta_quarters: Some(8),
            interface_period: Some(900),
            interface_hold: true,
            interface_hold_trip: 48,
            interface_hold_density: 26,
            pricing_faction: true,
            pricing_adaptive: true,
            bridge_lock_t_max: Some(1200),
            bridge_hold_fire: true,
            bridge_setback: 4,
            bridge_clear: 6,
            bridge_disperse: true,
            bridge_faction: true,
            bridge_convoy: true,
            bridge_priority: true,
            bridge_adaptive: true,
            ..Self::default()
        }
    }

    /// The fingerprint the in-game switch contributes: the preset's
    /// while on, 0 (upstream identity) while off.
    pub fn fingerprint_for_switch(on: bool) -> u64 {
        if on {
            Self::adaptive_faction_preset().fingerprint()
        } else {
            0
        }
    }

    /// Whether every mechanism is off: upstream behaviour, upstream
    /// identity.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Canonical serialization: fixed field order, integer values,
    /// `ironmarshal-sim-v5` version prefix (v2: convoy owner-order
    /// cancellation, 2026-12-26; v3: active human player's house
    /// exempt from the interface batch hold, 2026-12-28; v4: every
    /// active house exempt from the interface batch hold and the
    /// human player's house exempt from convoy yielding, 2027-01-01;
    /// v5: code-2 re-path queue stabilization limited to active human
    /// houses so computer pathing keeps the native re-plan).
    /// A semantics change to any mechanism bumps the version, never reuses it.
    pub fn canonical(&self) -> String {
        fn opt<T: std::fmt::Display>(value: Option<T>) -> String {
            value.map_or_else(|| "-".to_owned(), |value| value.to_string())
        }
        format!(
            "ironmarshal-sim-v5;alpha={};yield={};clear_beta={};period={};gate={};lane={};budget={};hold={};hold_trip={};hold_move_only={};hold_density={};offset={};pricing_faction={};pricing_adaptive={};t_max={};hold_fire={};setback={};clear={};meter={};disperse={};bridge_faction={};convoy={};priority={};bridge_adaptive={}",
            self.congestion_alpha_quarters,
            opt(self.yield_beta_quarters),
            opt(self.clear_beta_quarters),
            opt(self.interface_period),
            self.interface_gate,
            opt(self.interface_lane_q),
            self.interface_budget,
            u8::from(self.interface_hold),
            self.interface_hold_trip,
            u8::from(self.interface_hold_move_only),
            self.interface_hold_density,
            self.interface_offset,
            u8::from(self.pricing_faction),
            u8::from(self.pricing_adaptive),
            opt(self.bridge_lock_t_max),
            u8::from(self.bridge_hold_fire),
            self.bridge_setback,
            self.bridge_clear,
            self.bridge_meter,
            u8::from(self.bridge_disperse),
            u8::from(self.bridge_faction),
            u8::from(self.bridge_convoy),
            u8::from(self.bridge_priority),
            u8::from(self.bridge_adaptive),
        )
    }

    /// Compatibility fingerprint: 0 for the default (upstream)
    /// configuration, otherwise FNV-1a 64 over the canonical form,
    /// forced nonzero so 0 always means upstream.
    pub fn fingerprint(&self) -> u64 {
        if self.is_default() {
            return 0;
        }
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.canonical().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash | 1
    }
}

impl CongestionState {
    /// This state's half of the compatibility identity.
    pub fn ironmarshal_config(&self) -> IronMarshalConfig {
        IronMarshalConfig {
            congestion_alpha_quarters: self.alpha_quarters,
            yield_beta_quarters: self.yield_beta_quarters,
            clear_beta_quarters: self.clear_beta_quarters,
            interface_period: self.interface_period,
            interface_gate: self.interface_gate,
            interface_lane_q: self.interface_lane_q,
            interface_budget: self.interface_budget,
            interface_hold: self.interface_hold,
            interface_hold_trip: self.interface_hold_trip,
            interface_hold_move_only: self.interface_hold_move_only,
            interface_hold_density: self.interface_hold_density,
            interface_offset: self.interface_offset,
            pricing_faction: self.faction,
            pricing_adaptive: self.adaptive,
            ..IronMarshalConfig::default()
        }
    }

    /// Rebuild a state from a recorded configuration (replay
    /// startup); the snapshot rebuilds on the next tick.
    pub fn from_ironmarshal_config(config: &IronMarshalConfig) -> Self {
        Self {
            alpha_quarters: config.congestion_alpha_quarters,
            yield_beta_quarters: config.yield_beta_quarters,
            clear_beta_quarters: config.clear_beta_quarters,
            interface_period: config.interface_period,
            interface_gate: config.interface_gate,
            interface_lane_q: config.interface_lane_q,
            interface_budget: config.interface_budget.max(1),
            interface_hold: config.interface_hold,
            interface_hold_trip: config.interface_hold_trip,
            interface_hold_move_only: config.interface_hold_move_only,
            interface_hold_density: config.interface_hold_density,
            interface_offset: config.interface_offset,
            faction: config.pricing_faction,
            adaptive: config.pricing_adaptive,
            built_tick: None,
            field: None,
            house_fields: Vec::new(),
        }
    }
}

/// One bridge segment's read-only view for the diagnostic overlay:
/// the state the bottleneck overlay draws, never sim state to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeSegmentView {
    /// Segment bounds: (x0, y0, x1, y1), inclusive.
    pub bounds: (u16, u16, u16, u16),
    /// True when the segment's long axis is x.
    pub axis_x: bool,
    /// Locked travel direction along the axis: +1, -1, or 0 idle.
    pub direction: i8,
    /// The gate is closed to new entrants while the segment drains.
    pub draining: bool,
    /// Enemy houses in the segment zone: the lock suspends for all.
    pub contested: bool,
    /// Short deck with nearby bypasses: the lock suspends.
    pub suspended: bool,
    /// The only traffic is infantry: the lock stays inactive.
    pub infantry_only: bool,
    /// Units on the segment, by travel sign (`[+1, -1]`).
    pub holders: [u32; 2],
    /// Units waiting on each side, by travel sign (`[+1, -1]`).
    pub waiters: [u32; 2],
    /// Graded exit-corridor clear depth in cells.
    pub clear: i32,
    /// Waiting rectangle depth in cells.
    pub setback: i32,
}

/// IronMarshal M4 bottleneck direction lock (opt-in; see
/// `docs/ironmarshal/BENCH.md`): one direction lock per bridge segment
/// (a connected component of bridge-walkable cells). Upstream derives
/// bridge lanes afresh in every search and no reservation survives a
/// search, so two columns meeting on a narrow deck interlock and the
/// queues behind them freeze. The lock is cross-frame simulation
/// state: it is serialized and hashed (unlike the congestion pricing
/// snapshot), because a load that dropped it would leave opposing
/// units on a deck with no right-of-way. Absent (`None` on the
/// simulation) is the upstream behaviour, bit for bit.
///
/// Enforcement is admission, not pricing: entering a segment against
/// the locked direction classifies as code 2, the friendly-queue
/// class, so searches price the wait and movement queues at the
/// entrance instead of entering. Units already on the segment are
/// never gated; they clear it. Holder counts are recomputed from
/// live occupancy every tick, so a death, a re-order or a push off
/// the deck cannot leak a holder and lock the map.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BridgeLockState {
    /// Longest one direction may keep admitting new units while the
    /// other side waits before the gate closes to drain and flip.
    t_max: u64,
    /// IronMarshal M4.1: units in a bridge hold-fire zone (see
    /// `in_hold_fire_zone`) do not passively acquire targets and
    /// Move-order units there drop held targets, so the waiting
    /// and crossing columns do not trade fire. Explicit attack
    /// orders are a different mission and are untouched.
    #[serde(default)]
    hold_fire: bool,
    /// IronMarshal M4.1: cells of setback before a locked entrance.
    /// A unit bound against the lock may not enter the rectangle
    /// this many cells deep on its entry side, laterally spanning
    /// the segment widened by 4 cells each side, so the queue
    /// waits out of the
    /// crossing column's immediate reach and clear of its exit
    /// instead of packing the entrance. 0 disables it.
    #[serde(default)]
    setback: i32,
    /// IronMarshal M4.2: exit-corridor clear depth in cells.
    /// The locked direction's flow is stamped into the corridor
    /// this many cells past the segment exit (see
    /// `stamp_clear_flow`), pricing the waiting column out of
    /// the exit, and the waiting urgency cap covers the whole
    /// held queue. 0 disables.
    #[serde(default)]
    clear: i32,
    /// IronMarshal M4.3: batch metering cap. At most this many
    /// same-direction units may be on a segment at once; further
    /// entrants wait at the entrance (code 2) even though the
    /// direction is theirs. A deck packed to 15-17 of 24 cells
    /// (Potomac) drains slowly and the exit queue backs onto it;
    /// metering keeps the deck flowing and shortens each drain.
    /// 0 disables.
    #[serde(default)]
    meter: u32,
    /// IronMarshal M4.3: destination dispersal. Idle units parked
    /// in a locked segment's exit corridor are given a lateral
    /// destination beside the corridor, so arrivals at a centre
    /// just past the exit do not plug it for the next batch.
    #[serde(default)]
    disperse: bool,
    /// IronMarshal M4e faction awareness: a segment with enemy
    /// houses in its zone is contested -- the direction lock,
    /// setback, waiting-urgency cap and hold-fire all suspend
    /// for everyone, symmetrically. The lock is a global
    /// simulation mechanism, not one side's tool: an enemy
    /// column must not claim a direction and freeze ours at
    /// the entrance under fire, and a ceasefire must not cover
    /// a fight. Allied (or same-house) columns keep the full
    /// M4 behaviour. Off is M4 as measured.
    #[serde(default)]
    faction: bool,
    /// IronMarshal M4f convoy commitment: friendly units waiting
    /// against the lock inside the exit corridor actively move
    /// laterally clear of it (their original destination is kept
    /// here and restored when the direction flips), so the
    /// crossing convoy has an exit to drain into. Allied queue
    /// cells classify as the cheap friendly-queue class, so
    /// searches route straight through the queue and nobody
    /// shuffles aside the way an enemy queue (expensive class)
    /// forces searches to detour: allied narrow-bridge crossing
    /// measured 0/100 arrivals with every pricing/lock variant.
    /// Only with faction awareness on and the segment
    /// uncontested -- never queue for an enemy.
    #[serde(default)]
    convoy: bool,
    /// IronMarshal M4f priority: claim arbitration and ageing
    /// weight by unit priority (harvester > attack missions >
    /// move). Ties break by stable id. Priority never exempts
    /// a waiter from clearing the exit corridor.
    #[serde(default)]
    priority: bool,
    /// IronMarshal M4g adaptive grading (opt-in, `--adaptive`):
    /// per-segment parameters graded by bridge geometry (deck
    /// length/width, nearby bypass segments, exit space) and
    /// queue size instead of one Potomac-tuned set. Short
    /// decks with nearby bypasses suspend the lock entirely
    /// (Deadman: locking one of eight short bridges measured
    /// worse than off); clear/setback depths and the convoy
    /// exit face scale with deck length and exit space.
    #[serde(default)]
    adaptive: bool,
    /// Units currently displaced by convoy yielding, with the
    /// destination to restore. Simulation state like the lock
    /// itself: a load must not strand a unit beside a bridge
    /// with its order forgotten.
    #[serde(default)]
    yielded: Vec<YieldedUnit>,
    segments: Vec<BridgeSegment>,
    /// Geometry fingerprint of the path grid the segments were built
    /// from; a bridge built, destroyed or repaired rebuilds them.
    built_for: Option<(u16, u16, u64)>,
    /// Identity of the path grid allocation the segments were built
    /// from; the geometry fingerprint is only recomputed when the
    /// grid is replaced (bridge built/destroyed/repaired).
    #[serde(skip)]
    built_grid: usize,
    /// Direction flips so far, for bench diagnostics.
    flips: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct YieldedUnit {
    stable_id: u64,
    /// Destination the unit was bound for before yielding.
    original_dest: (u16, u16),
    /// Lateral parking cell it was sent to.
    yield_target: (u16, u16),
    /// Travel sign it was waiting to make across the segment.
    sign: i8,
    /// Segment bounds key, matching `BridgeSegment::bounds`.
    segment_bounds: (u16, u16, u16, u16),
    /// Traffic priority at yield time, for ageing weight.
    #[serde(default)]
    priority: u8,
    /// Tick the yield destination was last (re)issued, for
    /// the re-yield ratchet in `convoy_moves`.
    #[serde(default)]
    issued_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct BridgeSegment {
    /// Segment cells, sorted; binary-searched by the entry gate.
    cells: Vec<(u16, u16)>,
    /// Deck and ground level per cell, parallel to `cells`, so the
    /// gate can tell deck traffic from traffic passing underneath.
    levels: Vec<(u8, u8)>,
    bounds: (u16, u16, u16, u16),
    /// True when the segment's long axis is x.
    axis_x: bool,
    /// Locked travel direction along the axis: +1, -1, or 0 idle.
    direction: i8,
    /// Gate closed to new entrants while the segment drains for a
    /// flip (or while both directions are already inside).
    draining: bool,
    /// Tick draining began, for the abort timeout.
    drain_since: u64,
    /// Tick the current direction started admitting.
    since_tick: u64,
    /// Units on the segment at the last refresh, by travel sign.
    holders: [u32; 2],
    /// Approaching units waiting on each side at the last refresh.
    waiters: [u32; 2],
    /// When each side's current wait began, for ageing.
    wait_since: [Option<u64>; 2],
    /// M4e: enemy houses present in the segment zone at the
    /// last refresh; the lock suspends while contested.
    #[serde(default)]
    contested: bool,
    /// M4g geometry grade, recomputed on rebuild: other
    /// segments whose centre is within 64 cells (bypass
    /// routes a queue could divert to).
    #[serde(default)]
    bypass_near: u32,
    /// M4g geometry grade: walkable ground cells in the
    /// smaller exit rectangle (18 deep, lateral span +-8),
    /// the space a waiting queue has to stand in.
    #[serde(default)]
    exit_space_min: u32,
    /// M4g: short deck with nearby bypasses; the lock
    /// suspends like a contested segment and traffic
    /// diverts instead of queueing for one bridge.
    #[serde(default)]
    suspended: bool,
    /// M4h: tick the current drain episode began, across
    /// abort/re-fire cycles. The M4.2 abort keeps ageing and
    /// re-fires draining next tick, resetting `drain_since`
    /// every timeout, so a drain blocked by arrived units
    /// parked in the exit corridor (amazon allied: holders
    /// [0,4], yielded 54, frozen from tick 1000) never
    /// completes and the yielded column never restores.
    /// Cumulative age lets the lock force the flip.
    #[serde(default)]
    drain_age_since: Option<u64>,
    /// M4h: last tick each travel sign had holders or
    /// waiters at this segment, for empty-segment direction
    /// hysteresis (a long deck re-arbitrating in every
    /// platoon gap flips hundreds of times: Hills allied
    /// flips 402).
    #[serde(default)]
    last_presence: [u64; 2],
    /// M4h diagnostic: flips attributed to this segment and
    /// ticks spent contested, for bench summary only.
    #[serde(default)]
    seg_flips: u64,
    #[serde(default)]
    contested_ticks: u64,
    /// M4g unit-type grade, recomputed each refresh: the
    /// only traffic at this segment is infantry, which
    /// shares sub-cell positions and shuffles through
    /// without a direction lock (Potomac allied E1:
    /// lock 14 arrived vs 21 off). Inactive like
    /// `suspended` while it holds; a vehicle approaching
    /// reactivates the lock.
    #[serde(default)]
    infantry_only: bool,
}

/// How far from a segment an approaching unit counts for claiming
/// its direction. The claim must happen before either column reaches
/// the deck, or both enter in the same tick and interlock inside.
const BRIDGE_LOCK_APPROACH: i32 = 10;
/// Opposite waiters needed, with `t_max`, to force a drain-and-flip.
const BRIDGE_LOCK_Q_MIN: u32 = 5;
/// Longest opposite wait before a drain-and-flip is forced anyway.
const BRIDGE_LOCK_W_MAX: u64 = 900;

impl BridgeLockState {
    pub fn new(t_max: u64) -> Self {
        Self {
            t_max,
            hold_fire: false,
            setback: 0,
            clear: 0,
            meter: 0,
            disperse: false,
            faction: false,
            convoy: false,
            priority: false,
            adaptive: false,
            yielded: Vec::new(),
            segments: Vec::new(),
            built_for: None,
            built_grid: 0,
            flips: 0,
        }
    }

    pub fn hold_fire_on(&self) -> bool {
        self.hold_fire
    }

    pub fn set_hold_fire(&mut self, hold_fire: bool) {
        self.hold_fire = hold_fire;
    }

    pub fn set_setback(&mut self, setback: i32) {
        self.setback = setback.max(0);
    }

    pub fn set_clear(&mut self, clear: i32) {
        self.clear = clear.max(0);
    }

    pub fn set_meter(&mut self, meter: u32) {
        self.meter = meter;
    }

    pub fn set_disperse(&mut self, disperse: bool) {
        self.disperse = disperse;
    }

    pub fn disperse_on(&self) -> bool {
        self.disperse
    }

    pub fn set_faction(&mut self, faction: bool) {
        self.faction = faction;
    }

    pub fn faction_on(&self) -> bool {
        self.faction
    }

    pub fn set_convoy(&mut self, convoy: bool) {
        self.convoy = convoy;
    }

    pub fn convoy_on(&self) -> bool {
        self.convoy
    }

    pub fn set_priority(&mut self, priority: bool) {
        self.priority = priority;
    }

    pub fn priority_on(&self) -> bool {
        self.priority
    }

    pub fn set_adaptive(&mut self, adaptive: bool) {
        self.adaptive = adaptive;
    }

    pub fn adaptive_on(&self) -> bool {
        self.adaptive
    }

    /// This state's half of the compatibility identity.
    pub fn ironmarshal_config(&self) -> IronMarshalConfig {
        IronMarshalConfig {
            bridge_lock_t_max: Some(self.t_max),
            bridge_hold_fire: self.hold_fire,
            bridge_setback: self.setback,
            bridge_clear: self.clear,
            bridge_meter: self.meter,
            bridge_disperse: self.disperse,
            bridge_faction: self.faction,
            bridge_convoy: self.convoy,
            bridge_priority: self.priority,
            bridge_adaptive: self.adaptive,
            ..IronMarshalConfig::default()
        }
    }

    /// Rebuild a lock from a recorded configuration (replay
    /// startup, frame zero: no segments or yielded units yet).
    pub fn from_ironmarshal_config(config: &IronMarshalConfig) -> Option<Self> {
        let mut lock = Self::new(config.bridge_lock_t_max?);
        lock.hold_fire = config.bridge_hold_fire;
        lock.setback = config.bridge_setback;
        lock.clear = config.bridge_clear;
        lock.meter = config.bridge_meter;
        lock.disperse = config.bridge_disperse;
        lock.faction = config.bridge_faction;
        lock.convoy = config.bridge_convoy;
        lock.priority = config.bridge_priority;
        lock.adaptive = config.bridge_adaptive;
        Some(lock)
    }

    /// M4g graded clear depth for one segment. Non-adaptive
    /// is the configured depth. Adaptive: many nearby
    /// bypasses price nothing (the queue should divert, not
    /// be priced out of an exit it can route around --
    /// Carville clear measured 45 -> 12); a long deck needs
    /// the full depth to keep its exit draining (Hills
    /// convoy+clear 17 -> 70); a long deck with a bypass
    /// nearby and a medium deck take half; a short single
    /// deck keeps the full depth (Potomac). A cramped exit
    /// (little walkable ground past the deck) caps at half:
    /// pricing a queue out of a corridor with nowhere to
    /// stand just churns it.
    fn clear_for(&self, segment: &BridgeSegment) -> i32 {
        if !self.adaptive {
            return self.clear;
        }
        if segment.suspended {
            return 0;
        }
        let length = segment.length();
        let mut clear = if segment.bypass_near >= 5 {
            0
        } else if length >= 20 {
            self.clear
        } else if length >= 7 {
            (self.clear + 1) / 2
        } else {
            self.clear
        };
        if segment.exit_space_min < 120 {
            clear = clear.min((self.clear + 1) / 2);
        }
        clear
    }

    /// M4i graded ageing: batch length scales with deck
    /// length. A fixed t_max/W_MAX cycle (1200/900) on a
    /// short deck lets one batch fill the far exit corridor
    /// with arrived units and strand its tail on the deck
    /// for the rest of the cycle (amazon allied frozen
    /// 2200..3600, house1 11/50); shorter batches alternate
    /// before either exit plugs. Long decks keep long
    /// batches: their drain cost is the cycle overhead.
    /// Only with a few parallel segments (bypass 2..=4):
    /// a lone deck (Potomac bypass 0, 74 -> 71) and a
    /// many-bridge map (Carville bypass 8, 43 -> 39)
    /// both measured worse with short batches -- the
    /// first has no second route to absorb the alternation,
    /// the second should divert instead of alternating.
    fn ageing_for(adaptive: bool, t_max: u64, segment: &BridgeSegment) -> (u64, u64) {
        if !adaptive || !(2..=4).contains(&segment.bypass_near) {
            return (t_max, BRIDGE_LOCK_W_MAX);
        }
        let length = u64::try_from(segment.length().max(0)).unwrap_or(0);
        (
            t_max.min((length * 50).clamp(300, 1200)),
            (length * 25).clamp(200, BRIDGE_LOCK_W_MAX),
        )
    }

    /// M4g graded setback for one segment. A long deck's
    /// queue already waits far from the far exit, so a deep
    /// setback only freezes it (BayOPigs setback 4 measured
    /// 99 -> 38, setback 2 with clear 3 kept 98); a medium
    /// deck with bypasses keeps the deep setback that keeps
    /// its queue out of the exit face (Carville 45); a short
    /// single deck keeps it too (Potomac full combo 74).
    fn setback_for(&self, segment: &BridgeSegment) -> i32 {
        if !self.adaptive {
            return self.setback;
        }
        if segment.suspended {
            return 0;
        }
        let length = segment.length();
        let mut setback = if length >= 14 {
            2.min(self.setback)
        } else if segment.bypass_near >= 5 {
            self.setback
        } else if length >= 7 {
            2.min(self.setback)
        } else {
            self.setback
        };
        if segment.exit_space_min < 120 {
            setback = setback.min(2);
        }
        setback
    }

    /// Owner-order cancellation (2026-12-26 semantics
    /// decision): a new order for a yielded unit, arriving
    /// through the command receiver
    /// (`apply_command_with_overlays` -- player, house
    /// commander and Wasm module orders; mechanism orders
    /// bypass it via `set_unit_destination`), cancels the
    /// yield and exits the convoy commitment. The unit keeps
    /// the owner's new order; the ratchet and the flip
    /// restore no longer touch it. No epoch state is needed:
    /// cancellation is synchronous in the same call that
    /// applies the owner order, so there is no window where
    /// a stale yield can override it, and no new serialized
    /// field (the yielded list already saves and hashes).
    /// Returns whether a yield was cancelled.
    pub fn cancel_yield_for_owner_order(&mut self, stable_id: u64) -> bool {
        let before = self.yielded.len();
        self.yielded
            .retain(|yielded| yielded.stable_id != stable_id);
        self.yielded.len() != before
    }

    /// M4f convoy yielding, planning half: given every live
    /// mobile ground unit (cell, destination, stable id, house,
    /// priority), return destination overrides `(stable_id,
    /// dest)` -- waiting friendly units inside a locked
    /// segment's exit corridor are sent laterally clear of it,
    /// and previously yielded units get their original
    /// destination back when the direction flips their way,
    /// the segment idles, or it becomes contested (combat:
    /// nobody queues for an enemy). Deterministic: units are
    /// processed in stable-id order.
    pub fn convoy_moves(
        &mut self,
        tick: u64,
        units: &[((u16, u16), Option<(u16, u16)>, u64, u32, u8, bool)],
        allied: &dyn Fn(u32, u32) -> bool,
        exempt: &dyn Fn(u32) -> bool,
    ) -> Vec<(u64, (u16, u16))> {
        if !self.convoy || !self.faction {
            return Vec::new();
        }
        let mut moves = Vec::new();
        // Restore or drop existing yields.
        let mut kept = Vec::new();
        for mut yielded in std::mem::take(&mut self.yielded) {
            let Some(&(_, dest, _, house, _, _)) =
                units.iter().find(|u| u.2 == yielded.stable_id)
            else {
                continue; // Dead or gone: nothing to restore.
            };
            // Player intent outranks convoy batching: an active human
            // house's unit gets its own destination back instead of
            // being parked laterally by the lock.
            if exempt(house) {
                moves.push((yielded.stable_id, yielded.original_dest));
                continue;
            }
            // No re-order detection here: destination
            // publishing is asynchronous through the path
            // batch, so the tick after yielding the unit still
            // reports its original destination, and a mismatch
            // test drops every yield before it can restore
            // (measured: yielded count 0, both columns stranded
            // beside an empty bridge). Owner re-orders are
            // handled at the command receiver instead
            // (`cancel_yield_for_owner_order`, called from
            // `apply_command_with_overlays`): mechanism orders
            // bypass that receiver, so a command arriving
            // through it is owner intent and cancels the yield
            // synchronously, before the next convoy pass can
            // ratchet or restore over it.
            let _ = dest;
            let segment = self
                .segments
                .iter()
                .find(|segment| segment.bounds == yielded.segment_bounds);
            let restore = match segment {
                None => true,
                Some(segment) => {
                    segment.inactive()
                        || segment.direction == 0
                        || segment.direction == yielded.sign
                }
            };
            if restore {
                moves.push((yielded.stable_id, yielded.original_dest));
            } else {
                // Re-yield ratchet: a yielded unit still inside
                // the exit corridor after a grace period gets
                // its parking destination re-issued further
                // out. One lateral order into a packed queue
                // mostly shuffles in place; repeated re-issue
                // walks the queue face aside step by step
                // (the accidental version of this, via dropped
                // yields, measured 45 arrivals; holding the
                // first order measured 11).
                let cell = units.iter().find(|u| u.2 == yielded.stable_id).map(|u| u.0);
                if tick.saturating_sub(yielded.issued_tick) >= 150
                    && let Some(cell) = cell
                    && let Some(segment) = segment
                    && !segment.contains(cell)
                {
                    let (lat_low, lat_high) = if segment.axis_x {
                        (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
                    } else {
                        (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
                    };
                    let lateral = segment.lateral_of(cell);
                    let face_half = if self.adaptive {
                        (segment.width() + 4).clamp(8, 12)
                    } else {
                        8
                    };
                    let park = if self.adaptive {
                        (segment.width() + 7).clamp(11, 15)
                    } else {
                        11
                    };
                    if (lat_low - face_half..=lat_high + face_half).contains(&lateral) {
                        let target_lateral = if lateral - lat_low <= lat_high - lateral {
                            lat_low - park
                        } else {
                            lat_high + park
                        };
                        let axis = segment.axis_of(cell);
                        let target_axis = axis + i32::from(segment.direction) * 3;
                        if target_lateral >= 0 && target_axis >= 0 {
                            let target = if segment.axis_x {
                                (target_axis as u16, target_lateral as u16)
                            } else {
                                (target_lateral as u16, target_axis as u16)
                            };
                            yielded.yield_target = target;
                            yielded.issued_tick = tick;
                            moves.push((yielded.stable_id, target));
                        }
                    }
                }
                kept.push(yielded);
            }
        }
        self.yielded = kept;
        // Displace waiting units blocking an exit corridor.
        let mut ordered: Vec<_> = units.iter().collect();
        ordered.sort_by_key(|unit| unit.2);
        for &&(cell, dest, id, house, priority, vehicle) in &ordered {
            if exempt(house) {
                continue;
            }
            let Some(dest) = dest else { continue };
            // M4g unit-type grade: infantry share sub-cell
            // positions and shuffle through an exit face
            // without displacement; convoy ownership of an
            // infantry column measured worse than off
            // (Potomac allied E1 21 -> 14). Vehicles only.
            if self.adaptive && !vehicle {
                continue;
            }
            if self.yielded.iter().any(|yielded| yielded.stable_id == id) {
                continue;
            }
            // Priority does not exempt a waiter from clearing
            // the exit: exempting harvesters measured 0/100 on
            // an all-harvester crossing (nobody yields, the
            // deck never drains). Priority buys claim order
            // and faster ageing flips, not a parked queue.
            for segment in &self.segments {
                if segment.inactive() || segment.direction == 0 || segment.contains(cell) {
                    continue;
                }
                // Travel sign across the segment; fall back to
                // cell/destination sides when the destination
                // axis falls inside the segment span (crossing
                // destinations carry spawn offsets, so some
                // waiting units are bound for a cell beside the
                // deck and travel_sign declines them).
                let sign = match segment.travel_sign(cell, dest) {
                    Some(sign) => sign,
                    None => {
                        let (low, high) = if segment.axis_x {
                            (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
                        } else {
                            (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
                        };
                        let cell_axis = segment.axis_of(cell);
                        let dest_axis = segment.axis_of(dest);
                        if cell_axis > high && dest_axis < cell_axis {
                            -1
                        } else if cell_axis < low && dest_axis > cell_axis {
                            1
                        } else {
                            continue;
                        }
                    }
                };
                if sign != -segment.direction {
                    continue;
                }
                // M4h: convoy yielding is for friendly columns.
                // A segment can be uncontested in a window where
                // only one house is counted in its zone (the
                // other column's destinations fall inside the
                // deck span, so the zone test declines them),
                // and the displacement then yielded enemy
                // waiters aside and restored them on the flip,
                // churning re-paths (Hills enemy convoy
                // requests 3,088 -> 6,331). Only yield a unit
                // allied with every house on the deck or
                // travelling the locked direction.
                let friendly = units.iter().all(|&(ucell, udest, _, uhouse, _, _)| {
                    let crossing = segment.contains(ucell)
                        || udest.is_some_and(|udest| {
                            segment.travel_sign(ucell, udest) == Some(segment.direction)
                        });
                    !crossing || allied(house, uhouse)
                });
                if !friendly {
                    continue;
                }
                let (low, high) = if segment.axis_x {
                    (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
                } else {
                    (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
                };
                let (lat_low, lat_high) = if segment.axis_x {
                    (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
                } else {
                    (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
                };
                let axis = segment.axis_of(cell);
                let past_exit = if segment.direction > 0 {
                    axis - high
                } else {
                    low - axis
                };
                let lateral = segment.lateral_of(cell);
                // The whole waiting face blocks the exit, not
                // just the corridor mouth: the crossing
                // column's destination is the waiting column's
                // ground, so every waiter within reach of the
                // exit must clear laterally or the deck cannot
                // drain (measured: corridor-only yielding
                // stranded 29 of 50 waiters in the exit face,
                // arrivals 31-36, flips stuck at 1).
                // M4g geometry grade: the exit face a waiting
                // column must clear scales with deck length
                // (a long deck drains a long column into a
                // deeper face; Hills 22-long measured 17 with
                // the Potomac 18-deep face) and the parking
                // offset with deck width. Queue-size grade: a
                // short waiting queue shuffles aside on its
                // own, so displacement only engages once the
                // opposite waiters reach a batch.
                let face_depth = if self.adaptive {
                    (segment.length() + 6).clamp(18, 30)
                } else {
                    18
                };
                let face_half = if self.adaptive {
                    (segment.width() + 4).clamp(8, 12)
                } else {
                    8
                };
                if !(1..=face_depth).contains(&past_exit)
                    || !(lat_low - face_half..=lat_high + face_half).contains(&lateral)
                {
                    continue;
                }
                let park = if self.adaptive {
                    (segment.width() + 7).clamp(11, 15)
                } else {
                    11
                };
                let target_lateral = if lateral - lat_low <= lat_high - lateral {
                    lat_low - park
                } else {
                    lat_high + park
                };
                if target_lateral < 0 {
                    continue;
                }
                // Park diagonally past the exit, clear of the
                // corridor the crossing convoy drains into.
                let target_axis = axis + i32::from(segment.direction) * 3;
                if target_axis < 0 {
                    continue;
                }
                let target = if segment.axis_x {
                    (target_axis as u16, target_lateral as u16)
                } else {
                    (target_lateral as u16, target_axis as u16)
                };
                self.yielded.push(YieldedUnit {
                    stable_id: id,
                    original_dest: dest,
                    yield_target: target,
                    sign,
                    segment_bounds: segment.bounds,
                    priority,
                    issued_tick: tick,
                });
                moves.push((id, target));
                break;
            }
        }
        moves
    }

    /// M4.3 dispersal target for an idle unit parked in a locked
    /// segment's exit corridor: the same axial position, laterally
    /// clear of the segment span. `None` outside every corridor.
    pub fn exit_dispersal_target(&self, cell: (u16, u16)) -> Option<(u16, u16)> {
        if !self.disperse {
            return None;
        }
        for segment in &self.segments {
            if segment.direction == 0 || segment.contains(cell) || segment.inactive() {
                continue;
            }
            let (low, high) = if segment.axis_x {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            } else {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            };
            let (lat_low, lat_high) = if segment.axis_x {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            } else {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            };
            let axis = segment.axis_of(cell);
            let past_exit = if segment.direction > 0 {
                (1..=10).contains(&(axis - high))
            } else {
                (1..=10).contains(&(low - axis))
            };
            let lateral = segment.lateral_of(cell);
            if !past_exit || !(lat_low..=lat_high).contains(&lateral) {
                continue;
            }
            // M4h: dispersal exists to clear the exit for the
            // next batch; with nobody waiting opposite it only
            // churns parked units into re-paths (Hills enemy
            // disperse alone requests +19%).
            if self.adaptive {
                let opposite = usize::from(segment.direction < 0);
                if segment.waiters[opposite] == 0 {
                    continue;
                }
            }
            let target_lateral = if lateral - lat_low <= lat_high - lateral {
                lat_low - 6
            } else {
                lat_high + 6
            };
            if target_lateral < 0 {
                continue;
            }
            // Park diagonally past the exit, not merely beside
            // it: a purely lateral move crosses the waiting
            // queue's face and churns it.
            let target_axis = axis + i32::from(segment.direction) * 8;
            if target_axis < 0 {
                return None;
            }
            return Some(if segment.axis_x {
                (target_axis as u16, target_lateral as u16)
            } else {
                (target_lateral as u16, target_axis as u16)
            });
        }
        None
    }

    /// Whether a unit at `cell` bound for `dest` is under M4.1
    /// hold-fire: its trip crosses a segment and it is on the
    /// segment or in its approach zone. Suppressing only the
    /// waiting side measured no change on Potomac (61/14 vs the
    /// lock's 62/14): the crossing column keeps shooting the
    /// queue. The ceasefire therefore covers both columns while
    /// they are in the bridge zone; past the segment, or bound
    /// elsewhere, passive acquisition is upstream behaviour.
    pub fn hold_fire_waiting(&self, cell: (u16, u16), dest: Option<(u16, u16)>) -> bool {
        if !self.hold_fire {
            return false;
        }
        let Some(dest) = dest else { return false };
        self.segments
            .iter()
            .any(|segment| !segment.inactive() && segment.in_hold_fire_zone(cell, dest))
    }

    /// IronMarshal M4.2 exit clear, pricing half: stamp the
    /// locked direction's flow into the exit corridor (the
    /// `clear` cells past the segment on the side the locked
    /// column exits, laterally the segment span widened by 4).
    /// The waiting column's searches then price steps against
    /// that flow -- advancing into the exit -- at the yield
    /// rate, while sidestepping beside the corridor or backing
    /// out is free, so the queue sorts itself beside the exit
    /// instead of packing it. Gating the corridor (code 2 on
    /// every non-leaving step) and actively evicting incumbents
    /// to sidestep slots both measured far worse on Potomac
    /// (arrivals 54 -> 6..32): the queue head spawns inside the
    /// corridor, a gate freezes it in the exit, and eviction
    /// destinations are occupied or unreachable through the
    /// queue itself. Pricing keeps the shuffle that lets the
    /// exiting column trickle through, and biases it aside.
    pub fn stamp_clear_flow(&self, field: &mut CongestionField) {
        if self.clear <= 0 {
            return;
        }
        for segment in &self.segments {
            if segment.direction == 0 || segment.inactive() {
                continue;
            }
            let clear = self.clear_for(segment);
            if clear <= 0 {
                continue;
            }
            let (low, high) = if segment.axis_x {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            } else {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            };
            let (lat_low, lat_high) = if segment.axis_x {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            } else {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            };
            let heading = if segment.axis_x {
                (segment.direction, 0)
            } else {
                (0, segment.direction)
            };
            for gap in 1..=clear {
                let axis = if segment.direction > 0 {
                    high + gap
                } else {
                    low - gap
                };
                if axis < 0 {
                    continue;
                }
                for lateral in (lat_low - 4)..=(lat_high + 4) {
                    if lateral < 0 {
                        continue;
                    }
                    let cell = if segment.axis_x {
                        (axis as u16, lateral as u16)
                    } else {
                        (lateral as u16, axis as u16)
                    };
                    field.stamp_flow(cell, heading);
                }
            }
            field.note_clear_segment(segment.bounds, segment.axis_x);
        }
    }

    /// IronMarshal read-only bottleneck summary for seat bots:
    /// (contested segment count, max total waiters on one segment).
    pub fn bottleneck_summary(&self) -> (i64, i64) {
        let contested = self.segments.iter().filter(|s| s.contested).count() as i64;
        let wait = self
            .segments
            .iter()
            .map(|s| i64::from(s.waiters[0] + s.waiters[1]))
            .max()
            .unwrap_or(0);
        (contested, wait)
    }

    /// One bridge segment's read-only view for the diagnostic
    /// overlay: the state the bottleneck overlay draws, with the
    /// segment's graded depths resolved.
    pub fn segment_views(&self) -> Vec<BridgeSegmentView> {
        self.segments
            .iter()
            .map(|segment| BridgeSegmentView {
                bounds: segment.bounds,
                axis_x: segment.axis_x,
                direction: segment.direction,
                draining: segment.draining,
                contested: segment.contested,
                suspended: segment.suspended,
                infantry_only: segment.infantry_only,
                holders: segment.holders,
                waiters: segment.waiters,
                clear: self.clear_for(segment),
                setback: self.setback_for(segment),
            })
            .collect()
    }

    pub fn flips(&self) -> u64 {
        self.flips
    }

    pub fn summary(&self) -> String {
        format!("yielded={} ", self.yielded.len())
            + &self
                .segments
                .iter()
                .map(|segment| {
                    format!(
                        "seg{:?} dir={} drain={} contested={} holders={:?} waiters={:?} seg_flips={} contested_ticks={} len={} wid={} bypass={} exit_space={} suspended={} clear={} setback={}",
                        segment.bounds,
                        segment.direction,
                        segment.draining,
                        segment.contested,
                        segment.holders,
                        segment.waiters,
                        segment.seg_flips,
                        segment.contested_ticks,
                        segment.length(),
                        segment.width(),
                        segment.bypass_near,
                        segment.exit_space_min,
                        segment.suspended,
                        self.clear_for(segment),
                        self.setback_for(segment)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
    }

    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }

    fn geometry_fingerprint(grid: &PathGrid) -> (u16, u16, u64) {
        let mut hash = 0u64;
        for y in 0..grid.height() {
            for x in 0..grid.width() {
                if grid.cell(x, y).is_some_and(|cell| cell.bridge_walkable) {
                    hash ^= (u64::from(x) << 16 | u64::from(y)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    hash = hash.rotate_left(7);
                }
            }
        }
        (grid.width(), grid.height(), hash)
    }

    /// (Re)build segments from the grid's bridge-walkable components,
    /// keeping each surviving segment's lock state by its first cell.
    fn rebuild_segments(&mut self, grid: &PathGrid, grid_id: usize) {
        if self.built_grid == grid_id && self.built_for.is_some() {
            return;
        }
        self.built_grid = grid_id;
        let fingerprint = Self::geometry_fingerprint(grid);
        if self.built_for == Some(fingerprint) {
            return;
        }
        self.built_for = Some(fingerprint);
        let (width, height) = (grid.width(), grid.height());
        let walkable = |x: u16, y: u16| grid.cell(x, y).is_some_and(|cell| cell.bridge_walkable);
        let mut seen = vec![false; usize::from(width) * usize::from(height)];
        let mut segments = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let index = usize::from(y) * usize::from(width) + usize::from(x);
                if seen[index] || !walkable(x, y) {
                    continue;
                }
                let mut stack = vec![(x, y)];
                seen[index] = true;
                let mut cells = Vec::new();
                while let Some((cx, cy)) = stack.pop() {
                    cells.push((cx, cy));
                    for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, ny) = (i32::from(cx) + dx, i32::from(cy) + dy);
                        if nx < 0 || ny < 0 || nx >= i32::from(width) || ny >= i32::from(height) {
                            continue;
                        }
                        let (nx, ny) = (nx as u16, ny as u16);
                        let nindex = usize::from(ny) * usize::from(width) + usize::from(nx);
                        if !seen[nindex] && walkable(nx, ny) {
                            seen[nindex] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
                cells.sort_unstable();
                let bounds = cells.iter().fold((x, y, x, y), |b, &(cx, cy)| {
                    (b.0.min(cx), b.1.min(cy), b.2.max(cx), b.3.max(cy))
                });
                let levels = cells
                    .iter()
                    .map(|&(cx, cy)| {
                        grid.cell(cx, cy)
                            .map(|cell| (cell.bridge_deck_level, cell.ground_level))
                            .unwrap_or((0, 0))
                    })
                    .collect();
                let axis_x = bounds.2 - bounds.0 >= bounds.3 - bounds.1;
                let old = self
                    .segments
                    .iter()
                    .find(|segment| segment.cells.first() == cells.first());
                segments.push(BridgeSegment {
                    cells,
                    levels,
                    bounds,
                    axis_x,
                    direction: old.map_or(0, |segment| segment.direction),
                    draining: old.is_some_and(|segment| segment.draining),
                    drain_since: old.map_or(0, |segment| segment.drain_since),
                    since_tick: old.map_or(0, |segment| segment.since_tick),
                    holders: [0, 0],
                    waiters: [0, 0],
                    wait_since: old.map_or([None, None], |segment| segment.wait_since),
                    contested: old.is_some_and(|segment| segment.contested),
                    bypass_near: 0,
                    exit_space_min: 0,
                    suspended: false,
                    infantry_only: false,
                    drain_age_since: old.and_then(|segment| segment.drain_age_since),
                    last_presence: old.map_or([0, 0], |segment| segment.last_presence),
                    seg_flips: old.map_or(0, |segment| segment.seg_flips),
                    contested_ticks: old.map_or(0, |segment| segment.contested_ticks),
                });
            }
        }
        segments.sort_by_key(|segment| segment.cells.first().copied());
        // M4g geometry grades: bypass routes nearby and the
        // standing room past each exit, from the same grid
        // the segments were built from. Deterministic in the
        // map alone; no external configuration.
        let centres: Vec<(i32, i32)> = segments
            .iter()
            .map(|segment| {
                (
                    (i32::from(segment.bounds.0) + i32::from(segment.bounds.2)) / 2,
                    (i32::from(segment.bounds.1) + i32::from(segment.bounds.3)) / 2,
                )
            })
            .collect();
        for (index, segment) in segments.iter_mut().enumerate() {
            segment.bypass_near = centres
                .iter()
                .enumerate()
                .filter(|(other, centre)| {
                    *other != index
                        && (centre.0 - centres[index].0).abs() <= 64
                        && (centre.1 - centres[index].1).abs() <= 64
                })
                .count() as u32;
            let (low, high) = if segment.axis_x {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            } else {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            };
            let (lat_low, lat_high) = if segment.axis_x {
                (i32::from(segment.bounds.1), i32::from(segment.bounds.3))
            } else {
                (i32::from(segment.bounds.0), i32::from(segment.bounds.2))
            };
            let mut exit_space_min = u32::MAX;
            for side in 0..2 {
                let mut space = 0u32;
                for gap in 1..=18 {
                    let axis = if side == 0 { low - gap } else { high + gap };
                    for lateral in (lat_low - 8)..=(lat_high + 8) {
                        if axis < 0 || lateral < 0 {
                            continue;
                        }
                        let (x, y) = if segment.axis_x {
                            (axis as u16, lateral as u16)
                        } else {
                            (lateral as u16, axis as u16)
                        };
                        if grid
                            .cell(x, y)
                            .is_some_and(|cell| cell.ground_walkable && !cell.bridge_walkable)
                        {
                            space += 1;
                        }
                    }
                }
                exit_space_min = exit_space_min.min(space);
            }
            segment.exit_space_min = exit_space_min;
            segment.suspended = self.adaptive && segment.length() <= 5 && segment.bypass_near >= 2;
        }
        self.segments = segments;
    }

    /// Advance every segment's lock from live occupancy. `units` is
    /// every live mobile ground unit: stable id, cell, and its
    /// destination cell when it has one. Called once per tick before
    /// searches and movement read the gate, so every reader in the
    /// tick sees the same lock and the result is thread-count free.
    pub fn refresh(
        &mut self,
        tick: u64,
        grid: &PathGrid,
        units: &[((u16, u16), Option<(u16, u16)>, u64, u32, u8, bool)],
        grid_id: usize,
        allied: &dyn Fn(u32, u32) -> bool,
    ) {
        self.rebuild_segments(grid, grid_id);
        for segment in &mut self.segments {
            let mut holders = [0u32; 2];
            let mut waiters = [0u32; 2];
            // M4f priority-weighted waiter count per sign, for
            // ageing: a harvester waiting counts more than a
            // tank, so its direction flips sooner.
            let mut waiter_weight = [0u32; 2];
            // Nearest approaching unit per travel sign:
            // (negated priority when M4f priority is on,
            // distance, id).
            let mut nearest: [Option<(i32, i32, u64)>; 2] = [None, None];
            // M4e: houses present in the segment zone (on deck,
            // approaching, in the hold-fire zone, or parked in
            // it without a destination -- an intercepting enemy
            // at the exit). Enemy houses together contest the
            // segment and suspend the lock for everyone.
            let mut zone_houses: Vec<u32> = Vec::new();
            if self.faction {
                for &(cell, dest, _, house, _, _) in units {
                    let in_zone = segment.contains(cell)
                        || dest.is_some_and(|dest| segment.in_hold_fire_zone(cell, dest))
                        || (dest.is_none() && segment.in_zone_bounds(cell));
                    if in_zone && !zone_houses.contains(&house) {
                        zone_houses.push(house);
                    }
                }
            }
            segment.contested = self.faction
                && zone_houses
                    .iter()
                    .enumerate()
                    .any(|(i, &a)| zone_houses[i + 1..].iter().any(|&b| !allied(a, b)));
            if self.adaptive {
                segment.infantry_only = !units.iter().any(|&(cell, dest, _, _, _, vehicle)| {
                    vehicle
                        && dest.is_some_and(|dest| {
                            segment.contains(cell)
                                || segment
                                    .travel_sign(cell, dest)
                                    .and_then(|sign| segment.approach_distance(cell, sign, true))
                                    .is_some()
                        })
                });
            }
            if segment.suspended || segment.infantry_only {
                // M4g bypass/type grade: no direction is claimed,
                // so nobody queues for this deck.
                segment.direction = 0;
                segment.draining = false;
                segment.holders = [0, 0];
                segment.waiters = [0, 0];
                segment.wait_since = [None, None];
                continue;
            }
            for &(cell, dest, id, _, priority, _) in units {
                let Some(dest) = dest else { continue };
                // M4h: a destination inside the deck span made
                // travel_sign decline a unit already on the
                // deck: uncounted as a holder, the segment
                // read empty under traffic and re-arbitrated
                // around it. Count deck units by the way they
                // are actually travelling (convoy/adaptive).
                let sign = match segment.travel_sign(cell, dest) {
                    Some(sign) => sign,
                    None if (self.adaptive || self.convoy) && segment.contains(cell) => {
                        match segment.toward_sign(cell, dest) {
                            Some(sign) => sign,
                            None => continue,
                        }
                    }
                    None => continue,
                };
                let side = usize::from(sign > 0);
                if segment.contains(cell) {
                    holders[side] += 1;
                } else if let Some(distance) = segment.approach_distance(cell, sign, self.adaptive)
                {
                    waiters[side] += 1;
                    waiter_weight[side] += if self.priority {
                        u32::from(priority) + 1
                    } else {
                        1
                    };
                    let claim = (
                        if self.priority {
                            -i32::from(priority)
                        } else {
                            0
                        },
                        distance,
                        id,
                    );
                    if nearest[side].is_none_or(|best| claim < best) {
                        nearest[side] = Some(claim);
                    }
                }
            }
            // M4f: yielded units are waiting too. Their
            // destination is the lateral parking cell, so the
            // unit loop above does not count them; without this
            // the ageing clock never starts, the direction
            // never flips, and the yielded column is stranded
            // beside the bridge (measured: flips stuck at 1,
            // opposite house arrivals 0).
            if self.convoy {
                for yielded in &self.yielded {
                    if yielded.segment_bounds == segment.bounds {
                        let side = usize::from(yielded.sign > 0);
                        waiters[side] += 1;
                        waiter_weight[side] += if self.priority {
                            u32::from(yielded.priority) + 1
                        } else {
                            1
                        };
                    }
                }
            }
            segment.holders = holders;
            segment.waiters = waiters;
            for side in 0..2 {
                if holders[side] > 0 || waiters[side] > 0 {
                    segment.last_presence[side] = tick;
                }
            }
            if segment.contested {
                segment.contested_ticks += 1;
                if self.adaptive {
                    // M4h: contested suspends the lock; freeze
                    // arbitration too instead of flip-flopping
                    // direction behind the suspension (Hills
                    // enemy flips 68 while contested, each
                    // uncontested window pulsing the gate).
                    segment.direction = 0;
                    segment.draining = false;
                    segment.drain_age_since = None;
                    continue;
                }
            }
            for side in 0..2 {
                let sign = if side == 1 { 1 } else { -1 };
                if waiters[side] > 0 && segment.direction == -sign {
                    segment.wait_since[side].get_or_insert(tick);
                } else {
                    segment.wait_since[side] = None;
                }
            }
            let inside = holders[0] + holders[1];
            if holders[0] > 0 && holders[1] > 0 {
                // Both directions already inside (claimed before the
                // lock saw them, or pushed in): admit nobody new
                // until one direction clears. M4h adaptive keeps
                // the claimed direction through the interlock
                // instead of resetting to idle: the reset made
                // every clearance a fresh claim (flips counted
                // in the hundreds on Hills) and pulsed the gate
                // for the next platoon.
                if !self.adaptive {
                    segment.direction = 0;
                }
                if !segment.draining {
                    segment.drain_since = tick;
                    segment.drain_age_since.get_or_insert(tick);
                }
                segment.draining = true;
                continue;
            }
            if inside > 0 {
                let sign = if holders[1] > 0 { 1 } else { -1 };
                if segment.direction != sign {
                    segment.direction = sign;
                    segment.since_tick = tick;
                    self.flips += 1;
                    segment.seg_flips += 1;
                }
                let opposite = usize::from(sign < 0);
                let (t_max, w_max) = Self::ageing_for(self.adaptive, self.t_max, segment);
                let starved = waiter_weight[opposite] >= BRIDGE_LOCK_Q_MIN
                    && tick.saturating_sub(segment.since_tick) >= t_max
                    || segment.wait_since[opposite]
                        .is_some_and(|since| tick.saturating_sub(since) >= w_max);
                if starved && !segment.draining {
                    segment.draining = true;
                    segment.drain_since = tick;
                    segment.drain_age_since.get_or_insert(tick);
                }
                // M4h drain force-flip: a drain blocked past a
                // length-graded cumulative limit (arrived units
                // parked in the exit corridor, tail holders
                // unable to leave) flips anyway and restores
                // the yielded column; the tail is already on
                // the deck and never gated, and the incoming
                // column passes it on a multi-cell-wide deck.
                // Without this the abort/re-fire cycle freezes
                // the segment for the rest of the match
                // (amazon allied 39/100, house1 0/50 across).
                if self.convoy
                    && segment.draining
                    && waiters[opposite] > 0
                    && segment.drain_age_since.is_some_and(|since| {
                        tick.saturating_sub(since)
                            >= 250 + u64::try_from(segment.length().max(0)).unwrap_or(0) * 25
                    })
                {
                    segment.direction = -sign;
                    segment.draining = false;
                    segment.drain_age_since = None;
                    segment.since_tick = tick;
                    self.flips += 1;
                    segment.seg_flips += 1;
                    continue;
                }
                // A drain that cannot clear (the exit is packed by
                // the waiting column) must not freeze the segment:
                // reopen the current direction and try again later.
                if segment.draining
                    && tick.saturating_sub(segment.drain_since)
                        >= if self.clear > 0 || self.convoy {
                            200
                        } else {
                            450
                        }
                {
                    segment.draining = false;
                    if self.clear > 0 || self.convoy {
                        // M4.2: a drain that cannot clear is the
                        // exit interlock itself. The M4 abort
                        // reopened the same direction and reset
                        // both clocks, so the batch kept admitting,
                        // the deck stayed packed, and the opposite
                        // column starved (flips stay at 1 on
                        // Potomac). Keep the ageing instead: the
                        // starved test re-fires on the next tick,
                        // so the gate stays effectively closed to
                        // new entrants until the deck empties and
                        // the flip can happen, with only a one-tick
                        // reopen pulse per drain timeout.
                        segment.since_tick = tick
                            .saturating_sub(Self::ageing_for(self.adaptive, self.t_max, segment).0);
                    } else {
                        segment.since_tick = tick;
                        segment.wait_since = [None, None];
                    }
                }
                continue;
            }
            // Empty segment: settle who may enter next.
            if segment.draining {
                segment.draining = false;
                segment.drain_age_since = None;
                let waiting = [waiters[0] > 0, waiters[1] > 0];
                if waiting[0] != waiting[1] {
                    segment.direction = if waiting[1] { 1 } else { -1 };
                    segment.since_tick = tick;
                    self.flips += 1;
                    segment.seg_flips += 1;
                    continue;
                }
            }
            let current = segment.direction;
            if current != 0 {
                let side = usize::from(current > 0);
                let opposite = 1 - side;
                let (t_max, w_max) = Self::ageing_for(self.adaptive, self.t_max, segment);
                let held_too_long = waiter_weight[opposite] >= BRIDGE_LOCK_Q_MIN
                    && tick.saturating_sub(segment.since_tick) >= t_max
                    || segment.wait_since[opposite]
                        .is_some_and(|since| tick.saturating_sub(since) >= w_max);
                if waiters[side] > 0 && !held_too_long {
                    continue; // The batch is still coming; keep admitting it.
                }
                if held_too_long && waiters[opposite] > 0 {
                    segment.direction = -current;
                    segment.since_tick = tick;
                    self.flips += 1;
                    segment.seg_flips += 1;
                    continue;
                }
                // M4h empty-segment hysteresis: a platoon gap
                // (no same-side waiter in the approach zone,
                // deck momentarily empty) must not hand the
                // direction to the opposite column and back
                // when the next platoon arrives. Keep the
                // direction for a length-graded grace after
                // the last same-side presence; ageing above
                // still flips for a starved column.
                if self.adaptive
                    && segment.length() >= 14
                    && waiters[side] == 0
                    && waiters[opposite] > 0
                    && tick.saturating_sub(segment.last_presence[side])
                        < u64::try_from((segment.length() * 30).clamp(300, 750)).unwrap_or(300)
                {
                    continue;
                }
                if waiters[side] == 0 && waiters[opposite] == 0 {
                    // M4h adaptive: keep the last direction
                    // through an idle gap; resetting to 0 made
                    // every platoon a fresh claim and flip.
                    // Ageing above still flips for a starved
                    // opposite column.
                    if !self.adaptive {
                        segment.direction = 0;
                    }
                    continue;
                }
            }
            // Arbitrate between approaching columns: nearest unit
            // claims the segment, stable id breaks ties, so every
            // observer agrees without a race.
            segment.direction = match (nearest[0], nearest[1]) {
                (Some(a), Some(b)) => {
                    if a <= b {
                        -1
                    } else {
                        1
                    }
                }
                (Some(_), None) => -1,
                (None, Some(_)) => 1,
                (None, None) => 0,
            };
            if segment.direction != current && segment.direction != 0 {
                segment.since_tick = tick;
                self.flips += 1;
                segment.seg_flips += 1;
            }
        }
    }

    /// Whether a unit stepping from `source` into `target` at
    /// `height`, bound for `dest`, must wait at the entrance: the
    /// segment is locked against its travel direction, or draining
    /// for a flip. Units already on the segment, bound for a cell
    /// on it, or passing underneath the deck are never gated.
    pub fn blocks_entry(
        &self,
        source: (u16, u16),
        target: (u16, u16),
        height: i32,
        dest: Option<(u16, u16)>,
        admission: bool,
    ) -> bool {
        for segment in &self.segments {
            if segment.inactive() {
                continue;
            }
            let Some(index) = segment.cell_index(target) else {
                continue;
            };
            if segment.contains(source) {
                return false;
            }
            let (deck, ground) = segment.levels[index];
            if height < i32::from(deck) && height <= i32::from(ground) && deck != ground {
                return false; // Passing underneath the deck.
            }
            let sign = match dest {
                Some(dest) => match segment.travel_sign(source, dest) {
                    Some(sign) => sign,
                    // M4h: destination inside the deck span
                    // still enters against the lock; gate by
                    // actual travel direction (see refresh).
                    None => return false,
                },
                None => {
                    let step = if segment.axis_x {
                        i32::from(target.0) - i32::from(source.0)
                    } else {
                        i32::from(target.1) - i32::from(source.1)
                    };
                    if step == 0 {
                        return false;
                    }
                    step.signum() as i8
                }
            };
            if segment.draining || (segment.direction != 0 && sign == -segment.direction) {
                return true;
            }
            // M4.3 metering: the direction is ours but the deck
            // already holds a full batch; wait at the entrance.
            // Holder counts are last tick's refresh, so a same-tick
            // burst can overshoot by the units already mid-step,
            // but the cap binds the steady state.
            // Admission only, never search pricing: pricing the
            // metered entrance as code 2 made searches route
            // around the far bridge instead of queueing (Potomac
            // base 61 -> 3..35 across meter 4..12). The route
            // still promises the crossing; the step waits.
            return admission
                && self.meter > 0
                && segment.holders[usize::from(sign > 0)] >= self.meter;
        }
        // IronMarshal M4.1 setback: entering the waiting rectangle
        // against the lock (or while it drains) is the same queue
        // class, so the column waits `setback` cells back from the
        // entrance, laterally confined to the segment span. A unit
        // already inside the rectangle when the lock turns against
        // it may still move within it; only crossing in is gated,
        // so nobody is frozen in place.
        if self.setback > 0 {
            for segment in &self.segments {
                if segment.contested
                    || segment.suspended
                    || segment.contains(source)
                    || segment.contains(target)
                {
                    continue;
                }
                let setback = self.setback_for(segment);
                if setback <= 0 {
                    continue;
                }
                let Some(sign) = dest.and_then(|dest| segment.travel_sign(source, dest)) else {
                    continue;
                };
                if !(segment.draining || (segment.direction != 0 && sign == -segment.direction)) {
                    continue;
                }
                if segment.in_setback(target, sign, setback)
                    && !segment.in_setback(source, sign, setback)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Whether a unit at `cell` bound for `dest` is waiting on a
    /// segment locked against it (or draining): its re-path urgency
    /// must not escalate, or the queue pricing routes it around a
    /// distant bridge and the request flood returns.
    pub fn is_waiting(&self, cell: (u16, u16), dest: Option<(u16, u16)>) -> bool {
        let Some(dest) = dest else { return false };
        self.segments.iter().any(|segment| {
            if segment.inactive() || segment.contains(cell) {
                return false;
            }
            let Some(sign) = segment.travel_sign(cell, dest) else {
                return false;
            };
            let metered = self.meter > 0
                && segment.direction == sign
                && segment.holders[usize::from(sign > 0)] >= self.meter;
            if !(segment.draining
                || (segment.direction != 0 && sign == -segment.direction)
                || metered)
            {
                return false;
            }
            // Metered same-direction waiters queue far past the
            // approach zone; capping only the approach zone left
            // the tail at urgency 2, whose x1000 queue pricing
            // routed it around the far bridge (Potomac arrivals
            // 61 -> 3 at meter 6). Cap the whole held queue.
            metered
                || segment
                    .approach_distance(cell, sign, self.adaptive)
                    .is_some()
        })
    }

    /// Fold the lock state into a state hash. Only called when the
    /// mode is on, so the default hash is untouched.
    pub fn hash_state(&self, hasher: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.t_max.hash(hasher);
        self.hold_fire.hash(hasher);
        self.setback.hash(hasher);
        self.clear.hash(hasher);
        self.meter.hash(hasher);
        self.disperse.hash(hasher);
        self.faction.hash(hasher);
        self.convoy.hash(hasher);
        self.priority.hash(hasher);
        self.adaptive.hash(hasher);
        self.yielded.len().hash(hasher);
        for yielded in &self.yielded {
            yielded.stable_id.hash(hasher);
            yielded.original_dest.hash(hasher);
            yielded.yield_target.hash(hasher);
            yielded.sign.hash(hasher);
        }
        self.flips.hash(hasher);
        self.segments.len().hash(hasher);
        for segment in &self.segments {
            segment.cells.first().hash(hasher);
            segment.direction.hash(hasher);
            segment.draining.hash(hasher);
            segment.contested.hash(hasher);
            segment.suspended.hash(hasher);
            segment.infantry_only.hash(hasher);
            segment.since_tick.hash(hasher);
            segment.wait_since.hash(hasher);
            segment.drain_age_since.hash(hasher);
            segment.last_presence.hash(hasher);
        }
    }
}

impl BridgeSegment {
    /// Deck length along its long axis, in cells.
    fn length(&self) -> i32 {
        if self.axis_x {
            i32::from(self.bounds.2) - i32::from(self.bounds.0) + 1
        } else {
            i32::from(self.bounds.3) - i32::from(self.bounds.1) + 1
        }
    }

    /// Deck width across its long axis, in cells.
    fn inactive(&self) -> bool {
        self.contested || self.suspended || self.infantry_only
    }

    fn width(&self) -> i32 {
        if self.axis_x {
            i32::from(self.bounds.3) - i32::from(self.bounds.1) + 1
        } else {
            i32::from(self.bounds.2) - i32::from(self.bounds.0) + 1
        }
    }

    fn contains(&self, cell: (u16, u16)) -> bool {
        self.cell_index(cell).is_some()
    }

    fn cell_index(&self, cell: (u16, u16)) -> Option<usize> {
        if cell.0 < self.bounds.0
            || cell.0 > self.bounds.2
            || cell.1 < self.bounds.1
            || cell.1 > self.bounds.3
        {
            return None;
        }
        self.cells.binary_search(&cell).ok()
    }

    fn axis_of(&self, cell: (u16, u16)) -> i32 {
        i32::from(if self.axis_x { cell.0 } else { cell.1 })
    }

    fn lateral_of(&self, cell: (u16, u16)) -> i32 {
        i32::from(if self.axis_x { cell.1 } else { cell.0 })
    }

    /// Travel sign of a unit at `cell` bound for `dest` across this
    /// segment: +1 toward the high end, -1 toward the low end.
    /// `None` when the trip does not cross the segment (destination
    /// on it, or on the same side the unit already is).
    fn travel_sign(&self, cell: (u16, u16), dest: (u16, u16)) -> Option<i8> {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let dest_axis = self.axis_of(dest);
        if (low..=high).contains(&dest_axis) {
            return None;
        }
        let sign = if dest_axis > high { 1 } else { -1 };
        // A unit already past the segment, bound further the same
        // way, is not crossing it.
        let cell_axis = self.axis_of(cell);
        if !self.contains(cell) && ((sign > 0 && cell_axis > high) || (sign < 0 && cell_axis < low))
        {
            return None;
        }
        Some(sign)
    }

    /// M4h fallback travel sign for a destination inside the
    /// deck span: on the deck, the way the destination lies;
    /// off the deck, toward the segment when bound into or
    /// across its span. `None` when already past and bound
    /// away, like `travel_sign`.
    fn toward_sign(&self, cell: (u16, u16), dest: (u16, u16)) -> Option<i8> {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let cell_axis = self.axis_of(cell);
        let dest_axis = self.axis_of(dest);
        if self.contains(cell) {
            if dest_axis == cell_axis {
                return None;
            }
            return Some(if dest_axis > cell_axis { 1 } else { -1 });
        }
        if cell_axis < low && dest_axis >= low {
            Some(1)
        } else if cell_axis > high && dest_axis <= high {
            Some(-1)
        } else {
            None
        }
    }

    /// Chebyshev distance to the segment bounds when `cell` is in
    /// the approach zone on the entry side for travel `sign`,
    /// laterally aligned with the segment; `None` otherwise.
    fn approach_distance(&self, cell: (u16, u16), sign: i8, adaptive: bool) -> Option<i32> {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let (lat_low, lat_high) = if self.axis_x {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        } else {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        };
        let axis = self.axis_of(cell);
        let entry_gap = if sign > 0 { low - axis } else { axis - high };
        // M4g: a long deck's batch is claimed from further
        // out and counted across a wider face, or the empty
        // segment re-arbitrates between trickling columns
        // (Hills flips measured 60 with the fixed zone).
        let approach = if adaptive {
            self.length().clamp(BRIDGE_LOCK_APPROACH, 18)
        } else {
            BRIDGE_LOCK_APPROACH
        };
        if !(1..=approach).contains(&entry_gap) {
            return None;
        }
        let lateral = self.lateral_of(cell);
        let lateral_gap = (lat_low - lateral).max(lateral - lat_high).max(0);
        let lateral_max = if adaptive {
            (self.width() + 4).clamp(6, 12)
        } else {
            6
        };
        if lateral_gap > lateral_max {
            return None;
        }
        Some(entry_gap.max(lateral_gap))
    }

    /// M4.1 hold-fire zone: the segment expanded 14 cells along
    /// its axis and 8 laterally, for a unit whose trip crosses it
    /// or has just crossed it. The approach-zone-only version
    /// measured no change: the queue tail behind the approach
    /// zone and units just past the exit, already through, kept
    /// trading fire with the waiting column.
    /// The hold-fire zone's rectangle alone (axis +-14,
    /// lateral +-8), for units parked in it with no trip.
    fn in_zone_bounds(&self, cell: (u16, u16)) -> bool {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let (lat_low, lat_high) = if self.axis_x {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        } else {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        };
        (low - 14..=high + 14).contains(&self.axis_of(cell))
            && (lat_low - 8..=lat_high + 8).contains(&self.lateral_of(cell))
    }

    fn in_hold_fire_zone(&self, cell: (u16, u16), dest: (u16, u16)) -> bool {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let (lat_low, lat_high) = if self.axis_x {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        } else {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        };
        let axis = self.axis_of(cell);
        let dest_axis = self.axis_of(dest);
        if !(low - 14..=high + 14).contains(&axis)
            || !(lat_low - 8..=lat_high + 8).contains(&self.lateral_of(cell))
            || (low..=high).contains(&dest_axis)
        {
            return false;
        }
        // Crossing toward the far side, on the deck, or just past
        // the exit still bound the same way.
        (axis < low && dest_axis > high)
            || (axis > high && dest_axis < low)
            || (low..=high).contains(&axis)
            || (axis > high && dest_axis > high)
            || (axis < low && dest_axis < low)
    }

    /// Whether `cell` is in the M4.1 waiting rectangle on the entry
    /// side for travel `sign`: axis gap within `setback`, lateral
    /// position within the segment span widened by 4 cells each
    /// side, so the queue cannot spread sideways around the
    /// rectangle and re-block the exit corridor.
    fn in_setback(&self, cell: (u16, u16), sign: i8, setback: i32) -> bool {
        let (low, high) = if self.axis_x {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        } else {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        };
        let (lat_low, lat_high) = if self.axis_x {
            (i32::from(self.bounds.1), i32::from(self.bounds.3))
        } else {
            (i32::from(self.bounds.0), i32::from(self.bounds.2))
        };
        let axis = self.axis_of(cell);
        let entry_gap = if sign > 0 { low - axis } else { axis - high };
        (1..=setback).contains(&entry_gap)
            && (lat_low - 4..=lat_high + 4).contains(&self.lateral_of(cell))
    }
}

/// The chosen zone corridor and the graph that gives each cell its zone.
#[derive(Debug, Clone, Copy)]
pub struct HierarchyGate<'a> {
    pub route_zones: &'a ZoneLevelGraph,
    pub marked_zones: &'a MarkedZones,
    pub blocker_neighbor_counts: BlockerView<'a>,
    /// The start zone comes first.
    pub zone_route: &'a [ZoneId],
}

/// Furthest zone reached in route order and the first cell visited in it.
/// A failed strict search starts its retry flood there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteProgress {
    pub index: usize,
    pub cell: (u16, u16),
}

impl<'a> HierarchyGate<'a> {
    #[inline]
    fn allows(&self, x: u16, y: u16) -> bool {
        let zone = self.route_zones.zone_at(x, y);
        self.marked_zones.contains(&zone) || self.blocker_neighbor_counts.count_at(x, y) != 0
    }

    #[inline]
    fn flat_zones_for(&self, width: u16, height: u16) -> Option<&'a [ZoneId]> {
        (self.route_zones.width() == width
            && self.route_zones.height() == height
            && self.route_zones.cell_zone_ids().len() == usize::from(width) * usize::from(height))
        .then(|| self.route_zones.cell_zone_ids())
    }

    #[inline]
    fn flat_planes_for(&self, width: u16, height: u16) -> Option<(&'a [ZoneId], BlockerView<'a>)> {
        let zones = self.flat_zones_for(width, height)?;
        (self.blocker_neighbor_counts.dimensions() == (width, height))
            .then_some((zones, self.blocker_neighbor_counts))
    }

    /// A node created at `cell` in the route's next zone moves the progress
    /// there (`0x0042A159..0x0042A178`, every created node, the Tube exit's
    /// included). One zone at a time: the furthest zone is the one reached
    /// in route order. Residual: native reads the route word past its end
    /// (`+0xBE + index * 2`), a stale word an earlier, longer precheck left
    /// on the shared Pathfinder; here the route ends there. Trigger: a
    /// corridor search that reaches the goal's zone, fails, and gives a node
    /// in the zone that stale word names. Effect: the retry floods from an
    /// earlier cell. Frequency: rare; the search must fail after reaching the
    /// goal's zone. Also native sign-extends the cell's zone word, so a zone
    /// id from `0x8000` never matches; the corridor test above reads it
    /// unsigned too, and retail maps stay far below that many zones.
    #[inline]
    fn advance(&self, progress: &mut RouteProgress, cell: (u16, u16)) {
        let next = self.zone_route.get(progress.index + 1);
        if next == Some(&self.route_zones.zone_at(cell.0, cell.1)) {
            *progress = RouteProgress {
                index: progress.index + 1,
                cell,
            };
        }
    }
}

/// The direction tiebreaks `AStar_main_loop` adds to each compass edge (`FADD`
/// at `0x00429F96`): the binary32 table at `0x0081872C`, about 0.001 to 0.008.
/// Cardinals get lower values than diagonals, which stops path oscillation
/// when several routes tie. Index order matches [`DIRECTION_DELTAS`]: N, NE, E, SE,
/// S, SW, W, NW.
const DIR_TIEBREAK: [f32; 8] = [
    f32::from_bits(0x3a83_126f), // N   ≈0.001
    f32::from_bits(0x3ba3_d70a), // NE  ≈0.005
    f32::from_bits(0x3b03_126f), // E   ≈0.002
    f32::from_bits(0x3bc4_9ba6), // SE  ≈0.006
    f32::from_bits(0x3b44_9ba6), // S   ≈0.003
    f32::from_bits(0x3be5_6042), // SW  ≈0.007
    f32::from_bits(0x3b83_126f), // W   ≈0.004
    f32::from_bits(0x3c03_126f), // NW  ≈0.008
];

/// The double the closed-candidate test adds to the current g (`FADD` at
/// `0x00429EEC`, constant `0x007E37C0`): 1.009.
const CLOSED_RETRY_MARGIN: NativeF64Bits = NativeF64Bits::from_bits(0x3ff0_24dd_2f1a_9fbe);

/// A compass edge's cost (`0x00429F8A..0x00429F9D`): the class's
/// `AStar_compute_edge_cost` (`0x00429830`) cost, an exact small integer
/// (class base, code-2 override, ×4 marker), times `PathfinderClass+0x04`
/// plus the direction's tiebreak, stored as binary32. `+0x04` is the
/// constructor's 1.0 (`0x0042A6EB`), with no other writer, so its `FMUL`
/// changes nothing. Native controls: astar_structural_height.json
/// `edge_costs`.
#[inline]
fn compass_edge_cost(cost: i32, direction: usize) -> f32 {
    chop_sum_f32(cost as f32, DIR_TIEBREAK[direction])
}

/// A node's g and f (`AStar_create_node @ 0x0042A460`): g adds the edge to
/// the parent's g (`0x0042A529..0x0042A530`) and f adds g to the heuristic
/// (`0x0042A590..0x0042A59E`), each stored as binary32. Native controls:
/// astar_structural_height.json `node_costs`.
#[inline]
fn node_costs(
    parent_g: f32,
    edge: f32,
    cell: (u16, u16),
    goal: (u16, u16),
    sqrt_table: &[u32; 16_384],
) -> (f32, f32) {
    let g = chop_sum_f32(edge, parent_g);
    (g, chop_sum_f32(heuristic_in(cell, goal, sqrt_table), g))
}

/// The open list's order: `FCOMP` of two binary32 totals. Nothing else breaks
/// a tie; equal totals keep their place in the heap.
#[inline]
fn cheaper(a: &AStarNode, b: &AStarNode) -> bool {
    a.f_cost < b.f_cost
}

/// A closed candidate is asked about again when the g its node was created
/// with is at least the current node's g plus 1.009, summed on the x87
/// (`0x00429EE2..0x00429F31`). Native controls: astar_structural_height.json
/// `closed_retries`.
fn closed_candidate_retried(stored_g: f32, current_g: f32) -> bool {
    let load = |value: f32| {
        X87Chop53::load_f32(NativeF32Bits::from_bits(value.to_bits())).expect("finite g")
    };
    let margin = X87Chop53::load_f64(CLOSED_RETRY_MARGIN).expect("finite margin");
    X87Chop53::compare(load(stored_g), X87Chop53::add(load(current_g), margin)) != X87Ordering::Less
}

/// An open list the expansion loop holds its cheapest child back from: the
/// stock search's binary heap ([`OpenList`]), whose equal totals keep their
/// place in the array, or the corridor search's [`QuadHeap`], whose equal
/// totals leave in push order. [`offer_child`] and [`next_node`] decide the
/// same way for both.
trait OpenSet {
    /// The root's total, which the next take returns.
    fn root_total(&self) -> Option<f32>;
    fn insert(&mut self, node: AStarNode);
    fn take_first(&mut self) -> Option<AStarNode>;
    /// Insert `node` and take the root, which costs no more than it.
    fn swap_first(&mut self, node: AStarNode) -> AStarNode;
}

impl OpenSet for OpenList {
    #[inline]
    fn root_total(&self) -> Option<f32> {
        self.first().map(|root| root.f_cost)
    }

    #[inline]
    fn insert(&mut self, node: AStarNode) {
        self.push(node, cheaper);
    }

    #[inline]
    fn take_first(&mut self) -> Option<AStarNode> {
        self.pop(cheaper)
    }

    #[inline]
    fn swap_first(&mut self, node: AStarNode) -> AStarNode {
        self.replace_first(node, cheaper)
    }
}

impl OpenSet for QuadHeap {
    #[inline]
    fn root_total(&self) -> Option<f32> {
        self.first_total()
    }

    #[inline]
    fn insert(&mut self, node: AStarNode) {
        self.push(node);
    }

    #[inline]
    fn take_first(&mut self) -> Option<AStarNode> {
        self.pop()
    }

    #[inline]
    fn swap_first(&mut self, node: AStarNode) -> AStarNode {
        self.replace_first(node)
    }
}

/// The node an expansion makes is held while it is the cheapest so far; a
/// cheaper one takes its place and sends it to the open list
/// (`0x0042A037..0x0042A0CB`, the held child at `[ESP+0x1C]`).
#[inline]
fn offer_child<O: OpenSet>(held: &mut Option<AStarNode>, open: &mut O, child: AStarNode) {
    match held {
        Some(best) if child.f_cost < best.f_cost => {
            open.insert(std::mem::replace(best, child));
        }
        Some(_) => {
            open.insert(child);
        }
        None => *held = Some(child),
    }
}

/// The next node to expand (`0x0042A1B3..0x0042A3B5`): the held child, unless
/// the open list's root costs no more, which then gives way to it.
#[inline]
fn next_node<O: OpenSet>(held: Option<AStarNode>, open: &mut O) -> Option<AStarNode> {
    match held {
        Some(best) => match open.root_total() {
            Some(root) if root <= best.f_cost => Some(open.swap_first(best)),
            _ => Some(best),
        },
        None => open.take_first(),
    }
}

/// Threshold for ground vs bridge closed-list selection.
/// Binary: `abs(path_height - cell.height_level) < 2`, the `CMP EAX,0x1` at
/// `0x00429E75` inside the layer-flag block that starts at `0x00429E54`.
const BRIDGE_HEIGHT_THRESHOLD: u16 = 2;

/// Encode source cell index + bridge flag into came_from value.
/// The experimental 1024-square grid still fits below bit 20 (index <= 0xFFFFF).
const CAME_FROM_BRIDGE: u32 = 1 << 20;

/// AStar429E54 selects its closed list from the candidate's raw0x100 and
/// the CURRENT signed path height, before calling Foot+1AC. Walkability is a
/// different derived field and must not turn an unflagged ramp into a deck.
fn is_at_bridge_level(path_height: i16, cell: &PathCell) -> bool {
    selects_bridge_list(
        path_height,
        (cell.has_structural_bridge(), cell.signed_level()),
    )
}

/// [`is_at_bridge_level`] from the cell's structural flag and signed level.
fn selects_bridge_list(path_height: i16, (structural, level): (bool, i16)) -> bool {
    structural && path_height.abs_diff(level) >= BRIDGE_HEIGHT_THRESHOLD
}

fn initial_search_heights(
    start: &PathCell,
    start_layer: MovementLayer,
    goal: &PathCell,
    corrected_decks: [Option<i16>; 2],
) -> (i16, i16) {
    (
        if start_layer == MovementLayer::Bridge {
            corrected_decks[0].unwrap_or_else(|| start.signed_level() + 4)
        } else {
            start.signed_level()
        },
        if goal.has_structural_bridge() {
            corrected_decks[1].unwrap_or_else(|| goal.signed_level() + 4)
        } else {
            goal.signed_level()
        },
    )
}

/// Original42A18B compares the expanded node's current height, not the
/// initial source height; negative ground levels and level127+4 stay signed.
fn blocked_goal_height_matches(current: i16, goal: i16) -> bool {
    current.abs_diff(goal) <= 1
}

/// Original42A460 carries signed Cell+11B, optionally plus four, in a dword.
/// Keep that widened value: raw127 on a deck is131, not wrapped i8(-125).
pub fn compute_node_height(
    parent_height: i16,
    parent_cell: Option<&PathCell>,
    neighbor_cell: &PathCell,
    corrected_decks: [Option<i16>; 2],
) -> i16 {
    let Some(parent_cell) = parent_cell else {
        return parent_height;
    };
    let ground = neighbor_cell.signed_level();
    if !neighbor_cell.has_structural_bridge() {
        return ground;
    }
    let deck_height = corrected_decks[1].unwrap_or(ground + 4);
    let source_is_deck = parent_cell.has_structural_bridge()
        && parent_height == corrected_decks[0].unwrap_or_else(|| parent_cell.signed_level() + 4);
    let use_deck = if corrected_decks[1].is_some() {
        parent_height == deck_height && (!parent_cell.has_structural_bridge() || source_is_deck)
    } else if parent_cell.has_structural_bridge() {
        source_is_deck
    } else {
        (2..=4).contains(&(parent_height - ground))
    };
    if use_deck { deck_height } else { ground }
}

fn encode_from(cell_idx: usize, on_bridge: bool) -> u32 {
    debug_assert!(cell_idx < CAME_FROM_BRIDGE as usize);
    cell_idx as u32 | if on_bridge { CAME_FROM_BRIDGE } else { 0 }
}

fn decode_from(value: u32) -> (usize, bool) {
    (
        (value & !CAME_FROM_BRIDGE) as usize,
        value & CAME_FROM_BRIDGE != 0,
    )
}

/// gamemd tests the actual Cell pointer (`0x00429E19..0x00429E21`) before
/// its layer, zone and +1AC tests, for compass and tube candidates alike;
/// `astar_search` asks its closed lists first. This lookup must not stamp the
/// shared Dummy. Native controls: astar_structural_height.json. A compass
/// neighbour of an interior cell ([`ResolvedTerrainGrid::interior_cells`]) is
/// allocated, so the search skips the test for it.
fn search_cell_allocated(terrain: Option<&ResolvedTerrainGrid>, coord: (u16, u16)) -> bool {
    terrain.is_none_or(|terrain| {
        terrain
            .native_fixed_cell_index(coord.0 as i16, coord.1 as i16)
            .is_some()
    })
}

/// The first test an expansion of `cell` at path `height` makes of its
/// neighbour one `direction` away: whether it asks about it at all, and
/// whether its bridge closed list is the one selected. Closed-list selection
/// (`0x00429E54`) compares the CURRENT node's height with the candidate
/// ([`PathGrid::selects_bridge_list_at`]); Foot+1AC's own `0x004D9C60` list
/// choice stays local to the class. A neighbour off the grid is passed over,
/// and so is one closed in its selected list unless it is the goal: such a
/// cell never gets a node or ends the route here (the retry below only
/// re-asks gamemd's class and edge cost, a recorded residual), and every
/// test gamemd makes before its closed test only passes a candidate over.
#[inline(always)]
fn neighbour_test(
    grid: &PathGrid,
    ground: &ClosedLayer,
    bridge: &ClosedLayer,
    cell: (u16, u16),
    direction: usize,
    height: i16,
    goal: (u16, u16),
    terrain: Option<&ResolvedTerrainGrid>,
) -> (bool, bool) {
    let (dx, dy) = DIRECTION_DELTAS[direction];
    let (x, y) = (i32::from(cell.0) + dx, i32::from(cell.1) + dy);
    let width = i32::from(grid.width());
    let inside = (x >= 0) & (y >= 0) & (x < width) & (y < i32::from(grid.height()));
    // Off the grid, the bits read are the expanded cell's, and unused.
    let index = if inside {
        y * width + x
    } else {
        i32::from(cell.1) * width + i32::from(cell.0)
    } as usize;
    // Both lists' bits are read before the choice is known, so neither read
    // waits on the planes that make it.
    if inside
        && let Some(spans) = terrain.and_then(|t| t.bridge_spans())
        && let Some(step) = spans.step(
            cell,
            (x as u16, y as u16),
            height,
            [
                grid.signed_ground_level_at_index(
                    usize::from(cell.1) * usize::from(grid.width()) + usize::from(cell.0),
                ),
                grid.signed_ground_level_at_index(index),
            ],
        )
    {
        use crate::map::bridge_spans::Step;
        return match step {
            Step::Blocked => (false, false),
            Step::Deck(_) => (true, true),
            Step::Ground => (
                !ground.contains(index) || (x as u16, y as u16) == goal,
                false,
            ),
        };
    }
    let ground_closed = ground.contains(index);
    let bridge_closed = bridge.contains(index);
    let use_bridge = grid.selects_bridge_list_at(
        index,
        height,
        if inside { terrain } else { None },
        (x as u16, y as u16),
    );
    let closed = if use_bridge {
        bridge_closed
    } else {
        ground_closed
    };
    let is_goal = (x, y) == (i32::from(goal.0), i32::from(goal.1));
    (inside & (!closed | is_goal), use_bridge)
}

/// The compass direction of each one-cell step `(dx, dy)`, at
/// `(dy + 1) * 3 + (dx + 1)`; the centre is never read.
const STEP_DIRECTION: [u8; 9] = [7, 0, 1, 6, u8::MAX, 2, 5, 4, 3];

/// [`expansion_neighbours`] when the grid has zero structural bridges:
/// reads only `ground` (never touching `bridge` or `bridge_structural`).
///
/// A cell inside the grid's border has all eight neighbours on the grid, so
/// its closed bits are three runs of three: the row above, its own row and
/// the row below, one [`SearchTable::triple_closed`] each. The goal, the one
/// neighbour asked about even when closed, is next to the cell only when
/// both offsets are at most one, which one test settles for all eight.
/// Border cells take the per-direction path.
#[inline(always)]
fn expansion_neighbours_flat(
    grid: &PathGrid,
    ground: &ClosedLayer,
    cell: (u16, u16),
    goal: (u16, u16),
) -> u8 {
    let width = usize::from(grid.width());
    let (cx, cy) = (usize::from(cell.0), usize::from(cell.1));
    if cx == 0 || cy == 0 || cx + 1 >= width || cy + 1 >= usize::from(grid.height()) {
        return expansion_neighbours_flat_scalar(grid, ground, cell, goal);
    }
    let centre = cy * width + cx;
    // Bit 0 is the west cell of each run, bit 2 the east one.
    let above = ground.triple_closed(centre - width - 1);
    let row = ground.triple_closed(centre - 1);
    let below = ground.triple_closed(centre + width - 1);
    // Bits by direction, as `DIRECTION_DELTAS` orders them.
    let closed = ((above >> 1) & 1)
        | ((above >> 2) & 1) << 1
        | ((row >> 2) & 1) << 2
        | ((below >> 2) & 1) << 3
        | ((below >> 1) & 1) << 4
        | (below & 1) << 5
        | (row & 1) << 6
        | (above & 1) << 7;
    let mut asked = !closed;
    let (gx, gy) = (goal.0.abs_diff(cell.0), goal.1.abs_diff(cell.1));
    if gx <= 1 && gy <= 1 && (gx | gy) != 0 {
        let step = (usize::from(goal.1) + 1 - cy) * 3 + (usize::from(goal.0) + 1 - cx);
        asked |= 1 << STEP_DIRECTION[step];
    }
    debug_assert_eq!(
        asked,
        expansion_neighbours_flat_scalar(grid, ground, cell, goal),
        "the closed runs of {cell:?} disagree with its per-direction tests"
    );
    asked
}

/// [`expansion_neighbours_flat`] one direction at a time, for any cell.
#[inline(always)]
fn expansion_neighbours_flat_scalar(
    grid: &PathGrid,
    ground: &ClosedLayer,
    cell: (u16, u16),
    goal: (u16, u16),
) -> u8 {
    let width = i32::from(grid.width());
    let height = i32::from(grid.height());
    let cx = i32::from(cell.0);
    let cy = i32::from(cell.1);
    let gx = i32::from(goal.0);
    let gy = i32::from(goal.1);
    let base_idx = cy * width + cx;
    let mut asked = 0u8;
    for direction in 0..DIRECTION_DELTAS.len() {
        let (dx, dy) = DIRECTION_DELTAS[direction];
        let x = cx + dx;
        let y = cy + dy;
        let inside = (x >= 0) & (y >= 0) & (x < width) & (y < height);
        let index = if inside { y * width + x } else { base_idx } as usize;
        let closed = ground.contains(index);
        let is_goal = (x == gx) & (y == gy);
        asked |= u8::from(inside & (!closed | is_goal)) << direction;
    }
    asked
}

/// [`neighbour_test`] of every direction, as bits by direction
/// ([`DIRECTION_DELTAS`]): the neighbours the expansion asks about, and those
/// whose bridge closed list is selected.
#[inline(always)]
fn expansion_neighbours(
    grid: &PathGrid,
    ground: &ClosedLayer,
    bridge: &ClosedLayer,
    cell: (u16, u16),
    height: i16,
    goal: (u16, u16),
    terrain: Option<&ResolvedTerrainGrid>,
) -> (u8, u8) {
    let mut asked = 0;
    let mut bridge_lists = 0;
    for direction in 0..DIRECTION_DELTAS.len() {
        let (ask, use_bridge) =
            neighbour_test(grid, ground, bridge, cell, direction, height, goal, terrain);
        asked |= u8::from(ask) << direction;
        bridge_lists |= u8::from(use_bridge) << direction;
    }
    (asked, bridge_lists)
}

/// Configuration for the unified A* search.
pub struct AStarOptions<'a> {
    /// The Foot's `+0x1AC` (`0x00429F54`): the only terrain and object
    /// admission verdict, and the edge's cost class.
    pub foot_entry: &'a dyn SearchFootEntry,
    /// Search-scoped temporary marker overlay equivalent to
    /// `CellClass+0x140 & 0x40000`. Destination hits multiply normal compass
    /// edge cost, but do not change walkability or persistent pathgrid state.
    /// The live Foot search prepares this through the shared
    /// UpdateBridgePassability owner (0x0042ACF0, reached at 0x00429C1A)
    /// after wrapper/zone admission. A* and both finishing passes consume
    /// the transaction before it is discarded ahead of Foot Mark1.
    pub marker_overlay: Option<&'a SearchMarkerOverlay>,
    /// Code-2 urgency escalation (0 = look-ahead chain walk, 1 = traffic penalty,
    /// 2 = route around). Matches gamemd.exe PathfinderClass+0x3C.
    pub urgency: u8,
    /// Binary-style hierarchy marker gate. Present only when blocker-neighbor
    /// counts are also available for the same search.
    pub hierarchy_gate: Option<HierarchyGate<'a>>,
    /// The map's cells, for the allocated-Cell test and Tube edges.
    pub resolved_terrain: Option<&'a ResolvedTerrainGrid>,
    /// IronMarshal congestion pricing; `None` is upstream behaviour.
    pub congestion: Option<&'a CongestionField>,
}

impl<'a> AStarOptions<'a> {
    /// A search asking `foot_entry`, with no hierarchy gate, markers,
    /// urgency or map cells.
    pub fn new(foot_entry: &'a dyn SearchFootEntry) -> Self {
        Self {
            foot_entry,
            marker_overlay: None,
            urgency: 0,
            hierarchy_gate: None,
            resolved_terrain: None,
            congestion: None,
        }
    }
}

/// Candidate input at the shared Foot +1AC boundary. A* expands copied Cell
/// coordinates; finishing42B5AD/42BFB3/42C0B7 forwards its retained Cell pointer.
/// Retained Dummy identity must survive nested lookups changing its coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEntryCandidate {
    CopiedCoord((u16, u16)),
    RetainedNativeCell(crate::map::cell_index::NativeCellIdentity),
}

/// Arguments supplied by AStar429F37..429F54 to Foot +1AC. Heights are native
/// signed Cell levels, not leptons. A* supplies the expanded previous Cell;
/// native path finishing (`42B5B4`, `42BE20`) supplies NULL instead.
#[derive(Debug, Clone, Copy)]
pub struct SearchEntryQuery {
    pub from: Option<(u16, u16)>,
    pub candidate: SearchEntryCandidate,
    pub direction: i32,
    pub path_height: i32,
}

/// Inputs of AStar_main_loop's train arms, sampled from the searching Foot.
#[derive(Clone, Copy)]
pub struct TrainSearchPose {
    pub facing_octant: u8,
    pub level: i32,
}

pub trait SearchFootEntry {
    /// A bridge start at a crossing must use the mover's current support.
    fn start_level(&self) -> Option<i16> {
        None
    }
    /// Only the actual ordered cell carries a level. Intermediate searches
    /// (approach, followers, partial paths) choose their own heights.
    fn goal_deck_level(&self, _cell: (u16, u16)) -> Option<i16> {
        None
    }
    /// How many directions the mover can consume before asking again.
    /// Only movers opting into partial refinement may return a window.
    fn corridor_window(&self) -> Option<u16> {
        None
    }

    /// Tracked and wheeled drivers can use approach and lane preferences.
    fn corridor_driver(&self) -> bool {
        false
    }

    /// A paced group can agree on a small side step while leaving.
    fn coordinated_departure(&self) -> bool {
        false
    }

    /// Destination of a friendly driver on this layer. A stationary
    /// driver without an order reports its own cell.
    fn corridor_peer(&self, _pos: (u16, u16), _layer: MovementLayer) -> Option<(u16, u16)> {
        None
    }

    /// On stacked bridges the bridge occupant list covers several decks.
    fn deck_peer(&self, pos: (u16, u16), _level: i16) -> Option<(u16, u16)> {
        self.corridor_peer(pos, MovementLayer::Bridge)
    }

    /// A friendly unit with no movement order on this particular deck.
    fn parked_on_deck(&self, pos: (u16, u16), level: i16) -> bool {
        self.deck_peer(pos, level) == Some(pos)
    }

    /// Where any friendly driver on this layer is heading, including an
    /// allied player's and one ordered to an object rather than a cell.
    fn corridor_traffic(&self, pos: (u16, u16), layer: MovementLayer) -> Option<(u16, u16)> {
        self.corridor_peer(pos, layer)
    }

    /// Whether a friendly vehicle or soldier is parked in this cell.
    fn corridor_parked(&self, pos: (u16, u16), layer: MovementLayer) -> bool {
        self.corridor_traffic(pos, layer) == Some(pos)
    }

    /// Vehicle groups may widen the corridor early at a shared opening.
    fn passage(&self, _grid: &PathGrid, _start: (u16, u16), _goal: (u16, u16)) -> Option<Passage> {
        None
    }

    /// A train's body facing and its signed Location.Z in height levels.
    fn train_pose(&self) -> Option<TrainSearchPose> {
        None
    }

    fn classify(&self, query: SearchEntryQuery) -> Result<u8, String>;

    /// Fast-path classification for an interior compass edge on a regular
    /// terrain where both `from` and `candidate` are pre-verified real cell
    /// indices (avoiding per-edge coordinate-to-cell lookups and backstep
    /// verification). Default delegates to [`Self::classify`].
    fn classify_interior_step(
        &self,
        _from: crate::map::cell_index::NativeCellIdentity,
        _candidate: crate::map::cell_index::NativeCellIdentity,
        from_coord: (u16, u16),
        candidate_coord: (u16, u16),
        direction: i32,
        path_height: i32,
    ) -> Result<u8, String> {
        self.classify(SearchEntryQuery {
            from: Some(from_coord),
            candidate: SearchEntryCandidate::CopiedCoord(candidate_coord),
            direction,
            path_height,
        })
    }

    /// Successful-search finishing reads Foot4DC760 and House threat state.
    /// Missing providers are explicit, never a silently assumed coefficient.
    fn finishing_threat_coefficient(
        &self,
    ) -> Result<crate::util::native_x87::NativeF64Bits, String> {
        Err("Foot finishing coefficient is unavailable".into())
    }
    fn finishing_house_threat(&self, _coord: (i16, i16)) -> Result<i32, String> {
        Err("Foot finishing House threat state is unavailable".into())
    }
    ///585F40 reads House+57E4 directly, without a Map lookup.
    fn hierarchy_house_threat(&self, _padded_index: i32) -> Result<i32, String> {
        Err("Foot hierarchy House threat state is unavailable".into())
    }
    /// The urgency-0 code-2 chain of `AStar_compute_edge_cost`
    /// (`0x00429886..0x00429984`) from the first object of `cell`'s `layer`
    /// list: whether the traffic ahead jams. It reads live objects, so a
    /// receiver without them has no answer.
    fn code2_chain_jams(&self, _cell: (u16, u16), _layer: MovementLayer) -> Result<bool, String> {
        Err("Foot code-2 chain is unavailable".into())
    }
    ///429C1A runs after wrapper admission. One transaction is retained through
    ///A* and both finishing passes; fixtures may supply their static overlay.
    fn prepare_search_markers(&self) -> Result<Option<(u8, &SearchMarkerOverlay)>, String> {
        Ok(None)
    }
    fn prepared_search_markers(&self) -> Option<&SearchMarkerOverlay> {
        None
    }
    /// Whether the Foot is a Unit (`WhatAmI` 1) whose type is `Passive=`
    /// (`UnitType+0xE0C`), which AStar reads once (`0x00429D2F..0x00429D4C`):
    /// such a search never takes the blocked-goal tail.
    fn is_passive_unit(&self) -> bool {
        false
    }
    /// VERA-only, never native: asked after every [`PROGRESS_STRIDE`]
    /// expansions with the expansions this cell search has made. `false`
    /// stops it, and no retry follows. A bounded corridor search that has
    /// found a stretch of real progress answers with it; any other search
    /// fails with [`PathSearchFailure::Stopped`]. The path batch stops a
    /// search at its request's expansion limit, and one whose answer its
    /// turn's budget cuts whatever the search finds.
    fn keeps_searching(&self, _expanded: u32) -> bool {
        true
    }
    /// VERA-only, never native: whether [`Self::keeps_searching`] may stop
    /// this search at an expansion limit. A bounded search gives up on its
    /// zone route after fewer tries, and a bounded corridor search keeps
    /// the stretch it would answer with if it is stopped.
    fn bounded_search(&self) -> bool {
        false
    }
}

impl<T: SearchFootEntry + ?Sized> SearchFootEntry for &T {
    fn start_level(&self) -> Option<i16> {
        (**self).start_level()
    }
    fn goal_deck_level(&self, cell: (u16, u16)) -> Option<i16> {
        (**self).goal_deck_level(cell)
    }
    #[inline]
    fn corridor_window(&self) -> Option<u16> {
        (**self).corridor_window()
    }
    #[inline]
    fn corridor_driver(&self) -> bool {
        (**self).corridor_driver()
    }
    #[inline]
    fn coordinated_departure(&self) -> bool {
        (**self).coordinated_departure()
    }
    #[inline]
    fn corridor_peer(&self, pos: (u16, u16), layer: MovementLayer) -> Option<(u16, u16)> {
        (**self).corridor_peer(pos, layer)
    }
    #[inline]
    fn deck_peer(&self, pos: (u16, u16), level: i16) -> Option<(u16, u16)> {
        (**self).deck_peer(pos, level)
    }
    #[inline]
    fn parked_on_deck(&self, pos: (u16, u16), level: i16) -> bool {
        (**self).parked_on_deck(pos, level)
    }
    #[inline]
    fn corridor_traffic(&self, pos: (u16, u16), layer: MovementLayer) -> Option<(u16, u16)> {
        (**self).corridor_traffic(pos, layer)
    }
    #[inline]
    fn corridor_parked(&self, pos: (u16, u16), layer: MovementLayer) -> bool {
        (**self).corridor_parked(pos, layer)
    }
    #[inline]
    fn passage(&self, grid: &PathGrid, start: (u16, u16), goal: (u16, u16)) -> Option<Passage> {
        (**self).passage(grid, start, goal)
    }
    #[inline]
    fn train_pose(&self) -> Option<TrainSearchPose> {
        (**self).train_pose()
    }
    #[inline]
    fn classify(&self, query: SearchEntryQuery) -> Result<u8, String> {
        (**self).classify(query)
    }
    #[inline]
    fn classify_interior_step(
        &self,
        from: crate::map::cell_index::NativeCellIdentity,
        candidate: crate::map::cell_index::NativeCellIdentity,
        from_coord: (u16, u16),
        candidate_coord: (u16, u16),
        direction: i32,
        path_height: i32,
    ) -> Result<u8, String> {
        (**self).classify_interior_step(
            from,
            candidate,
            from_coord,
            candidate_coord,
            direction,
            path_height,
        )
    }
    #[inline]
    fn finishing_threat_coefficient(
        &self,
    ) -> Result<crate::util::native_x87::NativeF64Bits, String> {
        (**self).finishing_threat_coefficient()
    }
    #[inline]
    fn finishing_house_threat(&self, coord: (i16, i16)) -> Result<i32, String> {
        (**self).finishing_house_threat(coord)
    }
    #[inline]
    fn hierarchy_house_threat(&self, padded_index: i32) -> Result<i32, String> {
        (**self).hierarchy_house_threat(padded_index)
    }
    #[inline]
    fn code2_chain_jams(&self, cell: (u16, u16), layer: MovementLayer) -> Result<bool, String> {
        (**self).code2_chain_jams(cell, layer)
    }
    #[inline]
    fn prepare_search_markers(&self) -> Result<Option<(u8, &SearchMarkerOverlay)>, String> {
        (**self).prepare_search_markers()
    }
    #[inline]
    fn prepared_search_markers(&self) -> Option<&SearchMarkerOverlay> {
        (**self).prepared_search_markers()
    }
    #[inline]
    fn is_passive_unit(&self) -> bool {
        (**self).is_passive_unit()
    }
    #[inline]
    fn keeps_searching(&self, expanded: u32) -> bool {
        (**self).keeps_searching(expanded)
    }
    #[inline]
    fn bounded_search(&self) -> bool {
        (**self).bounded_search()
    }
}

/// The mover facts every search entry carries: `urgency` drives the code-2
/// escalation, and `foot_entry` is the Foot's `+0x1AC` receiver.
///
/// This deliberately excludes `allow_zone_hierarchy` and `playfield_bounds`
/// (hierarchy admission, not per-neighbour cost) and both movement-zone
/// parameters: `mz` selects the zone map/hierarchy to consult, while
/// `movement_zone` is the mover's own zone, and `movement_zone.unwrap_or(mz)`
/// is the documented fallback between them.
#[derive(Clone, Copy)]
pub struct MoverSearchFacts<'a> {
    pub urgency: u8,
    pub foot_entry: &'a dyn SearchFootEntry,
}

/// Reconstruct a layered path from dual came_from arrays.
/// Walks backward from goal using `decode_from` to follow the parent chain
/// across ground/bridge transitions.
fn reconstruct_path_dual(
    ground: &ClosedLayer,
    bridge: &ClosedLayer,
    start_idx: usize,
    start_on_bridge: bool,
    goal_idx: usize,
    goal_on_bridge: bool,
    width: usize,
) -> Vec<LayeredPathStep> {
    reconstruct_with_spans(
        ground,
        bridge,
        start_idx,
        start_on_bridge,
        goal_idx,
        goal_on_bridge,
        width,
        None,
    )
}

// Only authored decks need sparse closed descriptors. A step from a deck
// keeps its exact level, including the last step onto its bank.
type SpanClosed = std::collections::BTreeMap<(usize, i16), PathDescriptor>;

#[allow(clippy::too_many_arguments)]
fn reconstruct_with_spans(
    ground: &ClosedLayer,
    bridge: &ClosedLayer,
    start_idx: usize,
    start_on_bridge: bool,
    goal_idx: usize,
    goal_on_bridge: bool,
    width: usize,
    spans: Option<(&SpanClosed, i16, i16)>,
) -> Vec<LayeredPathStep> {
    let mut height = spans.map_or(0, |(_, _, z)| z);
    let mut path = Vec::new();
    let mut current_idx = goal_idx;
    let mut current_bridge = goal_on_bridge;

    loop {
        let x = (current_idx % width) as u16;
        let y = (current_idx / width) as u16;
        let layer = if current_bridge {
            MovementLayer::Bridge
        } else {
            MovementLayer::Ground
        };
        let descriptor = if current_bridge {
            spans
                .and_then(|(closed, _, _)| closed.get(&(current_idx, height)).copied())
                .or_else(|| bridge.get(current_idx))
        } else {
            ground.get(current_idx)
        }
        .expect("path reconstruction reached a cell this search never closed");
        path.push(LayeredPathStep {
            rx: x,
            ry: y,
            layer,
            path_height: descriptor.height(),
        });

        height = descriptor.height();
        if current_idx == start_idx
            && current_bridge == start_on_bridge
            && spans.is_none_or(|(_, z, _)| height == z)
        {
            break;
        }

        let encoded = descriptor.parent_encoded();
        debug_assert_ne!(
            encoded,
            u32::MAX,
            "reconstruct_path_dual: hit unvisited cell at idx={} bridge={}",
            current_idx,
            current_bridge
        );
        let (parent_idx, parent_bridge) = decode_from(encoded);
        current_idx = parent_idx;
        current_bridge = parent_bridge;
    }

    path.reverse();
    path
}

/// Unified A* search with height-based bridge routing.
///
/// Matches gamemd.exe's single AStar_main_loop (0x00429a90). Uses dual closed
/// lists (ground/bridge) per cell, with closed-list selection based on the
/// CURRENT node's height vs neighbor's ground_level (not computed neighbor height).
///
/// Always returns `Vec<LayeredPathStep>` with per-cell layer info derived from
/// height comparison. Thin public wrappers extract `(u16, u16)` for callers that
/// don't need layer info.
///
/// Accepts blocked start cells: a unit standing in an impassable cell (e.g.
/// inside a building footprint) can still pathfind out via any walkable
/// neighbor. Refusal and unavailable live inputs remain distinct errors.
pub fn astar_search(
    grid: &PathGrid,
    requested_start: (u16, u16),
    start_layer: MovementLayer,
    requested_goal: (u16, u16),
    options: &AStarOptions<'_>,
) -> Result<Vec<LayeredPathStep>, PathSearchFailure> {
    astar_search_along_route_in::<_, false>(
        grid,
        requested_start,
        start_layer,
        requested_goal,
        options.foot_entry,
        options.marker_overlay,
        options.urgency,
        options.hierarchy_gate,
        options.resolved_terrain,
        options.congestion,
        None,
    )
}

/// [`astar_search`], monomorphized over the [`SearchFootEntry`] receiver so
/// production A* calls `FootSearchEntry::classify_interior_step` without
/// virtual dispatch, and writing to `progress` how far the search got along
/// the hierarchy gate's level-0 route. The runtime rule selects a separate
/// specialization so a stock search pays no per-neighbor widening checks.
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors native A* pathfinder entry signature"
)]
pub(super) fn astar_search_along_route_in<E: SearchFootEntry + ?Sized, const WIDEN: bool>(
    grid: &PathGrid,
    requested_start: (u16, u16),
    start_layer: MovementLayer,
    requested_goal: (u16, u16),
    foot_entry: &E,
    marker_overlay_opt: Option<&SearchMarkerOverlay>,
    urgency_opt: u8,
    hierarchy_gate: Option<HierarchyGate<'_>>,
    resolved_terrain: Option<&ResolvedTerrainGrid>,
    congestion: Option<&CongestionField>,
    mut progress: Option<&mut RouteProgress>,
) -> Result<Vec<LayeredPathStep>, PathSearchFailure> {
    // AStar_main_loop (0x00429AA1..0x00429AEB) refuses a null endpoint
    // before asking the Foot about a neighbour. A packed coordinate can
    // alias a real cell; the closed list uses that cell's +0x24 coordinates
    // (0x00429C1F), while AStar_create_node (0x0042A54A) uses the raw goal
    // for its distance estimate.
    let resolve_endpoint = |coord: (u16, u16)| {
        let (x, y) = match resolved_terrain {
            Some(terrain) => {
                let index = terrain.native_fixed_cell_index(coord.0 as i16, coord.1 as i16)?;
                let (x, y) = terrain
                    .native_cell_coord(crate::map::cell_index::NativeCellIdentity::Real(index));
                (x as u16, y as u16)
            }
            None => coord,
        };
        grid.cell(x, y).map(|cell| ((x, y), cell))
    };
    let (start, start_cell) =
        resolve_endpoint(requested_start).ok_or(PathSearchFailure::CellSearchExhausted)?;
    let (goal, goal_cell) =
        resolve_endpoint(requested_goal).ok_or(PathSearchFailure::CellSearchExhausted)?;

    // Original429A90..429B5A widens signed levels before adding the bridge
    // offset. The goal's raw structural flag selects its height even when
    // its eventual Foot admission refuses it (the blocked-goal tail still runs).
    // Residual: the Aircraft (WhatAmI 2) arms at 0x00429AF9/0x00429B2A, which
    // keep the plain level at both ends, are not ported; no Aircraft reaches
    // FootClass::Find_Path, this search's one production caller.
    let corrected_deck = |coord, cell: &PathCell| {
        if !cell.has_structural_bridge() {
            return None;
        }
        resolved_terrain?.corrected_high_bridge_deck_level(coord)
    };
    let spans = resolved_terrain.and_then(|t| t.bridge_spans());
    let start_deck = spans
        .and_then(|s| s.at_level(start, foot_entry.start_level()?))
        .map(|d| d.level)
        .or_else(|| corrected_deck(start, start_cell));
    let ordered_deck = match foot_entry.goal_deck_level(goal) {
        Some(level) => Some(
            spans
                .and_then(|s| s.walkable_deck(goal, level))
                .ok_or(PathSearchFailure::CellSearchExhausted)?
                .level,
        ),
        None => None,
    };
    let (mut start_height, goal_height) = initial_search_heights(
        start_cell,
        start_layer,
        goal_cell,
        [
            start_deck,
            ordered_deck.or_else(|| {
                spans
                    .and_then(|s| {
                        let start_level = if start_layer == MovementLayer::Bridge {
                            start_deck?
                        } else {
                            start_cell.signed_level()
                        };
                        // Cell orders have no Z. Keep the current span when the goal
                        // lies on it, otherwise prefer a deck matching the approach.
                        let goal_deck = s.at_level(goal, start_level)?;
                        if start_layer == MovementLayer::Bridge {
                            s.deck(start, goal_deck.section.span)?;
                        }
                        Some(goal_deck.level)
                    })
                    .or_else(|| corrected_deck(goal, goal_cell))
            }),
        ],
    );
    // AStar_main_loop 0x00429B64..0x00429BB0: Location.Z / LevelHeight is
    // compared with the OnBridge-adjusted start; a structural rail may add
    // four more levels even when the Foot's OnBridge byte was clear. A fixed
    // deck is the level that rail stands at.
    let train = foot_entry.train_pose();
    let train_on_rail = start_cell.has_structural_bridge()
        && train.is_some_and(|pose| pose.level.abs_diff(i32::from(start_height)) > 2);
    if train_on_rail {
        start_height = start_deck.unwrap_or(start_height + 4);
    }
    if hierarchy_gate.is_some()
        && let Some(progress) = progress.as_deref_mut()
    {
        *progress = RouteProgress {
            index: 0,
            cell: requested_start,
        };
    }

    // 0x00429BF3..0x00429C0A: a start cell and height that are the goal's
    // skip the search, and AStar returns no route (0x0042A451).
    if requested_start == requested_goal && start_height == goal_height {
        return Err(PathSearchFailure::CellSearchExhausted);
    }

    // 0x00429C1A prepares the markers after endpoint admission. The Foot
    // retains the transaction for corridor retries and path finishing.
    let prepared = foot_entry
        .prepare_search_markers()
        .map_err(PathSearchFailure::CellEntryUnavailable)?;
    let (urgency, marker_overlay) = match prepared {
        Some((urgency, overlay)) => (urgency, (!overlay.is_empty()).then_some(overlay)),
        None => (
            urgency_opt,
            marker_overlay_opt.filter(|overlay| !overlay.is_empty()),
        ),
    };
    // --- Arrays ---
    let w = grid.width() as usize;
    let h = grid.height() as usize;
    let total_cells = w * h;
    // The start stamp compares just the two levels (0x00429C3B). A fixed
    // deck can sit at the ground's level, so there the layer decides.
    let start_on_bridge = if start_deck.is_some() {
        start_layer == MovementLayer::Bridge || train_on_rail
    } else {
        start_height > start_cell.signed_level()
    };
    let has_tubes = resolved_terrain.is_some_and(ResolvedTerrainGrid::has_tubes);
    let has_bridges = grid.has_structural_bridges();
    let need_bridge = has_bridges || start_on_bridge || train.is_some();
    let flat_mode = !need_bridge && !has_tubes;

    let mut expanded: u32 = 0;
    let found = with_pathfind_workspace(total_cells, need_bridge, has_tubes, WIDEN, |ws| {
        if flat_mode {
            astar_search_in_workspace::<E, WIDEN, true>(
                ws,
                grid,
                start,
                start_cell,
                start_layer,
                start_height,
                start_on_bridge,
                goal,
                goal_cell,
                goal_height,
                requested_goal,
                foot_entry,
                marker_overlay,
                urgency,
                hierarchy_gate,
                resolved_terrain,
                congestion,
                train,
                progress.as_deref_mut(),
                &mut expanded,
            )
        } else {
            astar_search_in_workspace::<E, WIDEN, false>(
                ws,
                grid,
                start,
                start_cell,
                start_layer,
                start_height,
                start_on_bridge,
                goal,
                goal_cell,
                goal_height,
                requested_goal,
                foot_entry,
                marker_overlay,
                urgency,
                hierarchy_gate,
                resolved_terrain,
                congestion,
                train,
                progress.as_deref_mut(),
                &mut expanded,
            )
        }
    });
    SEARCH_STEPS.with(|steps| steps.set(steps.get() + u64::from(expanded)));
    found
}

/// Inner A* expansion loop specialized for `WIDEN` (corridor vs stock) and
/// `FLAT` (no structural bridges, no tubes, ground start, no train).
#[allow(clippy::too_many_arguments)]
fn astar_search_in_workspace<E: SearchFootEntry + ?Sized, const WIDEN: bool, const FLAT: bool>(
    ws: &mut PathfindWorkspace,
    grid: &PathGrid,
    start: (u16, u16),
    start_cell: &PathCell,
    start_layer: MovementLayer,
    start_height: i16,
    start_on_bridge: bool,
    goal: (u16, u16),
    goal_cell: &PathCell,
    goal_height: i16,
    requested_goal: (u16, u16),
    foot_entry: &E,
    marker_overlay: Option<&SearchMarkerOverlay>,
    urgency: u8,
    hierarchy_gate: Option<HierarchyGate<'_>>,
    resolved_terrain: Option<&ResolvedTerrainGrid>,
    congestion: Option<&CongestionField>,
    train: Option<TrainSearchPose>,
    mut progress: Option<&mut RouteProgress>,
    expanded: &mut u32,
) -> Result<Vec<LayeredPathStep>, PathSearchFailure> {
    let w = grid.width() as usize;
    let sqrt_table = sqrt_approx_table_ref();
    let has_tubes = !FLAT && resolved_terrain.is_some_and(ResolvedTerrainGrid::has_tubes);
    let has_bridges = !FLAT && grid.has_structural_bridges();
    let corrected_deck = |coord, cell: &PathCell| {
        if !cell.has_structural_bridge() {
            return None;
        }
        resolved_terrain?.corrected_high_bridge_deck_level(coord)
    };
    let resolve_endpoint = |coord: (u16, u16)| {
        let (x, y) = match resolved_terrain {
            Some(terrain) => {
                let index = terrain.native_fixed_cell_index(coord.0 as i16, coord.1 as i16)?;
                let (x, y) = terrain
                    .native_cell_coord(crate::map::cell_index::NativeCellIdentity::Real(index));
                (x as u16, y as u16)
            }
            None => coord,
        };
        grid.cell(x, y).map(|cell| ((x, y), cell))
    };

    let bend = if WIDEN && (FLAT || !start_on_bridge) && foot_entry.corridor_driver() {
        corner::Bend::find(grid, resolved_terrain, foot_entry, start, goal)
    } else {
        None
    };
    // A gap scan can see an alley on the far side of the very wall
    // we need to round. Prefer a continuous lane along the visible face
    // until the corner. Keep real openings and bridges in charge elsewhere.
    let passage = if WIDEN && !bend.is_some_and(|bend| bend.open_turn()) {
        foot_entry.passage(grid, start, goal)
    } else {
        None
    };
    let bend = bend.filter(|_| passage.is_none());
    let shift = if WIDEN
        && foot_entry.coordinated_departure()
        && passage.is_none()
        && bend.is_none()
        && (FLAT || !start_on_bridge)
    {
        corner::Shift::find(foot_entry, grid, resolved_terrain, start, goal)
    } else {
        None
    };
    let mut gate = hierarchy_gate.filter(|_| passage.is_none() && bend.is_none());
    let flat_gate_zones =
        hierarchy_gate.and_then(|g| g.flat_zones_for(grid.width(), grid.height()));
    let mut flat_gate_planes = gate.and_then(|g| g.flat_planes_for(grid.width(), grid.height()));
    let favor_straight = WIDEN && corridor::distance(start, goal) > corridor::POSITIONING_RADIUS;
    // IronMarshal M4b yield order: vehicle searches on a real trip
    // only, so final parking manoeuvres keep upstream behaviour.
    let yield_lane = congestion.filter(|field| {
        field.flow_pricing_on()
            && foot_entry.corridor_driver()
            && corridor::distance(start, goal) > 2 * corridor::POSITIONING_RADIUS
    });
    let direct_steps = favor_straight
        && (FLAT
            || (start_layer == MovementLayer::Ground
                && !start_cell.has_structural_bridge()
                && !goal_cell.has_structural_bridge()));
    let follow_line = direct_steps
        && passage.is_none()
        && bend.is_none()
        && shift.is_none()
        && start.0 != goal.0
        && start.1 != goal.1
        && start.0.abs_diff(goal.0) != start.1.abs_diff(goal.1);
    let unit_edges: [f32; 8] = std::array::from_fn(|direction| compass_edge_cost(1, direction));
    let unit_turn_edges: [f32; 8] = if WIDEN {
        std::array::from_fn(|direction| chop_sum_f32(unit_edges[direction], corridor::TURN_COST))
    } else {
        [0.0; 8]
    };
    let mut traffic = None;
    let mut local_traffic =
        || *traffic.get_or_insert_with(|| corridor::traffic(foot_entry, grid, start, goal));
    let mut opposing = None;
    let mut opposing_ahead =
        || *opposing.get_or_insert_with(|| corridor::opposing_ahead(foot_entry, start, goal));
    let mut beside = None;
    let mut oncoming_beside =
        || *beside.get_or_insert_with(|| corridor::oncoming_beside(foot_entry, start, goal));
    let mut refine = if WIDEN {
        hierarchy_gate
            .zip(foot_entry.corridor_window())
            .and_then(|(gate, window)| corridor::Refinement::new(gate, start, goal, window))
    } else {
        None
    };
    let far_queue =
        WIDEN && urgency != 0 && favor_straight && foot_entry.corridor_window().is_some();
    let mut partial = if WIDEN && foot_entry.bounded_search() {
        hierarchy_gate
            .zip(foot_entry.corridor_window().filter(|&window| window > 0))
            .map(|(gate, window)| corridor::Partial::new(gate, start, goal, window))
    } else {
        None
    };

    let PathfindWorkspace {
        ref mut ground,
        ref mut bridge,
        ref mut ground_g,
        ref mut bridge_g,
        ref mut open,
        ref mut corridor_open,
    } = *ws;

    let start_idx = start.1 as usize * w + start.0 as usize;
    let goal_idx = goal.1 as usize * w + goal.0 as usize;
    let mut goal_closed_g = [0.0f32; 2];

    let start_desc_height = compute_node_height(start_height, None, start_cell, [None; 2]);
    let start_descriptor = PathDescriptor::new(u32::MAX, start_desc_height);
    let spans = resolved_terrain.and_then(|t| t.bridge_spans());
    let mut span_closed = SpanClosed::new();
    if start_on_bridge && spans.is_some_and(|s| s.at_level(start, start_height).is_some()) {
        span_closed.insert((start_idx, start_height), start_descriptor);
    }
    if !FLAT && start_on_bridge {
        bridge.set(start_idx, start_descriptor);
        if has_tubes {
            bridge_g[start_idx] = 0.0;
        } else if start_idx == goal_idx {
            goal_closed_g[1] = 0.0;
        }
    } else {
        ground.set(start_idx, start_descriptor);
        if has_tubes {
            ground_g[start_idx] = 0.0;
        } else if start_idx == goal_idx {
            goal_closed_g[0] = 0.0;
        }
    }

    if !FLAT && let Some(train) = train {
        for (direction, (dx, dy)) in DIRECTION_DELTAS.iter().enumerate() {
            if !(3..=5).contains(&train.facing_octant.abs_diff(direction as u8)) {
                continue;
            }
            let neighbour = (
                start.0.wrapping_add_signed(*dx as i16),
                start.1.wrapping_add_signed(*dy as i16),
            );
            if let Some(((x, y), cell)) = resolve_endpoint(neighbour) {
                let rear_idx = usize::from(y) * w + usize::from(x);
                if start_height > cell.signed_level() + 1 {
                    bridge.set(rear_idx, PathDescriptor::UNVISITED);
                    if has_tubes {
                        bridge_g[rear_idx] = 0.0;
                    } else if rear_idx == goal_idx {
                        goal_closed_g[1] = 0.0;
                    }
                } else {
                    ground.set(rear_idx, PathDescriptor::UNVISITED);
                    if has_tubes {
                        ground_g[rear_idx] = 0.0;
                    } else if rear_idx == goal_idx {
                        goal_closed_g[0] = 0.0;
                    }
                }
            }
        }
    }

    let mut current = AStarNode {
        f_cost: if WIDEN {
            corridor::priority(0.0, start, goal, None)
        } else {
            heuristic_in(start, requested_goal, sqrt_table)
        },
        g_cost: 0.0,
        x: start.0,
        y: start.1,
        height: start_desc_height,
        layer_and_dir: AStarNode::pack_layer_and_dir(!FLAT && start_on_bridge, IN_DIR_NONE),
        deferred: 0,
    };
    let passive_unit = foot_entry.is_passive_unit();
    let interior_cells = resolved_terrain
        .filter(|terrain| terrain.width() == grid.width() && terrain.height() == grid.height())
        .and_then(ResolvedTerrainGrid::interior_cells);
    let mut approaching_bridge = None;
    let mut bridge_guide = if !FLAT {
        resolved_terrain
            .filter(|_| {
                has_bridges && foot_entry.corridor_driver() && !goal_cell.has_structural_bridge()
            })
            .map(|terrain| bridge_route::Guide::new(grid, terrain, foot_entry, goal))
    } else {
        None
    };
    let has_modifiers =
        bridge_guide.is_some() || shift.is_some() || bend.is_some() || passage.is_some();
    let wi = w as isize;
    let dir_idx_deltas: [isize; 8] = std::array::from_fn(|dir| {
        let (dx, dy) = DIRECTION_DELTAS[dir];
        dy as isize * wi + dx as isize
    });
    let reconstruct =
        |ground: &ClosedLayer, bridge: &ClosedLayer, tail: AStarNode, closed: &SpanClosed| {
            if spans.is_some() {
                return reconstruct_with_spans(
                    ground,
                    bridge,
                    start_idx,
                    start_on_bridge,
                    tail.y as usize * w + tail.x as usize,
                    tail.on_bridge(),
                    w,
                    Some((closed, start_height, tail.height)),
                );
            }
            reconstruct_path_dual(
                ground,
                bridge,
                start_idx,
                !FLAT && start_on_bridge,
                tail.y as usize * w + tail.x as usize,
                !FLAT && tail.on_bridge(),
                w,
            )
        };

    // --- Main loop ---
    let tail = 'search: loop {
        let cx = current.x;
        let cy = current.y;
        let c_idx = cy as usize * w + cx as usize;
        let (cur_cell, cur_deck) = if !FLAT && has_bridges {
            let cell = grid.cell(cx, cy).unwrap_or(&DEFAULT_BLOCKED_CELL);
            (cell, corrected_deck((cx, cy), cell))
        } else {
            (&DEFAULT_BLOCKED_CELL, None)
        };
        let on_bridge = !FLAT && current.on_bridge();

        if *expanded >= MAX_SEARCH_NODES {
            log::warn!(
                "A* search exhausted {} nodes without finding path from ({},{}) to ({},{})",
                MAX_SEARCH_NODES,
                start.0,
                start.1,
                goal.0,
                goal.1,
            );
            return Err(PathSearchFailure::CellSearchExhausted);
        }

        if (cx, cy) == goal && current.height == goal_height {
            break 'search current;
        }
        if WIDEN
            && let Some(plan) =
                refine.take_if(|plan| plan.reached_at(&current, c_idx, flat_gate_zones))
        {
            let path = reconstruct(ground, bridge, current, &span_closed);
            if plan.advances(&path) {
                return Ok(path);
            }
        }
        if WIDEN && let Some(partial) = &mut partial {
            partial.settle_at(&current, c_idx, flat_gate_zones);
        }

        let mut held = None;
        let mut deferred = 0;
        let prev_dir = current.in_dir();
        let preferred = (follow_line && !on_bridge).then(|| {
            let incoming = DIRECTION_DELTAS.get(usize::from(prev_dir)).copied();
            corridor::line_step(start, (cx, cy), goal, incoming)
        });
        let fallback_previous = if favor_straight && (w < 3 || prev_dir == IN_DIR_TUBE) {
            let layer = if on_bridge { &*bridge } else { &*ground };
            span_closed
                .get(&(c_idx, current.height))
                .copied()
                .or_else(|| layer.get(c_idx))
                .map(PathDescriptor::parent_encoded)
                .filter(|&parent| parent != u32::MAX)
                .map(|parent| decode_from(parent).0)
        } else {
            None
        };

        // --- Neighbor expansion ---
        let (mut asked, bridge_lists) = if !FLAT && has_bridges {
            expansion_neighbours(
                grid,
                ground,
                bridge,
                (cx, cy),
                current.height,
                goal,
                resolved_terrain,
            )
        } else {
            (expansion_neighbours_flat(grid, ground, (cx, cy), goal), 0)
        };
        if WIDEN && current.deferred != 0 {
            asked &= current.deferred;
            gate = None;
            flat_gate_planes = None;
        }
        let interior = interior_cells.is_some_and(|cells| cells.contains_index(c_idx));
        let mut tube = if has_tubes && (!WIDEN || current.deferred == 0) {
            resolved_terrain
                .and_then(|terrain| terrain.tube_at_cell(cx, cy))
                .and_then(|tube| resolve_endpoint(tube.exit))
                .map(|(coord, cell)| (coord, is_at_bridge_level(current.height, cell)))
        } else {
            None
        };
        loop {
            let (dir_index, (nx, ny), n_idx, neighbor_use_bridge) = if asked != 0 {
                let dir = asked.trailing_zeros() as usize;
                asked &= asked - 1;
                let (dx, dy) = DIRECTION_DELTAS[dir];
                let coord = ((i32::from(cx) + dx) as u16, (i32::from(cy) + dy) as u16);
                let n_idx = (c_idx as isize + dir_idx_deltas[dir]) as usize;
                debug_assert_eq!(n_idx, usize::from(coord.1) * w + usize::from(coord.0));
                (dir, coord, n_idx, !FLAT && (bridge_lists >> dir & 1 != 0))
            } else if !FLAT && let Some((coord, use_bridge)) = tube.take() {
                (
                    8,
                    coord,
                    usize::from(coord.1) * w + usize::from(coord.0),
                    use_bridge,
                )
            } else {
                break;
            };
            debug_assert!(
                dir_index == 8
                    || if !FLAT && has_bridges {
                        neighbour_test(
                            grid,
                            ground,
                            bridge,
                            (cx, cy),
                            dir_index,
                            current.height,
                            goal,
                            resolved_terrain,
                        ) == (true, neighbor_use_bridge)
                    } else {
                        !neighbor_use_bridge && (!ground.contains(n_idx) || n_idx == goal_idx)
                    },
                "an earlier neighbour changed the test of direction {dir_index}"
            );
            let span_step = if !FLAT && dir_index < 8 {
                spans.and_then(|s| {
                    s.step(
                        (cx, cy),
                        (nx, ny),
                        current.height,
                        [
                            cur_cell.signed_level(),
                            grid.signed_ground_level_at_index(n_idx),
                        ],
                    )
                })
            } else {
                None
            };
            let explicit_deck = matches!(span_step, Some(crate::map::bridge_spans::Step::Deck(_)));
            if explicit_deck && span_closed.contains_key(&(n_idx, current.height)) {
                continue;
            }
            let is_goal = n_idx == goal_idx;
            let closed_g = if !explicit_deck && (is_goal || (!FLAT && dir_index == 8)) {
                let closed = if !FLAT && neighbor_use_bridge {
                    bridge.contains(n_idx)
                } else {
                    ground.contains(n_idx)
                };
                if closed {
                    Some(if has_tubes {
                        if neighbor_use_bridge {
                            bridge_g[n_idx]
                        } else {
                            ground_g[n_idx]
                        }
                    } else {
                        goal_closed_g[usize::from(!FLAT && neighbor_use_bridge)]
                    })
                } else {
                    None
                }
            } else {
                None
            };
            debug_assert!(
                !interior || search_cell_allocated(resolved_terrain, (nx, ny)),
                "an interior cell's neighbour ({nx},{ny}) is allocated"
            );
            if !interior && !search_cell_allocated(resolved_terrain, (nx, ny)) {
                continue;
            }

            if let Some(gate) = gate
                && !neighbor_use_bridge
                && !match flat_gate_planes {
                    Some((zones, blockers)) => {
                        gate.marked_zones.contains(&zones[n_idx]) || blockers.at_index(n_idx) != 0
                    }
                    None => gate.allows(nx, ny),
                }
            {
                if !WIDEN {
                    continue;
                }
                if (FLAT || dir_index < 8) && !is_goal {
                    let direct = direct_steps
                        && !on_bridge
                        && preferred.map_or_else(
                            || corridor::direct_step((cx, cy), (nx, ny), goal),
                            |step| step == (nx, ny),
                        )
                        && local_traffic() != corridor::Traffic::Other;
                    if !direct {
                        deferred |= 1 << dir_index;
                        continue;
                    }
                }
            }

            if closed_g.is_some_and(|stored_g| !closed_candidate_retried(stored_g, current.g_cost))
            {
                continue;
            }

            let cost_class = if interior && (FLAT || dir_index < 8) {
                use crate::map::cell_index::NativeCellIdentity::Real;
                debug_assert_eq!(
                    resolved_terrain.and_then(|t| t.native_fixed_cell_index(nx as i16, ny as i16)),
                    Some(n_idx),
                    "interior compass neighbor index matches regular grid"
                );
                foot_entry
                    .classify_interior_step(
                        Real(c_idx),
                        Real(n_idx),
                        (cx, cy),
                        (nx, ny),
                        dir_index as i32,
                        i32::from(current.height),
                    )
                    .map_err(PathSearchFailure::CellEntryUnavailable)?
            } else {
                foot_entry
                    .classify(SearchEntryQuery {
                        from: Some((cx, cy)),
                        candidate: SearchEntryCandidate::CopiedCoord((nx, ny)),
                        direction: dir_index as i32,
                        path_height: i32::from(current.height),
                    })
                    .map_err(PathSearchFailure::CellEntryUnavailable)?
            };
            if cost_class >= 7 {
                if is_goal
                    && !passive_unit
                    && blocked_goal_height_matches(current.height, goal_height)
                {
                    if c_idx == start_idx && on_bridge == (!FLAT && start_on_bridge) {
                        return Err(PathSearchFailure::CellSearchExhausted);
                    }
                    break 'search current;
                }
                continue;
            }
            if closed_g.is_some() {
                continue;
            }

            let neighbor_height = if explicit_deck {
                current.height
            } else if FLAT || !has_bridges || span_step.is_some() {
                grid.signed_ground_level_at_index(n_idx)
            } else {
                let neighbor_cell = grid.cell(nx, ny).unwrap_or(&DEFAULT_BLOCKED_CELL);
                compute_node_height(
                    current.height,
                    Some(cur_cell),
                    neighbor_cell,
                    [cur_deck, corrected_deck((nx, ny), neighbor_cell)],
                )
            };

            let mut via = None;
            let edge = if !FLAT && dir_index == 8 {
                f32::from(cx.abs_diff(nx).max(cy.abs_diff(ny)))
            } else {
                let cost_class = if !FLAT && train.is_some() {
                    0
                } else {
                    cost_class
                };
                let turn = if !favor_straight {
                    false
                } else if prev_dir < 8 && w >= 3 {
                    dir_index != usize::from(prev_dir)
                } else if prev_dir == IN_DIR_NONE {
                    false
                } else {
                    fallback_previous.is_some_and(|prev| prev + n_idx != 2 * c_idx)
                };
                debug_assert_eq!(
                    turn,
                    favor_straight
                        && span_closed
                            .get(&(c_idx, current.height))
                            .copied()
                            .or_else(|| (if on_bridge { &*bridge } else { &*ground }).get(c_idx))
                            .map(PathDescriptor::parent_encoded)
                            .filter(|&parent| parent != u32::MAX)
                            .map(|parent| decode_from(parent).0)
                            .is_some_and(|prev| prev + n_idx != 2 * c_idx),
                    "packed incoming direction turn check diverged"
                );
                if cost_class == 0
                    && marker_overlay.is_none()
                    && !has_modifiers
                    && congestion.is_none()
                {
                    if turn {
                        unit_turn_edges[dir_index]
                    } else {
                        unit_edges[dir_index]
                    }
                } else {
                    let approach = passage.as_ref().filter(|_| !neighbor_use_bridge);
                    let advancing = cost_class == 2
                        && favor_straight
                        && passage.is_none()
                        && !on_bridge
                        && !neighbor_use_bridge
                        && corridor::distance((nx, ny), goal) < corridor::distance((cx, cy), goal);
                    let in_step = advancing
                        && (shift.is_some() || local_traffic() == corridor::Traffic::Formation);
                    let nearby_slot = || {
                        foot_entry
                            .corridor_peer((nx, ny), MovementLayer::Ground)
                            .is_some_and(|p| {
                                p != (nx, ny)
                                    && p != goal
                                    && corridor::distance(p, goal) <= corridor::POSITIONING_RADIUS
                            })
                    };
                    let converging = advancing
                        && !in_step
                        && urgency == 2
                        && corridor::distance(start, (nx, ny)) > 2
                        && nearby_slot();
                    let deck =
                        !FLAT && (on_bridge || neighbor_use_bridge) && bridge_guide.is_some();
                    let queued = cost_class == 2
                        && (deck
                            || in_step
                            || converging
                            || (bend.is_some()
                                && foot_entry
                                    .corridor_peer((nx, ny), MovementLayer::Ground)
                                    .is_some_and(|dest| {
                                        dest != (nx, ny) && corridor::distance(dest, goal) <= 12
                                    }))
                            || ((approach.is_some() || bend.is_some())
                                && passage::wait_for_traffic(urgency, c_idx == start_idx))
                            || (far_queue
                                && corridor::distance(start, (nx, ny))
                                    > corridor::POSITIONING_RADIUS));
                    let mut cost = CLASS_BASE[usize::from(cost_class)];
                    if queued {
                        if !in_step
                            && !deck
                            && bend.is_none()
                            && !approach.is_some_and(|p| p.files().is_some())
                        {
                            cost += 1;
                        }
                    } else if cost_class == 2 {
                        let list = if neighbor_use_bridge {
                            MovementLayer::Bridge
                        } else {
                            MovementLayer::Ground
                        };
                        cost *= code2_multiplier(urgency, || {
                            foot_entry.code2_chain_jams((nx, ny), list)
                        })
                        .map_err(PathSearchFailure::CellEntryUnavailable)?;
                    }

                    if !queued {
                        cost = apply_search_marker_cost(cost, marker_overlay, (nx, ny));
                        if WIDEN
                            && cost_class == 2
                            && urgency == 2
                            && (FLAT || (!start_on_bridge && !on_bridge && !neighbor_use_bridge))
                        {
                            if !FLAT
                                && has_bridges
                                && *approaching_bridge.get_or_insert_with(|| {
                                    foot_entry.corridor_driver()
                                        && Passage::bridge_ahead(grid, start, goal, passage::RADIUS)
                                })
                            {
                                if nearby_slot() {
                                    cost = cost.min(CODE2_MULT_JAM * SEARCH_MARKER_COST_MULTIPLIER);
                                }
                            } else if favor_straight
                                && corridor::moving_column(foot_entry, start, goal, (nx, ny))
                                && !oncoming_beside()
                                && !(foot_entry
                                    .code2_chain_jams((nx, ny), MovementLayer::Ground)
                                    .map_err(PathSearchFailure::CellEntryUnavailable)?
                                    && opposing_ahead())
                            {
                                cost = cost.min(2 * CODE2_MULT_JAM);
                            }
                        }
                    }
                    let mut edge = match (cost, turn) {
                        (1, false) => unit_edges[dir_index],
                        (1, true) => unit_turn_edges[dir_index],
                        (_, false) => compass_edge_cost(cost, dir_index),
                        (_, true) => {
                            chop_sum_f32(compass_edge_cost(cost, dir_index), corridor::TURN_COST)
                        }
                    };
                    if !FLAT
                        && (on_bridge || neighbor_use_bridge)
                        && let Some(guide) = &mut bridge_guide
                    {
                        let level = if on_bridge {
                            current.height
                        } else {
                            neighbor_height
                        };
                        edge +=
                            guide.cost((cx, cy), (nx, ny), on_bridge, neighbor_use_bridge, level);
                    }
                    if let Some(shift) = &shift {
                        edge += shift.cost((nx, ny));
                    }
                    if let Some(bend) = &bend
                        && !neighbor_use_bridge
                    {
                        let (turn_cost, estimate) = bend.cost((nx, ny), goal);
                        via = estimate;
                        edge += turn_cost as f32;
                    }
                    if let Some(passage) = approach {
                        let (lane_cost, estimate) = passage.approach((nx, ny));
                        via = estimate;
                        edge += lane_cost as f32;
                    }
                    if let Some(field) = congestion {
                        edge += field.edge_extra((nx, ny));
                        if let Some(field) = yield_lane {
                            edge += field.yield_extra((cx, cy), (nx, ny), start, goal);
                        }
                    }
                    edge
                }
            };
            let (g_cost, f_cost) = if WIDEN {
                let g = chop_sum_f32(edge, current.g_cost);
                let mut priority = corridor::priority(g, (nx, ny), goal, via);
                // Break equal-distance ties even across a turn. Keep the
                // paid costs, traffic penalties and approach lanes intact.
                if preferred == Some((nx, ny)) && !neighbor_use_bridge && dir_index < 8 {
                    priority -= 2.0 * corridor::TURN_COST;
                }
                (g, priority)
            } else {
                node_costs(current.g_cost, edge, (nx, ny), requested_goal, sqrt_table)
            };

            let packed = PathDescriptor::new(encode_from(c_idx, on_bridge), neighbor_height);
            if explicit_deck {
                span_closed.insert((n_idx, neighbor_height), packed);
            } else if !FLAT && neighbor_use_bridge {
                bridge.set(n_idx, packed);
                if has_tubes {
                    bridge_g[n_idx] = g_cost;
                } else if is_goal {
                    goal_closed_g[1] = g_cost;
                }
            } else {
                ground.set(n_idx, packed);
                if has_tubes {
                    ground_g[n_idx] = g_cost;
                } else if is_goal {
                    goal_closed_g[0] = g_cost;
                }
            }
            let child_in_dir = if !FLAT && dir_index == 8 {
                IN_DIR_TUBE
            } else {
                dir_index as u8
            };
            let child = AStarNode {
                f_cost,
                g_cost,
                x: nx,
                y: ny,
                height: neighbor_height,
                layer_and_dir: AStarNode::pack_layer_and_dir(neighbor_use_bridge, child_in_dir),
                deferred: 0,
            };
            if WIDEN {
                offer_child(&mut held, corridor_open, child);
            } else {
                offer_child(&mut held, open, child);
            }
            if let (Some(gate), Some(progress)) = (hierarchy_gate, progress.as_deref_mut()) {
                gate.advance(progress, (nx, ny));
            }
        }

        if WIDEN && deferred != 0 {
            corridor_open.push(corridor::boundary(current, deferred));
        }
        *expanded += 1;
        if (*expanded).is_multiple_of(PROGRESS_STRIDE) && !foot_entry.keeps_searching(*expanded) {
            if let Some(partial) = &partial
                && let Some(end) = partial.end()
            {
                let path = reconstruct(ground, bridge, end, &span_closed);
                if partial.advances(&path) {
                    return Ok(path);
                }
            }
            return Err(PathSearchFailure::Stopped);
        }
        let next = if WIDEN {
            next_node(held, corridor_open)
        } else {
            next_node(held, open)
        };
        current = next.ok_or(PathSearchFailure::CellSearchExhausted)?;
    };

    if (!WIDEN && *expanded == REFUSED_EXPANSION_COUNT) || *expanded == 0 {
        return Err(PathSearchFailure::CellSearchExhausted);
    }
    Ok(reconstruct(ground, bridge, tail, &span_closed))
}

/// `AStar_compute_edge_cost`'s class bases, the binary32 table at `0x0081870C`
/// (read at `0x00429848`, its only reader), as the integers they are.
const CLASS_BASE: [i32; 8] = [1, 1000, 1, 1, 60, 20, 8, 10_000];

/// Per-cell walkability and bridge metadata for pathfinding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathCell {
    pub ground_walkable: bool,
    pub bridge_walkable: bool,
    /// True only for cells stamped with the authoritative high-bridge structural flag.
    /// Ramp/transition cells may be bridge-walkable for A* without being structural.
    pub bridge_structural: bool,
    pub bridge_marker_0x80: bool,
    pub transition: bool,
    pub ground_level: u8,
    pub bridge_deck_level: u8,
    /// Per-cell ramp/slope index (1-20 = canonical ramp direction; 0 = cliff or no ramp).
    /// Sourced from the TMP tile `ramp_type` byte via `ResolvedTerrainCell.slope_type`.
    /// Read by the A* height-diff legality gate for diff-1 transitions.
    pub slope_type: u8,
    /// CellClass+0x116 equivalent for low bridge/tube cells.
    pub tube_index: Option<TubeId>,
    /// True when this cell has a valid tube index and final YR CellClass LandType 10.
    pub low_bridge_tube_cell: bool,
}

/// Sub-cell bits an infantryman can actually stand in.
///
/// Retail terrain objects write only sub-cells 2/3/4 into the ground occupation
/// plane, and the infantry cell-entry gate refuses the cell only when **all
/// three** are set. Any partial pattern leaves the cell enterable and the
/// sub-cell allocator picks a free slot. Stock `rulesmd.ini` gives 56 of 60
/// temperate terrain types `TemperateOccupationBits=4` (a single bit), so most
/// tree cells hold two infantry; only `=7` closes the cell.
#[cfg(any(test, feature = "test-support"))]
pub const INFANTRY_SUBCELL_MASK: u8 = 0x1C;

/// Whether a terrain object with these cell-plane bits closes the cell to infantry.
#[cfg(any(test, feature = "test-support"))]
fn terrain_object_blocks_infantry(cell_bits: u8) -> bool {
    cell_bits & INFANTRY_SUBCELL_MASK == INFANTRY_SUBCELL_MASK
}

impl PathCell {
    #[inline]
    pub fn bridge_deck_level_if_any(&self) -> Option<u8> {
        self.bridge_walkable.then_some(self.bridge_deck_level)
    }

    #[inline]
    pub fn has_structural_bridge(&self) -> bool {
        self.bridge_structural
    }

    #[inline]
    pub fn signed_level(&self) -> i16 {
        self.ground_level as i8 as i16
    }

    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn effective_cell_z_for_layer(&self, layer: MovementLayer) -> u8 {
        match layer {
            MovementLayer::Bridge => self.bridge_deck_level_if_any().unwrap_or(self.ground_level),
            MovementLayer::Ground | MovementLayer::Air | MovementLayer::Underground => {
                self.ground_level
            }
        }
    }
}

/// Default ground-only cell: walkable, no bridges, level 0.
#[cfg(any(test, feature = "test-support"))]
const DEFAULT_WALKABLE_CELL: PathCell = PathCell {
    ground_walkable: true,
    bridge_walkable: false,
    bridge_structural: false,
    bridge_marker_0x80: false,
    transition: false,
    ground_level: 0,
    bridge_deck_level: 0,
    slope_type: 0,
    tube_index: None,
    low_bridge_tube_cell: false,
};

/// Default blocked cell: not walkable, no bridges, level 0.
const DEFAULT_BLOCKED_CELL: PathCell = PathCell {
    ground_walkable: false,
    bridge_walkable: false,
    bridge_structural: false,
    bridge_marker_0x80: false,
    transition: false,
    ground_level: 0,
    bridge_deck_level: 0,
    slope_type: 0,
    tube_index: None,
    low_bridge_tube_cell: false,
};

/// Unified walkability grid for pathfinding.
///
/// Each cell stores ground walkability, bridge walkability, transition flags,
/// and height levels. A* reads only the heights and bridge flags, for its node
/// heights and closed lists; whether a cell may be entered is the Foot's
/// `+0x1AC` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathGrid {
    cells: Vec<PathCell>,
    width: u16,
    height: u16,
    /// Per-cell terrain-object sub-cell occupation, already shifted into
    /// cell-plane bits (`0x04|0x08|0x10`). Retail terrain occupation is a
    /// sub-cell mask, not a whole-cell block, and only infantry read it.
    /// Empty when the grid was not built from resolved terrain; every cell then
    /// reads 0 and infantry fall back to `ground_walkable`.
    terrain_object_cell_bits: Vec<u8>,
    /// `ground_walkable` recomputed as if the cell held no terrain object.
    /// Same emptiness rule as `terrain_object_cell_bits`.
    ground_walkable_without_terrain_object: Vec<bool>,
    /// Every cell's `ground_level` in cell order, kept by each cell writer,
    /// so sight's line of sight borrows the plane
    /// ([`Self::ground_height_grid`]) instead of copying it per reveal.
    ground_levels: Vec<u8>,
    /// Every cell's `bridge_structural`, one bit per cell in cell order (bit
    /// `index % 64` of word `index / 64`), kept beside `ground_levels`, so
    /// A* chooses a candidate's closed list from a plane that stays in the
    /// fastest caches, reading the level only for a structural cell
    /// ([`Self::selects_bridge_list_at`]).
    bridge_structural: Vec<u64>,
    /// Number of cells with `bridge_structural == true`; when 0, A* skips the
    /// bridge closed layer and structural-bridge plane completely.
    structural_bridge_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayeredPathStep {
    pub rx: u16,
    pub ry: u16,
    pub layer: MovementLayer,
    /// Accepted descriptor height, preserved through reconstruction. This is
    /// not necessarily the cell ground level or a resampled bridge layer.
    path_height: i16,
}

impl LayeredPathStep {
    /// Native `42AA90` copies this descriptor's height to its outgoing edge.
    /// Both finishing passes preserve that array even when directions compact.
    #[inline]
    pub fn path_height(self) -> i16 {
        self.path_height
    }
}

/// Shared scalar projection used during map construction and synchronous Recalc.
/// Derived path state is separate from structure occupancy and zone history.
/// `overlays` supplies the live bridge sprite a deck without bit0x100 needs.
fn project_terrain_path_cell<O: BridgeOverlayLookup>(
    cell: &crate::map::resolved_terrain::ResolvedTerrainCell,
    overlays: Option<&O>,
) -> (PathCell, u8, bool) {
    let bridge_structural = cell.bridge_facts.has_structural_bridge()
        || (cell.has_bridge_deck
            && !cell.bridge_layer.as_ref().is_some_and(|layer| {
                layer.direction == crate::map::resolved_terrain::BridgeDirection::Low
            })
            && cell.bridge_facts.family == crate::map::bridge_facts::BridgeStampFamily::None);
    // Original47E470 stamps structural side cells without giving each its own
    // overlay (bridge_constructor success25: flags0x11300, overlay-1). Raw100
    // already admits that deck; a live bridge sprite is only a legacy fallback
    // for decks that carry no bit0x100.
    let bridge_intact = cell.bridge_facts.has_structural_bridge()
        || !bridge_structural
        || overlays.is_some_and(|grid| {
            grid.has_intact_bridge_sprite(cell.rx, cell.ry, cell.bridge_facts.raw_flags)
        });
    // PathGrid is VERA's own walkability plane, with no native counterpart, so
    // it asks the cell's one land attribute (`CellClass+0xEC`) directly.
    let land = cell.land_type;
    let rock = land == LandType::Rock.as_index();
    let water = land == LandType::Water.as_index();
    let path_cell = PathCell {
        // Walkability rules (matching old PathGrid::from_resolved_terrain):
        // - Overlay blocks / terrain object blocks → blocked
        // - Intact bridge deck → walkable (overrides underlying terrain)
        // - Destroyed bridge deck → revert to underlying terrain
        // - Rock land → blocked, even on a ramp tile
        // - Water land → walkable (the mover's Can_Enter_Cell reads the land row)
        // - Everything else → use ground_walk_blocked
        ground_walkable: if cell.overlay_blocks || cell.terrain_object_blocks {
            false
        } else if bridge_structural {
            if bridge_intact {
                true
            } else {
                // Destroyed bridge: revert to underlying terrain walkability.
                !rock && !cell.ground_walk_blocked
            }
        } else if cell.bridge_walkable && cell.bridge_transition {
            // Bridgehead ramp: walkable on the ground layer regardless
            // of the TMP ramp tile's ground_walk_blocked flag. gamemd
            // gates ground entry through the mover's SpeedType/LandType
            // row and its bridge entry through Foot `0x004D9C60`, both
            // inside the class's Can_Enter_Cell.
            true
        } else if rock {
            false
        } else {
            !cell.ground_walk_blocked || water
        },
        bridge_walkable: if bridge_structural {
            cell.bridge_walkable && bridge_intact
        } else {
            cell.bridge_walkable
        },
        bridge_structural,
        bridge_marker_0x80: cell.bridge_facts.has_flag(BRIDGE_FLAG_ANCHOR_SELF),
        transition: if bridge_structural {
            cell.bridge_transition && bridge_intact
        } else {
            cell.bridge_transition
        },
        ground_level: cell.level,
        bridge_deck_level: cell.bridge_deck_level,
        slope_type: cell.slope_type,
        tube_index: cell.tube_index,
        low_bridge_tube_cell: cell.is_low_bridge_tube_cell(),
    };
    // Infantry overlay: recompute the same walkability decision with the
    // terrain object removed, so only the sub-cell mask decides.
    let walkable_without_terrain_object = if cell.overlay_blocks {
        false
    } else if bridge_structural {
        if bridge_intact {
            true
        } else {
            !rock && !(cell.base_ground_walk_blocked || cell.overlay_blocks)
        }
    } else if cell.bridge_walkable && cell.bridge_transition {
        true
    } else if rock {
        false
    } else {
        !(cell.base_ground_walk_blocked || cell.overlay_blocks) || water
    };
    (
        path_cell,
        cell.terrain_object_occupation
            .map_or(0, crate::sim::sim_geo::terrain_raw_occupation_mask),
        walkable_without_terrain_object,
    )
}

impl PathGrid {
    /// Create a new grid where all cells are ground-walkable with no bridges.
    #[cfg(any(test, feature = "test-support"))]
    pub fn new(width: u16, height: u16) -> Self {
        let size = width as usize * height as usize;
        Self::with_cells(
            vec![DEFAULT_WALKABLE_CELL; size],
            width,
            height,
            Vec::new(),
            Vec::new(),
        )
    }

    /// A grid of `cells` with the planes each cell writer keeps derived from
    /// them.
    fn with_cells(
        cells: Vec<PathCell>,
        width: u16,
        height: u16,
        terrain_object_cell_bits: Vec<u8>,
        ground_walkable_without_terrain_object: Vec<bool>,
    ) -> Self {
        let ground_levels = cells.iter().map(|cell| cell.ground_level).collect();
        let mut bridge_structural = vec![0u64; cells.len().div_ceil(64)];
        let mut structural_bridge_count = 0u32;
        for (index, cell) in cells.iter().enumerate() {
            if cell.bridge_structural {
                bridge_structural[index / 64] |= 1u64 << (index % 64);
                structural_bridge_count += 1;
            }
        }
        Self {
            cells,
            width,
            height,
            terrain_object_cell_bits,
            ground_walkable_without_terrain_object,
            ground_levels,
            bridge_structural,
            structural_bridge_count,
        }
    }

    #[inline]
    pub fn has_structural_bridges(&self) -> bool {
        debug_assert_eq!(
            self.structural_bridge_count != 0,
            self.bridge_structural.iter().any(|&w| w != 0)
        );
        self.structural_bridge_count != 0
    }

    #[inline]
    pub fn signed_ground_level_at_index(&self, index: usize) -> i16 {
        let level = self
            .ground_levels
            .get(index)
            .copied()
            .map_or(0, |byte| byte as i8 as i16);
        debug_assert_eq!(
            level,
            self.cells.get(index).map_or(0, PathCell::signed_level),
            "ground_levels plane matches PathCell"
        );
        level
    }

    /// Write the cell at `index` and the planes kept from it.
    fn store_cell(&mut self, index: usize, cell: PathCell) {
        self.ground_levels[index] = cell.ground_level;
        let bit = 1u64 << (index % 64);
        let word = &mut self.bridge_structural[index / 64];
        let was_structural = *word & bit != 0;
        if cell.bridge_structural {
            if !was_structural {
                *word |= bit;
                self.structural_bridge_count += 1;
            }
        } else if was_structural {
            *word &= !bit;
            self.structural_bridge_count -= 1;
        }
        self.cells[index] = cell;
    }

    /// Whether A* selects the bridge closed list for the cell at `index`
    /// from `path_height` ([`is_at_bridge_level`]), from the kept planes:
    /// the level is read only for a structural cell. A cell past the grid
    /// reads as the default blocked cell does.
    fn selects_bridge_list_at(
        &self,
        index: usize,
        path_height: i16,
        terrain: Option<&ResolvedTerrainGrid>,
        coord: (u16, u16),
    ) -> bool {
        let structural = self
            .bridge_structural
            .get(index / 64)
            .is_some_and(|word| word >> (index % 64) & 1 != 0);
        if structural
            && let Some(deck) = terrain.and_then(|t| t.corrected_high_bridge_deck_level(coord))
        {
            return path_height == deck;
        }
        let selected = structural
            && selects_bridge_list(path_height, (true, self.ground_levels[index] as i8 as i16));
        debug_assert_eq!(
            selected,
            self.cells
                .get(index)
                .is_some_and(|cell| is_at_bridge_level(path_height, cell)),
            "the kept planes match the cell"
        );
        selected
    }

    /// Terrain-object sub-cell occupation bits at a cell, in cell-plane form
    /// (`0x04|0x08|0x10`). Zero when the cell holds no terrain object or the
    /// grid carries no terrain-object overlay.
    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn terrain_object_cell_bits_at(&self, x: u16, y: u16) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        let idx = y as usize * self.width as usize + x as usize;
        self.terrain_object_cell_bits.get(idx).copied().unwrap_or(0)
    }

    /// Ground walkability for an infantry mover.
    ///
    /// Identical to `is_walkable` except for the terrain-object clause: retail
    /// terrain objects occupy sub-cells, so a tree or rock only closes the cell
    /// to infantry when its mask fills every functional sub-cell. Any other
    /// blocking clause (cliff, overlay, `ground_walk_blocked`, destroyed bridge)
    /// still blocks.
    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn is_walkable_for_infantry(&self, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let idx = y as usize * self.width as usize + x as usize;
        let bits = self.terrain_object_cell_bits.get(idx).copied().unwrap_or(0);
        if bits == 0 {
            return self.cells[idx].ground_walkable;
        }
        if terrain_object_blocks_infantry(bits) {
            return false;
        }
        self.ground_walkable_without_terrain_object
            .get(idx)
            .copied()
            .unwrap_or(self.cells[idx].ground_walkable)
    }

    /// Grid width accessor.
    #[inline]
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Grid height accessor.
    #[inline]
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Every cell's ground level in cell order (`y * width + x`).
    ///
    /// A derived value, not persisted simulation state:
    /// `ResolvedTerrainGrid` is the terrain-level owner and `PathGrid` is the
    /// current path/cache projection.
    pub fn ground_height_grid(&self) -> &[u8] {
        debug_assert!(
            self.cells
                .iter()
                .map(|cell| cell.ground_level)
                .eq(self.ground_levels.iter().copied()),
            "the level table matches the cells"
        );
        &self.ground_levels
    }

    /// Mark a cell as blocked (ground layer) or unblocked.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_blocked(&mut self, x: u16, y: u16, blocked: bool) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            self.cells[idx].ground_walkable = !blocked;
        }
    }

    /// Check if a cell is ground-walkable. Out-of-bounds = impassable.
    #[inline]
    pub fn is_walkable(&self, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let idx = y as usize * self.width as usize + x as usize;
        self.cells[idx].ground_walkable
    }

    /// Check if a cell is walkable on a specific movement layer.
    #[inline]
    pub fn is_walkable_on_layer(&self, x: u16, y: u16, layer: MovementLayer) -> bool {
        let Some(cell) = self.cell(x, y) else {
            return false;
        };
        match layer {
            MovementLayer::Ground => cell.ground_walkable,
            MovementLayer::Bridge => cell.bridge_walkable,
            MovementLayer::Air | MovementLayer::Underground => false,
        }
    }

    /// Check if a cell is walkable on either ground or bridge layer.
    #[inline]
    pub fn is_any_layer_walkable(&self, x: u16, y: u16) -> bool {
        if self.is_walkable(x, y) {
            return true;
        }
        self.is_walkable_on_layer(x, y, MovementLayer::Bridge)
    }

    /// Access full cell data. Returns `None` for out-of-bounds.
    #[inline]
    pub fn cell(&self, x: u16, y: u16) -> Option<&PathCell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.cells
            .get(y as usize * self.width as usize + x as usize)
    }

    /// Build from resolved terrain without a live overlay surface: a bridge
    /// deck without bit0x100 projects as collapsed.
    pub fn from_resolved_terrain(terrain: &ResolvedTerrainGrid) -> Self {
        Self::from_resolved_terrain_with_bridges(terrain, None::<&NoBridgeOverlays>)
    }

    /// Build from resolved terrain with bridge metadata.
    ///
    /// Ground walkability: water cells and bridge deck cells are kept walkable
    /// even when `ground_walk_blocked` is true; SpeedType-dependent blocking
    /// belongs to the readers' land rows (a search's Foot `+0x1AC` reads its
    /// own).
    pub fn from_resolved_terrain_with_bridges<O: BridgeOverlayLookup>(
        terrain: &ResolvedTerrainGrid,
        overlays: Option<&O>,
    ) -> Self {
        let size = terrain.width() as usize * terrain.height() as usize;
        let mut cells = vec![DEFAULT_BLOCKED_CELL; size];
        // Retail terrain occupation is a per-cell *sub-cell* mask that only the
        // infantry entry gate reads; vehicles keep the whole-cell block. These
        // two side tables carry the infantry view without changing
        // `PathCell::ground_walkable`, which every non-infantry consumer reads.
        let mut terrain_object_cell_bits = vec![0u8; size];
        let mut ground_walkable_without_terrain_object = vec![false; size];
        for cell in terrain.iter() {
            let (path_cell, bits, walkable_without_terrain_object) =
                project_terrain_path_cell(cell, overlays);
            let index = cell.ry as usize * terrain.width() as usize + cell.rx as usize;
            if let Some(slot) = cells.get_mut(index) {
                *slot = path_cell;
            }
            if let Some(slot) = terrain_object_cell_bits.get_mut(index) {
                *slot = bits;
            }
            if let Some(slot) = ground_walkable_without_terrain_object.get_mut(index) {
                *slot = walkable_without_terrain_object;
            }
        }
        Self::with_cells(
            cells,
            terrain.width(),
            terrain.height(),
            terrain_object_cell_bits,
            ground_walkable_without_terrain_object,
        )
    }

    /// Publish just one recalculated terrain cell. Existing structure presence
    /// is supplied by the world owner; unrelated cells and zone graphs stay intact.
    /// Tableless headless grids retain their documented PathCell-only fallback.
    pub fn refresh_resolved_cell<O: BridgeOverlayLookup>(
        &mut self,
        cell: &crate::map::resolved_terrain::ResolvedTerrainCell,
        overlays: Option<&O>,
        structure_blocked: bool,
    ) -> bool {
        if cell.rx >= self.width || cell.ry >= self.height {
            return false;
        }
        let index = usize::from(cell.ry) * usize::from(self.width) + usize::from(cell.rx);
        let (path_cell, bits, without_terrain) = project_terrain_path_cell(cell, overlays);
        self.store_cell(index, path_cell);
        if let Some(slot) = self.terrain_object_cell_bits.get_mut(index) {
            *slot = bits;
        }
        if let Some(slot) = self.ground_walkable_without_terrain_object.get_mut(index) {
            *slot = without_terrain;
        }
        if structure_blocked {
            self.block_structure_cell(cell.rx, cell.ry);
        }
        true
    }

    /// Read-only counterpart of the one-cell publisher. Ordinary Enter/Exit
    /// usually recomputes unchanged terrain; retain the shared grid Arc then.
    pub fn resolved_cell_is_current<O: BridgeOverlayLookup>(
        &self,
        cell: &crate::map::resolved_terrain::ResolvedTerrainCell,
        overlays: Option<&O>,
        structure_blocked: bool,
    ) -> bool {
        if cell.rx >= self.width || cell.ry >= self.height {
            return false;
        }
        let index = usize::from(cell.ry) * usize::from(self.width) + usize::from(cell.rx);
        let (mut projected, bits, mut without_terrain) = project_terrain_path_cell(cell, overlays);
        if structure_blocked {
            projected.ground_walkable = false;
            without_terrain = false;
        }
        self.cells[index] == projected
            && self
                .terrain_object_cell_bits
                .get(index)
                .is_none_or(|old| *old == bits)
            && self
                .ground_walkable_without_terrain_object
                .get(index)
                .is_none_or(|old| *old == without_terrain)
    }

    /// A marked structure closes ground movement even where terrain occupation
    /// leaves an infantry sub-cell free. Deck movement above it is independent.
    pub fn block_structure_cell(&mut self, x: u16, y: u16) {
        if x >= self.width || y >= self.height {
            return;
        }
        let index = usize::from(y) * usize::from(self.width) + usize::from(x);
        self.cells[index].ground_walkable = false;
        if let Some(slot) = self.ground_walkable_without_terrain_object.get_mut(index) {
            *slot = false;
        }
    }

    /// Compute cells whose path-relevant walkability differs between two grids.
    /// Returns `None` if grids have different dimensions (full rebuild needed).
    pub fn diff_cells(&self, other: &PathGrid) -> Option<Vec<(u16, u16)>> {
        if self.width != other.width || self.height != other.height {
            return None;
        }
        let w = self.width as usize;
        let mut changed = Vec::new();
        for (idx, (a, b)) in self.cells.iter().zip(other.cells.iter()).enumerate() {
            if a.ground_walkable != b.ground_walkable
                || a.bridge_walkable != b.bridge_walkable
                || a.bridge_structural != b.bridge_structural
                || a.bridge_marker_0x80 != b.bridge_marker_0x80
                || a.transition != b.transition
                || a.ground_level != b.ground_level
                || a.bridge_deck_level != b.bridge_deck_level
                || a.slope_type != b.slope_type
                || a.tube_index != b.tube_index
                || a.low_bridge_tube_cell != b.low_bridge_tube_cell
                || self.terrain_object_cell_bits.get(idx) != other.terrain_object_cell_bits.get(idx)
                || self.ground_walkable_without_terrain_object.get(idx)
                    != other.ground_walkable_without_terrain_object.get(idx)
            {
                changed.push(((idx % w) as u16, (idx / w) as u16));
            }
        }
        Some(changed)
    }

    /// Mark cells occupied by a building footprint as blocked (ground layer).
    /// Buildings only block the ground layer — bridge decks above are unaffected.
    /// AddOccupy/RemoveOccupy art.ini overrides are intentionally ignored here:
    /// they affect hidden occupancy counters, not the real foundation. When
    /// `has_bib` is true, the east-edge column of the foundation is left unblocked so units
    /// can drive across the bib strip — matches the original engine's HasBib
    /// relaxation in the per-cell occupant chain check (probes east neighbor;
    /// skips blocking when that neighbor isn't the same building).
    /// NumberImpassableRows is live `Can_Enter_Cell` state, not static grid data.
    pub fn block_building_movement_cells(
        &mut self,
        cell_rx: u16,
        cell_ry: u16,
        foundation: &crate::rules::foundation::Foundation,
        has_bib: bool,
    ) {
        let blocking = crate::sim::sim_geo::building_movement_blocking_cells(
            (cell_rx, cell_ry),
            foundation,
            has_bib,
        );
        for (rx, ry) in blocking {
            self.block_structure_cell(rx, ry);
        }
    }

    /// Construct from raw cell data (test helper).
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_cells(cells: Vec<PathCell>, width: u16, height: u16) -> Self {
        Self::with_cells(cells, width, height, Vec::new(), Vec::new())
    }

    /// Test-only helper: directly write a cell's bridge fields.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_cell_for_test(
        &mut self,
        x: u16,
        y: u16,
        ground_level: u8,
        bridge_walkable: bool,
        transition: bool,
    ) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            let bridge_deck_level = if bridge_walkable {
                ground_level.saturating_add(4)
            } else {
                0
            };
            self.store_cell(
                idx,
                PathCell {
                    ground_walkable: true,
                    bridge_walkable,
                    bridge_structural: bridge_walkable,
                    bridge_marker_0x80: false,
                    transition,
                    ground_level,
                    bridge_deck_level,
                    slope_type: 0,
                    tube_index: None,
                    low_bridge_tube_cell: false,
                },
            );
        }
    }

    /// Set a bridge cell with `bridge_structural`, `bridge_walkable` and
    /// `bridge_deck_level` chosen independently.
    ///
    /// `set_cell_for_test` derives `bridge_structural` from `bridge_walkable` and
    /// `bridge_deck_level` from `ground_level`, so it cannot express a cell that
    /// is structurally part of a span while its walkability permission or its
    /// stored deck value says otherwise. gamemd has no such coupling — the deck
    /// height there is terrain plus a constant gated only on the mover's own
    /// OnBridge byte (`ObjectClass::SetHeight` 0x005F5FA0) — so tests
    /// need to be able to build the decoupled state to prove the mover's height
    /// is immune to it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_bridge_cell_decoupled_for_test(
        &mut self,
        x: u16,
        y: u16,
        ground_level: u8,
        bridge_structural: bool,
        bridge_walkable: bool,
        bridge_deck_level: u8,
        transition: bool,
    ) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            self.store_cell(
                idx,
                PathCell {
                    ground_walkable: true,
                    bridge_walkable,
                    bridge_structural,
                    bridge_marker_0x80: false,
                    transition,
                    ground_level,
                    bridge_deck_level,
                    slope_type: 0,
                    tube_index: None,
                    low_bridge_tube_cell: false,
                },
            );
        }
    }
}

const IN_DIR_NONE: u8 = 8;
const IN_DIR_TUBE: u8 = 9;

/// An A* search node: being expanded, held as an expansion's cheapest child,
/// or in the open list.
#[derive(Debug, Clone, Copy)]
struct AStarNode {
    /// Binary32 total: g plus the heuristic. The open list orders by it alone.
    f_cost: f32,
    /// Binary32 cost from the start.
    g_cost: f32,
    /// Cell coordinates.
    x: u16,
    y: u16,
    /// Path height at this node — used for bridge-aware routing.
    /// Ground-only searches carry ground_level throughout.
    height: i16,
    /// Bit 0: push-time bridge layer flag.
    /// Bits 1..5: incoming compass direction (`0..8`), `IN_DIR_NONE` (8) for
    /// start, or `IN_DIR_TUBE` (9) for a tube exit. Packing this avoids
    /// reading the closed descriptor table on every expansion just for turn
    /// detection.
    layer_and_dir: u8,
    /// Untried compass directions of a corridor boundary expansion.
    /// Zero for every fresh node. Fits the spare byte after `layer_and_dir`.
    deferred: u8,
}

impl AStarNode {
    #[inline(always)]
    fn pack_layer_and_dir(on_bridge: bool, in_dir: u8) -> u8 {
        u8::from(on_bridge) | (in_dir << 1)
    }

    #[inline(always)]
    pub(super) fn on_bridge(self) -> bool {
        self.layer_and_dir & 1 != 0
    }

    #[inline(always)]
    fn in_dir(self) -> u8 {
        self.layer_and_dir >> 1
    }
}

/// The heuristic `AStar_create_node` adds: `Sqrt_Approx` (`0x004CAC40`) of
/// the cell's whole-cell offset to the goal squared and summed in 32-bit
/// integers (`0x0042A54A..0x0042A590`).
///
/// Intentionally **inadmissible** under uniform edge cost: when both dx and
/// dy are nonzero, Euclidean overestimates the true minimum path cost
/// (which is `max(dx, dy)` steps since one diagonal step covers both axes for
/// the same price). The original engine accepts this inadmissibility — A*
/// trades optimality for shorter expansion, and the resulting path geometry
/// is part of the engine's character. The table root never exceeds the exact
/// one.
///
/// The square is an integer, and `Sqrt_Approx`'s binary32 store truncates to
/// 24 significant bits while the mantissa table reads only the top 14 of
/// them, so the root comes out of the integer alone:
/// [`sqrt_approx_square_bits`](crate::util::native_x87::sqrt_approx_square_bits)
/// skips the x87 load and store the helper used to pay for every node.
#[inline]
fn heuristic_in(cell: (u16, u16), goal: (u16, u16), sqrt_table: &[u32; 16_384]) -> f32 {
    let dx = i32::from(cell.0 as i16) - i32::from(goal.0 as i16);
    let dy = i32::from(cell.1 as i16) - i32::from(goal.1 as i16);
    let squares = dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx));
    f32::from_bits(sqrt_approx_square_bits_in(squares, sqrt_table))
}

#[cfg(test)]
fn heuristic(cell: (u16, u16), goal: (u16, u16)) -> f32 {
    heuristic_in(cell, goal, sqrt_approx_table_ref())
}

fn apply_search_marker_cost(
    step_cost: i32,
    marker_overlay: Option<&SearchMarkerOverlay>,
    destination: (u16, u16),
) -> i32 {
    if marker_overlay.is_some_and(|overlay| overlay.contains(destination)) {
        step_cost * SEARCH_MARKER_COST_MULTIPLIER
    } else {
        step_cost
    }
}

/// Test receiver over a bare `PathGrid`: class 0 where the ground plane is
/// walkable, 7 elsewhere, and no threat. A* behaviour tests ask it in place of
/// a Foot; it ports no `Can_Enter_Cell`, which `world::object_entry` owns.
#[cfg(any(test, feature = "test-support"))]
pub struct WalkableEntry<'a> {
    grid: &'a PathGrid,
    cells: Option<&'a ResolvedTerrainGrid>,
}

#[cfg(any(test, feature = "test-support"))]
impl<'a> WalkableEntry<'a> {
    pub fn new(grid: &'a PathGrid) -> Self {
        Self { grid, cells: None }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl SearchFootEntry for WalkableEntry<'_> {
    fn classify(&self, query: SearchEntryQuery) -> Result<u8, String> {
        let (x, y) = match query.candidate {
            SearchEntryCandidate::CopiedCoord(coord) => coord,
            SearchEntryCandidate::RetainedNativeCell(cell) => {
                let cells = self
                    .cells
                    .ok_or("WalkableEntry without cells answers copied coordinates only")?;
                let (x, y) = cells.native_cell_coord(cell);
                (x as u16, y as u16)
            }
        };
        Ok(if self.grid.is_walkable(x, y) { 0 } else { 7 })
    }
    fn finishing_threat_coefficient(
        &self,
    ) -> Result<crate::util::native_x87::NativeF64Bits, String> {
        Ok(crate::util::native_x87::NativeF64Bits::POSITIVE_ZERO)
    }
    fn finishing_house_threat(&self, _coord: (i16, i16)) -> Result<i32, String> {
        Ok(0)
    }
    fn hierarchy_house_threat(&self, _padded_index: i32) -> Result<i32, String> {
        Ok(0)
    }
}

/// A ground search over `grid` asking [`WalkableEntry`]: the cells from
/// start to goal, both inclusive, or `None`.
#[cfg(any(test, feature = "test-support"))]
pub fn find_path(grid: &PathGrid, start: (u16, u16), goal: (u16, u16)) -> Option<Vec<(u16, u16)>> {
    let steps = astar_search(
        grid,
        start,
        MovementLayer::Ground,
        goal,
        &AStarOptions::new(&WalkableEntry::new(grid)),
    )
    .ok()?;
    Some(steps.into_iter().map(|s| (s.rx, s.ry)).collect())
}

/// A path's cells and the movement layer of each cell, index-aligned.
pub type LayeredPath = (Vec<(u16, u16)>, Vec<MovementLayer>);

#[allow(
    clippy::too_many_arguments,
    reason = "mirrors native A* pathfinder entry signature"
)]
pub fn find_layered_path_marker_with<E: SearchFootEntry + ?Sized>(
    grid: &PathGrid,
    start: (u16, u16),
    start_layer: MovementLayer,
    goal: (u16, u16),
    hierarchy: Option<(HierarchyGate<'_>, &mut RouteProgress)>,
    resolved_terrain: Option<&ResolvedTerrainGrid>,
    marker_overlay: Option<&SearchMarkerOverlay>,
    urgency: u8,
    foot_entry: &E,
    congestion: Option<&CongestionField>,
) -> Result<Vec<LayeredPathStep>, PathSearchFailure> {
    if !matches!(start_layer, MovementLayer::Ground | MovementLayer::Bridge) {
        return Err(PathSearchFailure::CellSearchExhausted);
    }
    let (hierarchy_gate, progress) = hierarchy.unzip();
    astar_search_along_route_in::<_, false>(
        grid,
        start,
        start_layer,
        goal,
        foot_entry,
        marker_overlay,
        urgency,
        hierarchy_gate,
        resolved_terrain,
        congestion,
        progress,
    )
}

#[cfg(any(test, feature = "test-support"))]
pub fn find_layered_path_marker(
    grid: &PathGrid,
    start: (u16, u16),
    start_layer: MovementLayer,
    goal: (u16, u16),
    hierarchy: Option<(HierarchyGate<'_>, &mut RouteProgress)>,
    resolved_terrain: Option<&ResolvedTerrainGrid>,
    marker_overlay: Option<&SearchMarkerOverlay>,
    facts: MoverSearchFacts<'_>,
) -> Result<Vec<LayeredPathStep>, PathSearchFailure> {
    find_layered_path_marker_with(
        grid,
        start,
        start_layer,
        goal,
        hierarchy,
        resolved_terrain,
        marker_overlay,
        facts.urgency,
        facts.foot_entry,
        None,
    )
}

// Tests extracted to core_tests.rs to stay under 400 lines.
#[cfg(all(test, tests_sim_pathfinding))]
#[path = "core_tests.rs"]
mod core_tests;

#[cfg(all(test, tests_sim_pathfinding))]
#[path = "corridor_tests.rs"]
mod corridor_tests;

#[cfg(all(test, tests_sim_pathfinding))]
#[path = "astar_entry_tests.rs"]
mod astar_entry_tests;

#[cfg(any(test, feature = "test-support"))]
impl PathGrid {
    /// Test helper: build a grid with every cell ground-walkable.
    pub fn test_all_passable(width: u16, height: u16) -> Self {
        Self::new(width, height)
    }

    /// Test helper: build a grid with every cell blocked.
    pub fn test_all_blocked(width: u16, height: u16) -> Self {
        let size = width as usize * height as usize;
        Self::with_cells(
            vec![DEFAULT_BLOCKED_CELL; size],
            width,
            height,
            Vec::new(),
            Vec::new(),
        )
    }
}
