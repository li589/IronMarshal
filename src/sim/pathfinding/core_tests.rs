//! Tests for A* pathfinding and PathGrid walkability.
//!
//! Extracted from pathfinding.rs to stay under the 400-line limit.

use super::*;
use crate::sim::pathfinding::zone_hierarchy::{MarkedZones, ZoneLevelGraph, ZoneRecord};
use crate::sim::pathfinding::zone_map::ZoneId;
use crate::sim::sim_geo::MovementLayer;

/// An expansion's cheapest child is held out of the open list; on a tie the
/// open list's root is expanded first and the held child takes its place
/// (`0x0042A1B3..0x0042A1E2`).
#[test]
fn the_held_child_gives_way_to_an_equal_open_root() {
    let node = |f_cost: f32, x: u16| AStarNode {
        f_cost,
        g_cost: 0.0,
        x,
        y: 0,
        height: 0,
        layer_and_dir: AStarNode::pack_layer_and_dir(false, IN_DIR_NONE),
        deferred: 0,
    };
    let mut open = OpenList::new(OPEN_LIST_SIZE);
    let mut held = None;
    for (x, f_cost) in [(1, 5.0), (2, 3.0), (3, 3.0)] {
        offer_child(&mut held, &mut open, node(f_cost, x));
    }
    // The first 3.0 replaced 5.0 as the held child; the second went to the
    // open list.
    assert_eq!(held.map(|n| n.x), Some(2));
    assert_eq!(next_node(held, &mut open).map(|n| n.x), Some(3));
    assert_eq!(open.pop(cheaper).map(|n| n.x), Some(2));
    // A held child cheaper than the root goes next.
    assert_eq!(
        next_node(Some(node(1.0, 4)), &mut open).map(|n| n.x),
        Some(4)
    );
}

/// An open-list node told apart by its column.
fn open_node(f_cost: f32, x: u16) -> AStarNode {
    AStarNode {
        f_cost,
        g_cost: 0.0,
        x,
        y: 0,
        height: 0,
        layer_and_dir: AStarNode::pack_layer_and_dir(false, IN_DIR_NONE),
        deferred: 0,
    }
}

/// The columns of every entry left in `open`, in the order it takes them.
fn drain_corridor_open(open: &mut QuadHeap) -> Vec<u16> {
    let mut columns = Vec::new();
    while let Some(node) = open.pop() {
        columns.push(node.x);
    }
    columns
}

/// The corridor search's open list takes the cheapest total first and equal
/// totals in the order they came in.
#[test]
fn the_corridor_open_list_takes_equal_totals_in_push_order() {
    let mut open = QuadHeap::default();
    let totals = [5.0, 3.0, 3.0, 7.0, 3.0, 1.0, 3.0, 0.0];
    for (x, f_cost) in (0..).zip(totals) {
        open.push(open_node(f_cost, x));
    }
    assert_eq!(open.first_total(), Some(0.0));
    assert_eq!(drain_corridor_open(&mut open), [7, 5, 1, 2, 4, 6, 0, 3]);
    assert_eq!(open.first_total(), None);

    // A cleared list keeps nothing and numbers its pushes afresh.
    open.push(open_node(2.0, 0));
    open.clear();
    assert!(open.pop().is_none());
    for x in 0..40 {
        open.push(open_node(1.0, x));
    }
    let in_push_order: Vec<u16> = (0..40).collect();
    assert_eq!(drain_corridor_open(&mut open), in_push_order);
}

/// Swapping the root out takes the cheapest entry and files the new one as
/// the latest push, after every equal total already waiting.
#[test]
fn swapping_the_corridor_root_files_the_entry_as_the_latest_push() {
    let mut open = QuadHeap::default();
    for (x, f_cost) in [(0, 2.0), (1, 4.0), (2, 4.0), (3, 6.0), (4, 4.0)] {
        open.push(open_node(f_cost, x));
    }
    assert_eq!(open.replace_first(open_node(4.0, 5)).x, 0);
    // A total below every waiting one becomes the root.
    assert_eq!(open.replace_first(open_node(1.0, 6)).x, 1);
    assert_eq!(open.first_total(), Some(1.0));
    open.push(open_node(4.0, 7));
    assert_eq!(drain_corridor_open(&mut open), [6, 2, 4, 5, 7, 3]);
}

/// The held child gives way to an equal root of the corridor's open list as
/// it does to the stock list's, and then waits behind every equal total
/// already there.
#[test]
fn the_held_child_gives_way_to_an_equal_corridor_root() {
    let mut open = QuadHeap::default();
    let mut held = None;
    for (x, f_cost) in [(1, 5.0), (2, 3.0), (3, 3.0)] {
        offer_child(&mut held, &mut open, open_node(f_cost, x));
    }
    assert_eq!(held.map(|n| n.x), Some(2));
    assert_eq!(next_node(held, &mut open).map(|n| n.x), Some(3));
    // A held child cheaper than the root goes next, leaving the list alone.
    assert_eq!(
        next_node(Some(open_node(1.0, 4)), &mut open).map(|n| n.x),
        Some(4)
    );
    assert_eq!(drain_corridor_open(&mut open), [2, 1]);
    assert!(next_node(None, &mut open).is_none());
}

/// Any run of pushes, takes and root swaps leaves the corridor's open list
/// in the order a sorted set of (total, push number) keys gives, whatever
/// shape the heap has reached.
#[test]
fn the_corridor_open_list_orders_as_its_sorted_keys() {
    let mut open = QuadHeap::default();
    let mut model = std::collections::BTreeSet::new();
    let mut pushes = 0u32;
    let mut state = 0x2545_F491_u32;
    for step in 0..30_000u32 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        // Sixteen totals, so equal totals are common.
        let total = (state >> 8 & 15) as f32 * 0.5;
        let x = step as u16;
        match state % 8 {
            // Push more often than take, so the heap grows deep.
            0..=3 => {
                open.push(open_node(total, x));
                model.insert((total.to_bits(), pushes, x));
                pushes += 1;
            }
            4 | 5 => {
                let expected = model.pop_first().map(|(_, _, x)| x);
                assert_eq!(open.pop().map(|node| node.x), expected, "step {step}");
            }
            _ => {
                let Some((_, _, expected)) = model.pop_first() else {
                    continue;
                };
                model.insert((total.to_bits(), pushes, x));
                pushes += 1;
                assert_eq!(
                    open.replace_first(open_node(total, x)).x,
                    expected,
                    "step {step}"
                );
            }
        }
        assert_eq!(
            open.first_total().map(f32::to_bits),
            model.first().map(|&(bits, _, _)| bits),
            "step {step}"
        );
    }
    let entries = model.len();
    assert!(entries > 1_000, "the heap reached only {entries} entries");
    let expected: Vec<u16> = model.iter().map(|&(_, _, x)| x).collect();
    assert_eq!(drain_corridor_open(&mut open), expected);
}

/// Without bridges, an expansion's closed runs ask about the same neighbours
/// as one test per direction: at every cell, on grids whose rows start at
/// many places in a closed-list word (widths 63, 64, 65 and 250 among
/// them), with the goal beside the cell in each direction, at the cell, or
/// away from it.
#[test]
fn closed_runs_ask_about_the_same_neighbours_as_tests_per_direction() {
    let mut state = 0x6C07_8965_u32;
    for (width, height) in [
        (63u16, 7u16),
        (64, 6),
        (65, 7),
        (250, 5),
        (63, 3),
        (64, 3),
        (3, 3),
        (2, 5),
        (1, 4),
    ] {
        let grid = PathGrid::new(width, height);
        let cells = usize::from(width) * usize::from(height);
        let mut ground = ClosedLayer::default();
        // Eighths of the cells closed: none, a quarter, half and all.
        for closed_eighths in [0u32, 2, 4, 8] {
            ground.begin(cells, PathDescriptor::UNVISITED);
            for index in 0..cells {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if state >> 29 < closed_eighths {
                    ground.set(index, PathDescriptor::UNVISITED);
                }
            }
            for cy in 0..height {
                for cx in 0..width {
                    let cell = (cx, cy);
                    let mut goals = vec![cell, (width - 1 - cx, 0), (cx, height + 1)];
                    for (dx, dy) in DIRECTION_DELTAS {
                        let x = cx.wrapping_add_signed(dx as i16);
                        goals.push((x, cy.wrapping_add_signed(dy as i16)));
                    }
                    for goal in goals {
                        assert_eq!(
                            expansion_neighbours_flat(&grid, &ground, cell, goal),
                            expansion_neighbours_flat_scalar(&grid, &ground, cell, goal),
                            "{width}x{height}, cell {cell:?}, goal {goal:?}, \
                             {closed_eighths}/8 closed"
                        );
                    }
                }
            }
        }
    }
}

/// Admits the goal only from one neighbour, at class 5 (base 20), and refuses
/// it from every other.
struct OneDoorGoal {
    goal: (u16, u16),
    door: (u16, u16),
}

impl SearchFootEntry for OneDoorGoal {
    fn classify(&self, query: SearchEntryQuery) -> Result<u8, String> {
        let SearchEntryCandidate::CopiedCoord(candidate) = query.candidate else {
            panic!("A* asks copied coordinates");
        };
        Ok(if candidate != self.goal {
            0
        } else if query.from == Some(self.door) {
            5
        } else {
            7
        })
    }
}

/// A closed goal is asked about again from a neighbour whose g is at least
/// 1.009 below the goal node's (`0x00429EE2..0x00429F31`). Refused there, the
/// search ends at that neighbour (`0x0042A17D`) and never expands the goal's
/// node.
#[test]
fn a_closed_goal_refused_from_a_cheaper_neighbor_ends_the_route_there() {
    let grid = PathGrid::new(3, 2);
    let entry = OneDoorGoal {
        goal: (2, 0),
        door: (1, 0),
    };
    let path = astar_search(
        &grid,
        (0, 0),
        MovementLayer::Ground,
        (2, 0),
        &AStarOptions::new(&entry),
    )
    .unwrap();
    // The goal's node came from the door at g about 21; the diagonal (1, 1)
    // is expanded first at g about 1 and finds it refused.
    assert_eq!(
        path.iter()
            .map(|step| (step.rx, step.ry))
            .collect::<Vec<_>>(),
        [(0, 0), (1, 1)]
    );
}

/// 0x00429BF3..0x00429C0A: AStar has no route for a goal in its start cell.
#[test]
fn test_find_path_same_cell_has_no_route() {
    let grid: PathGrid = PathGrid::new(10, 10);
    let path: Option<Vec<(u16, u16)>> = find_path(&grid, (5, 5), (5, 5));
    assert_eq!(path, None);
}

#[test]
fn test_layered_path_cell_bridge_helpers() {
    let bridge_cell = PathCell {
        ground_walkable: true,
        bridge_walkable: true,
        bridge_structural: false,
        bridge_marker_0x80: false,
        transition: true,
        ground_level: 1,
        bridge_deck_level: 4,
        slope_type: 0,
        tube_index: None,
        low_bridge_tube_cell: false,
    };
    assert_eq!(bridge_cell.bridge_deck_level_if_any(), Some(4));
    assert_eq!(
        bridge_cell.effective_cell_z_for_layer(MovementLayer::Bridge),
        4
    );
    assert_eq!(
        bridge_cell.effective_cell_z_for_layer(MovementLayer::Ground),
        1
    );

    let low_bridge = PathCell {
        ground_walkable: true,
        bridge_walkable: true,
        bridge_structural: false,
        bridge_marker_0x80: false,
        transition: false,
        ground_level: 2,
        bridge_deck_level: 2,
        slope_type: 0,
        tube_index: None,
        low_bridge_tube_cell: false,
    };
    assert_eq!(low_bridge.bridge_deck_level_if_any(), Some(2));
    assert_eq!(
        low_bridge.effective_cell_z_for_layer(MovementLayer::Bridge),
        2
    );
}

// Native height and list-selection goldens live in astar_entry_tests.rs; the
// class's height, bridge and tube traversal (Foot `0x004D9C60`) is compared
// with the original rows in `world::object_entry`'s `unit_entry_tests`.

#[test]
fn test_encode_decode_from_max_map() {
    // 512x512 = 262144 cells — must not collide with bridge bit (1 << 20 = 1048576)
    let encoded = encode_from(262143, true);
    let (idx, bridge) = decode_from(encoded);
    assert_eq!(idx, 262143);
    assert!(bridge);
}

// ---------------------------------------------------------------------------
// Code-2 (friendly-moving blocker) costs. `code2_multiplier` is the urgency
// rule of AStar_compute_edge_cost @ 0x00429830. The live chain and the
// original executable's controls are tested in
// `movement::foot_path::code2_chain_tests`.
// ---------------------------------------------------------------------------

/// `0x00429878..0x004299A6`: only urgency 0 asks the chain; urgency 2 routes
/// around and any other nonzero urgency jams.
#[test]
fn code2_urgency_selects_the_multiplier_and_only_zero_asks_the_chain() {
    for (urgency, jams, expected) in [
        (0, false, CODE2_MULT_CLEARING),
        (0, true, CODE2_MULT_JAM),
        (1, false, CODE2_MULT_JAM),
        (2, true, CODE2_MULT_ROUTE_AROUND),
        (3, false, CODE2_MULT_JAM),
    ] {
        let mut asked = false;
        let multiplier = code2_multiplier(urgency, || {
            asked = true;
            Ok::<_, ()>(jams)
        });
        assert_eq!(multiplier, Ok(expected), "urgency {urgency}");
        assert_eq!(asked, urgency == 0, "urgency {urgency}");
    }
}

// ---------------------------------------------------------------------------
// Search-scoped 0x40000 marker overlay tests
// Matches gamemd.exe temporary A* marker cost consumed at 0x00429830.
// ---------------------------------------------------------------------------

#[test]
fn search_marker_overlay_uses_xor_parity() {
    let mut overlay = SearchMarkerOverlay::new();
    assert!(overlay.is_empty());

    overlay.toggle((3, 1));
    assert!(overlay.contains((3, 1)));
    assert!(!overlay.is_empty());

    overlay.toggle((3, 1));
    assert!(!overlay.contains((3, 1)));
    assert!(overlay.is_empty());

    // Cells toggled in no particular order stay marked until toggled again,
    // and no other cell is, inside their range or outside it.
    for cell in [(5, 2), (1, 9), (5, 0), (300, 4), (1, 8), (5, 0)] {
        overlay.toggle(cell);
    }
    for cell in [(5, 2), (1, 9), (300, 4), (1, 8)] {
        assert!(overlay.contains(cell), "{cell:?}");
    }
    for cell in [(5, 0), (5, 1), (1, 7), (0, 9), (300, 5), (301, 0), (0, 0)] {
        assert!(!overlay.contains(cell), "{cell:?}");
    }
}

fn row_level0_graph(zones: &[ZoneId]) -> ZoneLevelGraph {
    let zone_count = zones.iter().copied().max().unwrap_or(0);
    let mut graph =
        ZoneLevelGraph::new(zone_count).with_cell_zone_ids(zones.to_vec(), zones.len() as u16, 1);
    for zone in 1..=zone_count {
        graph.set_record(ZoneRecord::new(zone, 0, 0));
    }
    graph
}

#[test]
fn astar_hierarchy_allows_off_marker_cell_with_blocker_neighbor_count() {
    let grid = PathGrid::new(3, 1);
    let route_zones = row_level0_graph(&[1, 2, 3]);
    let marked_zones = MarkedZones::from_iter([1, 3]);
    let mut blocker_counts = BlockerNeighborCounts::new(3, 1);
    blocker_counts.set_count(1, 0, 1);

    let path = astar_search(
        &grid,
        (0, 0),
        MovementLayer::Ground,
        (2, 0),
        &AStarOptions {
            hierarchy_gate: Some(HierarchyGate {
                route_zones: &route_zones,
                marked_zones: &marked_zones,
                blocker_neighbor_counts: blocker_counts.view(None),
                zone_route: &[],
            }),
            ..AStarOptions::new(&WalkableEntry::new(&grid))
        },
    )
    .expect("blocker-neighbor exception should permit the one unmarked middle zone");

    assert_eq!(
        path.iter()
            .map(|step| (step.rx, step.ry))
            .collect::<Vec<_>>(),
        vec![(0, 0), (1, 0), (2, 0)]
    );
}

// ---------------------------------------------------------------------------
// Water / naval pathfinding tests
// ---------------------------------------------------------------------------

/// The heuristic's root is the x87-stored root, bit for bit, over the
/// offsets a cell can hold: the small ones, the ones past the binary32
/// chopping boundary, and the 32-bit wrap of a far corner.
#[test]
fn the_heuristic_root_matches_the_x87_stored_root() {
    use crate::util::native_x87::{X87Chop53, sqrt_approx_f32};

    for (dx, dy) in [
        (0i32, 0i32),
        (1, 0),
        (0, 1),
        (3, 4),
        (255, 255),
        (4096, 4096),
        (32767, 32767),
        (-32768, -32768),
    ] {
        let cell = (dx as u16, dy as u16);
        let goal = (0u16, 0u16);
        let squares = dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx));
        let expected = sqrt_approx_f32(X87Chop53::load_i32(squares))
            .expect("a square is finite")
            .bits();
        assert_eq!(
            heuristic(cell, goal).to_bits(),
            expected,
            "offset {dx},{dy}"
        );
    }
}

#[test]
fn path_grid_tracks_structural_bridge_count_across_updates() {
    let mut grid = PathGrid::new(5, 5);
    assert!(!grid.has_structural_bridges());

    let idx = 2 * 5 + 2;
    let mut bridge_cell = *grid.cell(2, 2).unwrap();
    bridge_cell.bridge_structural = true;
    grid.store_cell(idx, bridge_cell);
    assert!(grid.has_structural_bridges());

    // Overwriting a structural bridge cell with another structural bridge cell
    // keeps the count balanced.
    grid.store_cell(idx, bridge_cell);
    assert!(grid.has_structural_bridges());

    // Clearing the last structural bridge cell restores the flat fast path.
    bridge_cell.bridge_structural = false;
    grid.store_cell(idx, bridge_cell);
    assert!(!grid.has_structural_bridges());
}

#[test]
fn packed_path_descriptor_round_trips_full_parent_and_height_range() {
    assert_eq!(PathDescriptor::UNVISITED.parent_encoded(), u32::MAX);
    assert_eq!(PathDescriptor::UNVISITED.height(), 0);
    for height in [-512i16, -128, -1, 0, 1, 127, 131, 135, 511] {
        let start = PathDescriptor::new(u32::MAX, height);
        assert_eq!(start.parent_encoded(), u32::MAX);
        assert_eq!(start.height(), height);
        for (idx, bridge) in [
            (0usize, false),
            (0, true),
            (12_345, false),
            (12_345, true),
            ((1 << 20) - 1, false),
            ((1 << 20) - 1, true),
        ] {
            let encoded = encode_from(idx, bridge);
            let desc = PathDescriptor::new(encoded, height);
            assert_eq!(desc.parent_encoded(), encoded);
            assert_eq!(decode_from(desc.parent_encoded()), (idx, bridge));
            assert_eq!(desc.height(), height);
        }
    }
}

#[test]
fn ironmarshal_default_config_is_upstream_identity() {
    let config = IronMarshalConfig::default();
    assert!(config.is_default());
    assert_eq!(config.fingerprint(), 0);
}

#[test]
fn ironmarshal_adaptive_faction_preset_is_the_ingame_switch() {
    let preset = IronMarshalConfig::adaptive_faction_preset();
    assert!(!preset.is_default());
    assert_ne!(preset.fingerprint(), 0);
    assert_eq!(
        IronMarshalConfig::fingerprint_for_switch(true),
        preset.fingerprint()
    );
    assert_eq!(IronMarshalConfig::fingerprint_for_switch(false), 0);
    // The preset round-trips through both mechanism states, so a
    // match that applies it reports the same fingerprint back.
    let pricing = CongestionState::from_ironmarshal_config(&preset);
    let bridge = BridgeLockState::from_ironmarshal_config(&preset).unwrap();
    let mut merged = pricing.ironmarshal_config();
    let bridge = bridge.ironmarshal_config();
    merged.bridge_lock_t_max = bridge.bridge_lock_t_max;
    merged.bridge_hold_fire = bridge.bridge_hold_fire;
    merged.bridge_setback = bridge.bridge_setback;
    merged.bridge_clear = bridge.bridge_clear;
    merged.bridge_meter = bridge.bridge_meter;
    merged.bridge_disperse = bridge.bridge_disperse;
    merged.bridge_faction = bridge.bridge_faction;
    merged.bridge_convoy = bridge.bridge_convoy;
    merged.bridge_priority = bridge.bridge_priority;
    merged.bridge_adaptive = bridge.bridge_adaptive;
    assert_eq!(merged, preset);
}

#[test]
fn ironmarshal_any_mechanism_or_parameter_changes_fingerprint() {
    let base = IronMarshalConfig::default().fingerprint();
    let variants = [
        IronMarshalConfig {
            congestion_alpha_quarters: 2,
            ..Default::default()
        },
        IronMarshalConfig {
            congestion_alpha_quarters: 1,
            ..Default::default()
        },
        IronMarshalConfig {
            yield_beta_quarters: Some(2),
            ..Default::default()
        },
        IronMarshalConfig {
            interface_period: Some(900),
            interface_hold: true,
            interface_hold_trip: 48,
            interface_hold_density: 26,
            ..Default::default()
        },
        IronMarshalConfig {
            bridge_lock_t_max: Some(1200),
            bridge_hold_fire: true,
            bridge_setback: 4,
            bridge_clear: 6,
            bridge_disperse: true,
            bridge_faction: true,
            bridge_convoy: true,
            bridge_priority: true,
            bridge_adaptive: true,
            pricing_adaptive: true,
            ..Default::default()
        },
        IronMarshalConfig {
            pricing_faction: true,
            ..Default::default()
        },
    ];
    let mut seen = std::collections::BTreeSet::new();
    for variant in variants {
        let fingerprint = variant.fingerprint();
        assert_ne!(fingerprint, base);
        assert!(seen.insert(fingerprint), "fingerprints must differ");
        assert!(variant.canonical().starts_with("ironmarshal-sim-v4;"));
    }
    // Same configuration, same fingerprint, every time.
    assert_eq!(variants[0].fingerprint(), variants[0].fingerprint());
    assert_eq!(variants[0].canonical(), variants[0].canonical());
}

#[test]
fn ironmarshal_config_round_trips_through_states() {
    let mut congestion = CongestionState::new(2);
    congestion.set_yield_beta_quarters(Some(2));
    congestion.set_interface_period(Some(900), 0);
    congestion.set_interface_hold(true);
    congestion.set_interface_hold_trip(48);
    congestion.set_interface_hold_density(26);
    congestion.set_faction(true);
    congestion.set_adaptive(true);
    let pricing = congestion.ironmarshal_config();
    let restored = CongestionState::from_ironmarshal_config(&pricing);
    assert_eq!(restored.ironmarshal_config(), pricing);

    let mut lock = BridgeLockState::new(1200);
    lock.set_hold_fire(true);
    lock.set_setback(4);
    lock.set_clear(6);
    lock.set_disperse(true);
    lock.set_faction(true);
    lock.set_convoy(true);
    lock.set_priority(true);
    lock.set_adaptive(true);
    let bridge = lock.ironmarshal_config();
    let restored = BridgeLockState::from_ironmarshal_config(&bridge).unwrap();
    assert_eq!(restored.ironmarshal_config(), bridge);
    assert!(BridgeLockState::from_ironmarshal_config(&IronMarshalConfig::default()).is_none());
}

#[test]
fn player_house_view_is_exempt_from_interface_hold() {
    // Stage 6: an active human player's per-house view never
    // batch-holds explicit move/patrol orders (the stop-twist-
    // resume patrol), while other houses keep the hold.
    let mut field = CongestionField::new(120, 120, 0);
    field.set_interface(false, 0);
    field.set_interface_hold(true);
    field.set_interface_hold_trip(48);
    field.set_interface_hold_density(26);
    field.set_faction(true);
    field.set_adaptive(true);
    field.unit_count = 300;
    // Eastbound long trip in the yielding phase: held.
    assert!(field.interface_hold_blocks((10, 10), (11, 10), (100, 10)));
    assert!(field.interface_hold_waiting((10, 10), (100, 10)));
    field.set_interface_hold_exempt(true);
    assert!(!field.interface_hold_blocks((10, 10), (11, 10), (100, 10)));
    assert!(!field.interface_hold_waiting((10, 10), (100, 10)));

    // Rebuild marks only the exempt house's view; the global
    // field (faction off / shared) never exempts.
    let mut state = CongestionState::new(0);
    state.set_interface_period(Some(900), 0);
    state.set_interface_hold(true);
    state.set_interface_hold_trip(48);
    state.set_interface_hold_density(26);
    state.set_faction(true);
    state.set_adaptive(true);
    let units = [((10, 10), Some((1, 0)), 1), ((20, 20), Some((1, 0)), 2)];
    state.rebuild(0, 120, 120, units.into_iter(), &|a, b| a == b, &|house| {
        house == 1
    });
    assert!(state.field_for(1).unwrap().interface_hold_exempt());
    assert!(!state.field_for(2).unwrap().interface_hold_exempt());
    assert!(!state.field().unwrap().interface_hold_exempt());
}

#[test]
fn owner_order_cancels_convoy_yield() {
    // 2026-12-26 semantics decision: a new owner order for a
    // yielded unit cancels the yield and exits the convoy
    // commitment; the ratchet/restore must not override it.
    let mut lock = BridgeLockState::new(1200);
    lock.set_faction(true);
    lock.set_convoy(true);
    lock.yielded.push(YieldedUnit {
        stable_id: 42,
        original_dest: (90, 50),
        yield_target: (70, 30),
        sign: 1,
        segment_bounds: (80, 47, 86, 50),
        priority: 1,
        issued_tick: 100,
    });
    lock.yielded.push(YieldedUnit {
        stable_id: 43,
        original_dest: (90, 52),
        yield_target: (70, 32),
        sign: 1,
        segment_bounds: (80, 47, 86, 50),
        priority: 1,
        issued_tick: 100,
    });
    // Cancelling a unit that is not yielded is a no-op.
    assert!(!lock.cancel_yield_for_owner_order(7));
    assert_eq!(lock.yielded.len(), 2);
    // The owner order cancels exactly that unit's yield.
    assert!(lock.cancel_yield_for_owner_order(42));
    assert_eq!(lock.yielded.len(), 1);
    assert_eq!(lock.yielded[0].stable_id, 43);
    // No restore move is issued for the cancelled unit even
    // though its segment is gone (which restores the other).
    let units = [
        ((70, 30), Some((10, 10)), 42, 0, 1, true),
        ((70, 32), Some((70, 32)), 43, 0, 1, true),
    ];
    let moves = lock.convoy_moves(200, &units, &|a, b| a == b, &|_| false);
    assert!(
        !moves.iter().any(|(id, _)| *id == 42),
        "cancelled yield must not restore over the owner order: {moves:?}"
    );
    assert!(
        moves
            .iter()
            .any(|(id, dest)| *id == 43 && *dest == (90, 52))
    );
    assert!(lock.yielded.is_empty());
}

#[test]
fn active_human_house_is_exempt_from_convoy_yield() {
    // A human player's unit waiting in an exit corridor keeps its own
    // destination; a computer house's unit is still yielded aside, and
    // an already-yielded human unit gets its original destination back.
    let (width, height) = (32u16, 32u16);
    let mut grid = super::PathGrid::new(width, height);
    for y in 10..=11 {
        for x in 4..=6 {
            grid.set_cell_for_test(x, y, 0, true, false);
        }
    }
    let mut lock = BridgeLockState::new(1200);
    lock.set_faction(true);
    lock.set_convoy(true);
    lock.refresh(100, &grid, &[], 1, &|a, b| a == b);
    assert_eq!(lock.segments.len(), 1);
    lock.segments[0].direction = 1;
    lock.yielded.push(YieldedUnit {
        stable_id: 11,
        original_dest: (90, 50),
        yield_target: (70, 30),
        sign: 1,
        segment_bounds: (4, 10, 6, 11),
        priority: 1,
        issued_tick: 100,
    });
    let units = [
        ((8, 11), Some((2, 11)), 11, 1, 1, true),
        ((8, 11), Some((2, 11)), 12, 2, 1, true),
    ];
    let moves = lock.convoy_moves(200, &units, &|a, b| a == b, &|house| house == 1);
    assert!(
        moves.iter().any(|(id, dest)| *id == 11 && *dest == (90, 50)),
        "human unit must be restored to its own destination: {moves:?}"
    );
    assert!(
        moves.iter().any(|(id, dest)| *id == 12 && *dest != (2, 11)),
        "computer unit is still yielded: {moves:?}"
    );
    assert!(lock.yielded.iter().all(|y| y.stable_id != 11));
    assert!(lock.yielded.iter().any(|y| y.stable_id == 12));
}

#[test]
fn congestion_field_diagnostics_view_reads_density_and_contact() {
    let mut field = CongestionField::new(16, 16, 2);
    field.set_faction(true);
    field.unit_count = 3;
    field.stamp((3, 3));
    field.stamp_contact((5, 5));
    assert_eq!(field.width(), 16);
    assert_eq!(field.height(), 16);
    // The centre of a single stamp carries the kernel's weight 4.
    assert_eq!(field.density_at((3, 3)), 4);
    assert_eq!(field.density_at((3, 5)), 1, "ring 2 of the kernel weighs 1");
    assert_eq!(field.density_at((12, 3)), 0, "a cleared cell stays zero");
    assert_eq!(field.density_at((16, 3)), 0, "out of field reads zero");
    assert_eq!(field.contact_at((5, 5)), 1);
    assert_eq!(
        field.contact_at((12, 12)),
        0,
        "outside the radius-6 stamp"
    );
    assert_eq!(field.contact_at((16, 16)), 0, "out of field reads zero");
    assert_eq!(field.alpha_quarters(), 2);
    assert_eq!(field.unit_count(), 3);
    assert!(field.faction_on());

    // The global snapshot never reports contact: the contact
    // stamps only exist on a faction view.
    let mut global = CongestionField::new(8, 8, 2);
    global.stamp_contact((2, 2));
    assert_eq!(global.contact_at((2, 2)), 0);
    assert!(!global.faction_on());
}

#[test]
fn bridge_lock_segment_views_report_the_state_the_overlay_draws() {
    let mut lock = BridgeLockState::new(1200);
    assert!(lock.segment_views().is_empty(), "no grid, no segments");
    assert_eq!(lock.flips(), 0);

    // Rebuild segments from a path grid with one 3x2 bridge deck
    // running east-west, and check the view fields render reads.
    let (width, height) = (12u16, 8u16);
    let mut grid = super::PathGrid::new(width, height);
    for y in 3..=4 {
        for x in 4..=6 {
            grid.set_cell_for_test(x, y, 0, true, false);
        }
    }
    // The public refresh entry: no units, so the rebuilt segment
    // reads an idle lock with nobody holding or waiting.
    lock.refresh(100, &grid, &[], 1, &|a, b| a == b);
    let views = lock.segment_views();
    assert_eq!(views.len(), 1, "one connected bridge component");
    let view = views[0];
    assert_eq!(view.bounds, (4, 3, 6, 4));
    assert!(view.axis_x, "the deck is wider than tall");
    assert_eq!(view.direction, 0, "no traffic, the lock idles");
    assert!(!view.draining);
    assert!(!view.contested);
    assert_eq!(view.holders, [0, 0]);
    assert_eq!(view.waiters, [0, 0]);
}
