//! IronMarshal Bot (M5a): a Wasm seat bot with an economy + strategic
//! skeleton. It deploys its MCV, follows a build order (power, barracks,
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
//! The decision core (`decision.rs`) is SDK-free integer logic; this
//! file is only the observation/order adapter.
#![no_std]

mod decision;

use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

use decision::Mode;
use vera20k_sdk::prelude::*;
use vera20k_sdk::{Global, NO_HANDLE, get};

// ------------------------------------------------------------ Constants

/// `RefuseReason` "cannot place".
const REASON_CANNOT_PLACE: i64 = 7;
/// `Factory.<Kind>` indices `TakeProduct` takes.
const KIND_INFANTRY: i64 = 2;
const KIND_VEHICLE: i64 = 3;
/// The dispatch key of the bot's one trigger.
const ON_REFUSED: i32 = 1;
/// A scouted start counts as reached within this many cells.
const ARRIVED: i64 = 6;
const SCOUT_TIMEOUT: i64 = 3000;
/// Visible enemy combat units within this radius of the yard are a threat.
const THREAT_RADIUS: i64 = 20;

// --------------------------------------------------------------- Memory
// Module memory is saved with the match and hashed, so plain statics are
// safe state.

fn ld(a: &AtomicI64) -> i64 {
    a.load(Relaxed)
}

fn st(a: &AtomicI64, value: i64) {
    a.store(value, Relaxed)
}

static ME: AtomicI64 = AtomicI64::new(0);
static SIDE: AtomicI64 = AtomicI64::new(-1);
static ON_MAP: AtomicI64 = AtomicI64::new(-1);
static VISITS: AtomicI64 = AtomicI64::new(0);
static DEPLOY_FRAME: AtomicI64 = AtomicI64::new(0);
static PLACE_FAILS: AtomicI64 = AtomicI64::new(0);
static MODE: AtomicI64 = AtomicI64::new(0);
static WAVE_FRAME: AtomicI64 = AtomicI64::new(-100000);
static WAVES: AtomicI64 = AtomicI64::new(0);
static SCOUT: AtomicI64 = AtomicI64::new(0);
static SCOUT_TARGET: AtomicI64 = AtomicI64::new(0);
static SCOUT_SINCE: AtomicI64 = AtomicI64::new(0);
/// Build-order entry currently being skipped after repeated queue
/// refusals (prerequisite not met yet), and until when.
static SKIP_ENTRY: AtomicI64 = AtomicI64::new(-1);
static SKIP_UNTIL: AtomicI64 = AtomicI64::new(0);
static QUEUE_TRIES: AtomicI64 = AtomicI64::new(0);
static QUEUE_ENTRY: AtomicI64 = AtomicI64::new(-1);

fn me() -> House {
    House(ld(&ME))
}

fn on_map() -> Prop {
    Prop(ld(&ON_MAP) as i32)
}

fn mode() -> Mode {
    Mode::from_code(ld(&MODE))
}

// ---------------------------------------------------------------- Sides

struct Side {
    mcv: &'static str,
    yard: &'static str,
    power: &'static str,
    barracks: &'static str,
    refinery: &'static str,
    war_factory: &'static str,
    radar: &'static str,
    lab: &'static str,
    harvester: &'static str,
    infantry: &'static str,
    vehicle: &'static str,
    vehicle2: &'static str,
    defense: &'static str,
}

const SIDES: [Side; 3] = [
    Side {
        mcv: "SMCV",
        yard: "NACNST",
        power: "NAPOWR",
        barracks: "NAHAND",
        refinery: "NAREFN",
        war_factory: "NAWEAP",
        radar: "NARADR",
        lab: "NATECH",
        harvester: "HARV",
        infantry: "E2",
        vehicle: "HTNK",
        vehicle2: "APOC",
        defense: "TESLA",
    },
    Side {
        mcv: "AMCV",
        yard: "GACNST",
        power: "GAPOWR",
        barracks: "GAPILE",
        refinery: "GAREFN",
        war_factory: "GAWEAP",
        radar: "GAAIRC",
        lab: "GATECH",
        harvester: "CMIN",
        infantry: "E1",
        vehicle: "MTNK",
        vehicle2: "SREF",
        defense: "ATESLA",
    },
    Side {
        mcv: "YAMCV",
        yard: "YACNST",
        power: "YAPOWR",
        barracks: "YABRCK",
        refinery: "YAREFN",
        war_factory: "YAWEAP",
        radar: "YAGRND",
        lab: "YATECH",
        harvester: "SMIN",
        infantry: "INIT",
        vehicle: "YTNK",
        vehicle2: "YHVR",
        defense: "YAPSYT",
    },
];

const MCV: usize = 0;
const YARD: usize = 1;
const POWER: usize = 2;
const BARRACKS: usize = 3;
const REFINERY: usize = 4;
const WAR_FACTORY: usize = 5;
const RADAR: usize = 6;
const LAB: usize = 7;
const HARVESTER: usize = 8;
const INFANTRY: usize = 9;
const VEHICLE: usize = 10;
const VEHICLE2: usize = 11;
const DEFENSE: usize = 12;
const SLOTS: usize = 13;

/// Build order: (slot, standing target). The second refinery is the
/// M5a expansion step; deeper expansion is M5b.
const BUILD_ORDER: [(usize, i64); 11] = [
    (POWER, 1),
    (BARRACKS, 1),
    (REFINERY, 1),
    (WAR_FACTORY, 1),
    (RADAR, 1),
    (DEFENSE, 2),
    (REFINERY, 2),
    (WAR_FACTORY, 2),
    (LAB, 1),
    (DEFENSE, 4),
    (POWER, 3),
];

static TYPES: [[AtomicI64; SLOTS]; 3] = [const { [const { AtomicI64::new(0) }; SLOTS] }; 3];

fn ty(slot: usize) -> TypeRef {
    let side = ld(&SIDE).max(0) as usize;
    TypeRef(ld(&TYPES[side][slot]))
}

// -------------------------------------------------------------- Searches

fn owned(house: House, ty: TypeRef) -> Techno {
    if ty.is_none() {
        return Techno(NO_HANDLE);
    }
    Techno(Find::objects().owned_by(house).of_type(ty).first())
}

fn side_of(house: House) -> Option<usize> {
    (0..SIDES.len()).find(|&side| {
        [MCV, YARD, INFANTRY, VEHICLE]
            .iter()
            .any(|&slot| !owned(house, TypeRef(ld(&TYPES[side][slot]))).is_none())
    })
}

/// Standing (on-map) count of one of the bot's types. The factory-held
/// off-map building is excluded by the OnMap filter.
fn count_standing(slot: usize) -> i64 {
    let t = ty(slot);
    if t.is_none() {
        return 0;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut total = 0i64;
    loop {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        total += count as i64;
        if next == 0 {
            break;
        }
        after = next;
    }
    total
}

fn collect(slot: usize, army: &mut [Techno], mut len: usize) -> usize {
    let t = ty(slot);
    if t.is_none() {
        return len;
    }
    let mut find = Find::objects()
        .owned_by(me())
        .of_type(t)
        .where_prop(on_map(), Op::Eq, 1);
    let mut page = [NO_HANDLE; 16];
    let mut after = 0;
    while len < army.len() {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &unit in &page[..count] {
            if len < army.len() {
                army[len] = Techno(unit);
                len += 1;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    len
}

fn army_size() -> i64 {
    count_standing(INFANTRY) + count_standing(VEHICLE) + count_standing(VEHICLE2)
}

fn distance2(a: Cell, b: Cell) -> i64 {
    let dx = i64::from(a.x()) - i64::from(b.x());
    let dy = i64::from(a.y()) - i64::from(b.y());
    dx * dx + dy * dy
}

// ----------------------------------------------------------------- Start

fn start() {
    for (side, names) in SIDES.iter().enumerate() {
        let all = [
            names.mcv,
            names.yard,
            names.power,
            names.barracks,
            names.refinery,
            names.war_factory,
            names.radar,
            names.lab,
            names.harvester,
            names.infantry,
            names.vehicle,
            names.vehicle2,
            names.defense,
        ];
        for (slot, name) in all.iter().enumerate() {
            if let Ok(found) = TypeRef::techno_type(name) {
                st(&TYPES[side][slot], found.0);
            }
        }
    }
    st(&ON_MAP, Prop::named("OnMap").map_or(-1, |p| i64::from(p.0)));
    let seat = Prop::named("SeatHouse").and_then(|prop| get(Global, prop));
    let Ok(house) = seat.map(House) else {
        log("ironmarshal: no seat");
        return;
    };
    if house.is_none() {
        log("ironmarshal: no seat");
        return;
    }
    st(&ME, house.0);
    Line::new()
        .text("ironmarshal: seated on house ")
        .num(get(house, Prop::Index).unwrap_or(-1))
        .log();
    let _ = Trigger::on(Event::ORDER_REFUSED).enqueue(ON_REFUSED).done();
}

fn on_refused(r: &EventRecord) {
    if r.house == ld(&ME)
        && r.value == Command::PlaceReadyBuilding as i64
        && r.value2 == REASON_CANNOT_PLACE
    {
        st(&PLACE_FAILS, ld(&PLACE_FAILS) + 1);
    }
}

// ---------------------------------------------------------------- Frames

/// Every 15 frames: one job a visit (build / train / strategy), so no
/// visit does all the work and the ops budget stays far from the cap.
fn tick() {
    let house = me();
    if house.is_none() || get(house, Prop::IsDefeated).unwrap_or(1) != 0 {
        return;
    }
    if ld(&SIDE) < 0 {
        match side_of(house) {
            Some(side) => {
                st(&SIDE, side as i64);
                Line::new()
                    .text("ironmarshal: side ")
                    .num(side as i64)
                    .log();
            }
            None => return,
        }
    }
    let yard = owned(house, ty(YARD));
    if yard.is_none() {
        deploy();
        return;
    }
    let Ok(yard_cell) = get(yard, Prop::Cell).map(Cell) else {
        return;
    };
    let visit = ld(&VISITS);
    st(&VISITS, visit + 1);
    match visit % 3 {
        0 => build(yard_cell),
        1 => train(),
        _ => strategy(yard_cell),
    }
}

fn deploy() {
    let frame = i64::from(frame());
    if frame - ld(&DEPLOY_FRAME) < 60 {
        return;
    }
    st(&DEPLOY_FRAME, frame);
    let mcv = owned(me(), ty(MCV));
    if !mcv.is_none() {
        let _ = me().order(&Order::deploy_mcv(&[mcv]));
        return;
    }
    // Fallback (e.g. a side whose MCV type name differs): try deploying
    // each owned vehicle; only the MCV accepts.
    let mut find =
        Find::objects()
            .owned_by(me())
            .where_prop(Prop::Category, Op::Eq, Category::Vehicle as i64);
    let mut page = [NO_HANDLE; 16];
    if let Ok((count, _)) = find.page(&mut page, 0) {
        for &raw in &page[..count] {
            let _ = me().order(&Order::deploy_mcv(&[Techno(raw)]));
        }
    }
}

// ----------------------------------------------------------------- Build

fn build(yard_cell: Cell) {
    let house = me();
    if get(house, Prop::Factory_Building_Ready).unwrap_or(0) != 0 {
        let product = TypeRef(get(house, Prop::Factory_Building_Type).unwrap_or(0));
        place(product, yard_cell);
        return;
    }
    if get(house, Prop::Factory_Building_Queued).unwrap_or(0) != 0 {
        return;
    }
    // Low power jumps the build order.
    if get(house, Prop::LowPower).unwrap_or(0) != 0 && count_standing(POWER) < 4 {
        let _ = house.order(&Order::queue_production(ty(POWER)));
        return;
    }
    let mut counts = [0i64; BUILD_ORDER.len()];
    let mut targets = [0i64; BUILD_ORDER.len()];
    for (i, &(slot, target)) in BUILD_ORDER.iter().enumerate() {
        counts[i] = count_standing(slot);
        targets[i] = target;
    }
    let frame = i64::from(frame());
    let mut entry = decision::next_build(&counts, &targets);
    // Skip an entry whose prerequisites are not met yet (queue keeps
    // being refused): try the next unsatisfied entry for a while.
    if entry == Some(ld(&SKIP_ENTRY) as usize) && frame < ld(&SKIP_UNTIL) {
        entry =
            (0..BUILD_ORDER.len()).find(|&i| i as i64 != ld(&SKIP_ENTRY) && counts[i] < targets[i]);
    }
    let Some(entry) = entry else {
        return;
    };
    let (slot, _) = BUILD_ORDER[entry];
    if house.order(&Order::queue_production(ty(slot))).is_ok() {
        st(&QUEUE_TRIES, 0);
        st(&QUEUE_ENTRY, -1);
        return;
    }
    // Refused (money or prerequisite). Money resolves itself; a long
    // refusal streak on one entry means prerequisite: skip it briefly.
    if ld(&QUEUE_ENTRY) != entry as i64 {
        st(&QUEUE_ENTRY, entry as i64);
        st(&QUEUE_TRIES, 0);
    }
    let tries = ld(&QUEUE_TRIES) + 1;
    st(&QUEUE_TRIES, tries);
    if tries >= 20 && get(house, Prop::Money).unwrap_or(0) >= 2000 {
        st(&SKIP_ENTRY, entry as i64);
        st(&SKIP_UNTIL, frame + 900);
        st(&QUEUE_TRIES, 0);
        Line::new()
            .text("ironmarshal: skipping build entry ")
            .num(entry as i64)
            .log();
    }
}

fn place(building: TypeRef, yard_cell: Cell) {
    let target = 20 + 12 * ld(&PLACE_FAILS).min(8);
    let mut find = Find::cells()
        .near(yard_cell, 14 * 256)
        .of_type(building)
        .seen_by(me())
        .where_prop(Prop::Placeable, Op::Eq, 1);
    let mut cells = [NO_HANDLE; 64];
    let mut best = NO_HANDLE;
    let mut best_score = i64::MAX;
    let mut after = 0;
    for _ in 0..8 {
        let Ok((count, next)) = find.page(&mut cells, after) else {
            break;
        };
        for &raw in &cells[..count] {
            let score = (distance2(Cell(raw), yard_cell) - target).abs();
            if score < best_score {
                best = raw;
                best_score = score;
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    if best != NO_HANDLE {
        let _ = me().order(&Order::place_ready_building(building, Cell(best)));
    }
}

// ----------------------------------------------------------------- Train

fn train() {
    let house = me();
    let army = army_size();
    // Barracks: infantry up to the cap, and only while the anti-hoard
    // rule allows combat production at all.
    if count_standing(BARRACKS) > 0 {
        if get(house, Prop::Factory_Infantry_Ready).unwrap_or(0) != 0 {
            let _ = house.order(&Order::take_product(KIND_INFANTRY));
        }
        if get(house, Prop::Factory_Infantry_Queued).unwrap_or(0) < 2
            && count_standing(INFANTRY) < decision::INFANTRY_CAP
            && decision::may_train_combat(army)
        {
            let _ = house.order(&Order::queue_production(ty(INFANTRY)));
        }
    }
    // War factory: harvesters first (economy), then combat vehicles.
    if count_standing(WAR_FACTORY) > 0 {
        if get(house, Prop::Factory_Vehicle_Ready).unwrap_or(0) != 0 {
            let _ = house.order(&Order::take_product(KIND_VEHICLE));
        }
        if get(house, Prop::Factory_Vehicle_Queued).unwrap_or(0) < 2 {
            let harvesters = count_standing(HARVESTER);
            let want = decision::harvester_target(count_standing(REFINERY));
            if harvesters < want {
                let _ = house.order(&Order::queue_production(ty(HARVESTER)));
            } else if decision::may_train_combat(army) {
                // Advanced armor once the lab stands and money allows.
                let slot = if count_standing(LAB) > 0
                    && get(house, Prop::Money).unwrap_or(0) >= 2500
                    && count_standing(VEHICLE2) < count_standing(VEHICLE)
                {
                    VEHICLE2
                } else {
                    VEHICLE
                };
                let _ = house.order(&Order::queue_production(ty(slot)));
            }
        }
    }
}

// -------------------------------------------------------------- Strategy

fn strategy(yard_cell: Cell) {
    let frame = i64::from(frame());
    let army = army_size();
    let threat = visible_threat(yard_cell);
    let since_wave = frame - ld(&WAVE_FRAME);
    let next = decision::next_mode(mode(), army, threat, since_wave >= decision::WAVE_COOLDOWN);
    if next != mode() {
        st(&MODE, next.code());
        Line::new()
            .text("ironmarshal: mode ")
            .text(next.name())
            .text(" army ")
            .num(army)
            .text(" threat ")
            .num(threat)
            .log();
    }
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: status frame ")
            .num(frame)
            .text(" mode ")
            .text(next.name())
            .text(" army ")
            .num(army)
            .text(" harvesters ")
            .num(count_standing(HARVESTER))
            .text(" refineries ")
            .num(count_standing(REFINERY))
            .text(" money ")
            .num(get(me(), Prop::Money).unwrap_or(0))
            .log();
    }
    match next {
        Mode::Defend => defend(yard_cell),
        Mode::Attack => {
            // No suicide wave with the starting escort: the economy
            // (refinery + war factory) must stand first.
            if decision::should_attack(next, army, since_wave)
                && count_standing(REFINERY) > 0
                && count_standing(WAR_FACTORY) > 0
            {
                attack_wave(yard_cell, frame);
            }
        }
        Mode::Develop => {}
    }
}

/// Visible enemy combat units near the yard (fair play: `Visible` only).
fn visible_threat(yard_cell: Cell) -> i64 {
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut threat = 0i64;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let category = get(unit, Prop::Category).unwrap_or(-1);
            if category != Category::Infantry as i64 && category != Category::Vehicle as i64 {
                continue;
            }
            if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                if distance2(cell, yard_cell) <= THREAT_RADIUS * THREAT_RADIUS {
                    threat += 1;
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    threat
}

fn collect_army(army: &mut [Techno; vera20k_sdk::ORDER_UNITS]) -> usize {
    let len = collect(VEHICLE, army, 0);
    let len = collect(VEHICLE2, army, len);
    collect(INFANTRY, army, len)
}

fn defend(yard_cell: Cell) {
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    if len == 0 {
        return;
    }
    // Fight at home: attack-move onto the yard area; visible enemies
    // there are engaged on the way.
    let _ = me().order(&Order::attack_move(&army[..len], yard_cell));
}

fn attack_wave(yard_cell: Cell, frame: i64) {
    let mut army = [Techno(NO_HANDLE); vera20k_sdk::ORDER_UNITS];
    let len = collect_army(&mut army);
    if (len as i64) < decision::ATTACK_THRESHOLD {
        return;
    }
    let reserve = decision::reserve_count(Mode::Attack, len as i64) as usize;
    let send = len - reserve.min(len);
    let target = match visible_enemy_building(yard_cell) {
        Some(cell) => {
            st(&SCOUT_TARGET, 0);
            cell
        }
        None => match scout_target(&army[..send], yard_cell, frame) {
            Some(cell) => cell,
            None => return,
        },
    };
    if me()
        .order(&Order::attack_move(&army[..send], target))
        .is_ok()
    {
        st(&WAVE_FRAME, frame);
        st(&WAVES, ld(&WAVES) + 1);
        Line::new()
            .text("ironmarshal: wave ")
            .num(ld(&WAVES))
            .text(" frame ")
            .num(frame)
            .text(" units ")
            .num(send as i64)
            .text(" reserve ")
            .num(reserve as i64)
            .text(" target ")
            .num(i64::from(target.x()))
            .text(",")
            .num(i64::from(target.y()))
            .log();
    }
}

/// Best visible enemy building by utility (nearer/weaker first).
/// Fair play: `Visible` for the bot's own viewpoint only.
fn visible_enemy_building(from: Cell) -> Option<Cell> {
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<Cell> = None;
    let mut best_utility = i64::MIN;
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        for &raw in &page[..count] {
            let building = Techno(raw);
            let Ok(cell) = get(building, Prop::Cell).map(Cell) else {
                continue;
            };
            let health = get(building, Prop::HealthPercent).unwrap_or(100);
            let utility = decision::target_utility(distance2(cell, from), health, 0);
            if utility > best_utility {
                best_utility = utility;
                best = Some(cell);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best
}

fn scout_target(army: &[Techno], own: Cell, frame: i64) -> Option<Cell> {
    let current = ld(&SCOUT_TARGET);
    if current != 0 {
        let cell = Cell(current);
        let reached = army.iter().any(|&unit| {
            get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|at| distance2(at, cell) <= ARRIVED * ARRIVED)
        });
        if !reached && frame - ld(&SCOUT_SINCE) < SCOUT_TIMEOUT {
            return Some(cell);
        }
    }
    let next = next_start(own)?;
    st(&SCOUT_TARGET, next.0);
    st(&SCOUT_SINCE, frame);
    Some(next)
}

/// Start positions are public map knowledge (waypoints 0..7).
fn next_start(own: Cell) -> Option<Cell> {
    for _ in 0..8 {
        let n = ld(&SCOUT) % 8;
        st(&SCOUT, n + 1);
        let Ok(cell) = get(Waypoint::number(n as u32), Prop::Cell).map(Cell) else {
            continue;
        };
        if distance2(cell, own) > 20 * 20 {
            return Some(cell);
        }
    }
    None
}

// ------------------------------------------------------------------ Text

struct Line {
    buf: [u8; 160],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            buf: [0; 160],
            len: 0,
        }
    }

    fn text(mut self, text: &str) -> Self {
        let mut end = text.len().min(self.buf.len() - self.len);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[self.len..self.len + end].copy_from_slice(&text.as_bytes()[..end]);
        self.len += end;
        self
    }

    fn num(self, value: i64) -> Self {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut rest = value.unsigned_abs();
        loop {
            at -= 1;
            digits[at] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        let line = if value < 0 { self.text("-") } else { self };
        line.text(core::str::from_utf8(&digits[at..]).unwrap_or("?"))
    }

    fn log(&self) {
        if let Ok(text) = core::str::from_utf8(&self.buf[..self.len]) {
            log(text);
        }
    }
}

vera20k_sdk::on_scenario_start!(start);
vera20k_sdk::on_frame!(every = 15, tick);
vera20k_sdk::on_events!(ON_REFUSED => on_refused);
