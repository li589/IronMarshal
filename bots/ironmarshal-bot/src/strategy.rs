//! Strategy layer: mode scan, enemy composition, defend and
//! attack-wave dispatch, and target selection helpers.

use crate::*;

// -------------------------------------------------------------- Strategy

pub(crate) fn strategy(yard_cell: Cell) {
    let frame = i64::from(frame());
    let army = army_size();
    // One enemy scan per visit: threat is merged into the
    // composition scan (ops throttle; the old visible_threat scan
    // duplicated 4 pages of the same query every visit).
    scan_enemy_composition(yard_cell);
    let threat = ld(&THREAT_NEAR);
    let since_wave = frame - ld(&WAVE_FRAME);
    let threshold = tier().attack_threshold(
        get(me(), Prop::Money).unwrap_or(0),
        count_standing(REFINERY),
    ) + if ld(&SIDE) == 1 { 4 } else { 0 };
    let next = decision::next_mode(
        mode(),
        army,
        threat,
        since_wave >= tier().wave_cooldown,
        threshold,
    );
    if CRISIS_ON && crisis(yard_cell, frame, army) {
        return;
    }
    if budget_left() > 400_000 {
        opening(yard_cell, frame, next);
    } else if frame < 40000 {
        gate_inc(15);
    }
    // Harvester care at 150-frame cadence is plenty for idle/stuck
    // recovery and saves a collect + per-unit reads every visit.
    if frame % 150 < 45 {
        harvester_care(yard_cell, frame);
    }
    if budget_left() > 250_000 {
        expansion_move(yard_cell, frame);
    }
    sell_blocker(frame);
    if frame > 6000 && frame % 300 < 45 && budget_left() > 400_000 {
        idle_regroup(yard_cell, frame);
    }
    if budget_left() > 300_000 {
        bridge_doctrine(yard_cell, frame, next);
        congestion_adjust(yard_cell, frame, next);
        naval_sortie(frame);
        gi_deploy(yard_cell, frame, next);
        support_standoff(yard_cell, frame);
    }
    if tier().playbook && budget_left() > 300_000 {
        superweapon(yard_cell, frame);
    }
    // Ops throttle: playbook scans are the last big spender in
    // the visit; when the frame budget is already mostly spent
    // (long-lived 4v4 seats, Death1 ops_max 460155) skip this
    // visit's rotation instead of stacking toward the hard cap.
    // Squad exit checks run again next strategy visit.
    if budget_left() > 350_000 {
        playbook(yard_cell, frame, next);
    }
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
            .text("铁帅调试 阵营")
            .text(match ld(&SIDE) {
                0 => "苏军",
                1 => "盟军",
                2 => "尤里",
                _ => "未知",
            })
            .text(" 模式")
            .text(match next {
                Mode::Defend => "防守",
                Mode::Attack => "进攻",
                Mode::Develop => "发展",
            })
            .text(" 钱")
            .num(get(me(), Prop::Money).unwrap_or(0))
            .text(" 兵力")
            .num(army)
            .text(" 建造场")
            .num(count_standing(YARD))
            .text(" 转移")
            .num(ld(&RELOCATIONS))
            .text(" 展开重试")
            .num(ld(&EXPAND_DEPLOY_TRIES))
            .text(" 波次")
            .num(ld(&WAVES))
            .text(" 威胁")
            .num(threat)
            .log();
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
            .text(" buildings pow/bar/ref/war/rad/def/lab ")
            .num(count_standing(POWER))
            .text("/")
            .num(count_standing(BARRACKS))
            .text("/")
            .num(count_standing(REFINERY))
            .text("/")
            .num(count_standing(WAR_FACTORY))
            .text("/")
            .num(count_standing(RADAR))
            .text("/")
            .num(count_standing(DEFENSE))
            .text("/")
            .num(count_standing(LAB))
            .log();
        Line::new()
            .text("ironmarshal: place ok ")
            .num(ld(&PLACE_OK))
            .text(" fail ")
            .num(ld(&PLACE_FAILS))
            .text(" nocand ")
            .num(ld(&PLACE_NOCAND))
            .text(" ready ")
            .num(get(me(), Prop::Factory_Building_Ready).unwrap_or(-9))
            .text(" queued ")
            .num(get(me(), Prop::Factory_Building_Queued).unwrap_or(-9))
            .text(" type ")
            .num(get(me(), Prop::Factory_Building_Type).unwrap_or(-9))
            .log();
        Line::new()
            .text("ironmarshal: playtest harv_recovered ")
            .num(ld(&HARV_RECOVERED))
            .text(" expansions ")
            .num(ld(&EXPANSIONS))
            .text(" yards ")
            .num(count_standing(YARD))
            .text(" exit_evals ")
            .num(ld(&EXIT_EVALS))
            .text(" exit_blocked ")
            .num(ld(&EXIT_BLOCKED))
            .text(" sold_blockers ")
            .num(ld(&SOLD_BLOCKERS))
            .text(" bridge_blows ")
            .num(ld(&BRIDGE_BLOWS))
            .text(" bridge_repairs ")
            .num(ld(&BRIDGE_REPAIRS))
            .text(" bridge_captured ")
            .num(ld(&BRIDGE_CAPTURED))
            .text(" idle_engaged ")
            .num(ld(&IDLE_ENGAGED))
            .text(" lab_q/stood ")
            .num(ld(&LAB_QUEUED))
            .text("/")
            .num(count_standing(LAB))
            .log();
        Line::new()
            .text("ironmarshal: playtest2 mf_peak ")
            .num(ld(&MF_PEAK))
            .text(" sectors ")
            .num(ld(&MF_SECTORS))
            .text(" span ")
            .num(ld(&MAP_SPAN))
            .text(" harass/dual/air ")
            .num(ld(&HARASS_COUNT))
            .text("/")
            .num(ld(&DUAL_COUNT))
            .text("/")
            .num(ld(&AIR_COUNT))
            .text(" ally_evals ")
            .num(ld(&ALLY_EVALS))
            .text(" ally_aids ")
            .num(ld(&ALLY_AIDS))
            .text(" ally_seen_max ")
            .num(ld(&ALLY_SEEN_MAX))
            .text(" ally_threat_max ")
            .num(ld(&ALLY_THREAT_MAX))
            .text(" sw_launches ")
            .num(ld(&SW_LAUNCHES))
            .text(" sw_refused ")
            .num(ld(&SW_REFUSED))
            .text(" sw_ready ")
            .num(ld(&SW_READY_SEEN))
            .text(" super1/2 ")
            .num(count_standing(SUPER1))
            .text("/")
            .num(count_standing(SUPER2))
            .text(" ally_reloc ")
            .num(ld(&ALLY_RELOC))
            .text(" congestion_detect ")
            .num(ld(&CONGESTION_DETECT))
            .text(" congestion_adjust ")
            .num(ld(&CONGESTION_ADJUST))
            .text(" congestion_recovered ")
            .num(ld(&CONGESTION_RECOVERED))
            .text(" hut_skips ")
            .num(ld(&BRIDGE_HUT_SKIPS))
            .text(" bridge_urgent ")
            .num(ld(&BRIDGE_URGENT))
            .text(" mcv_unstick ")
            .num(ld(&MCV_UNSTICK))
            .text(" intent_pub/seen/yield/join ")
            .num(ld(&INTENT_PUB))
            .text("/")
            .num(ld(&INTENT_SEEN))
            .text("/")
            .num(ld(&INTENT_YIELD))
            .text("/")
            .num(ld(&INTENT_JOIN))
            .text(" shipyard ")
            .num(count_standing(SHIPYARD))
            .text(" naval ")
            .num(count_standing(NAVAL))
            .text(" naval_sorties ")
            .num(ld(&NAVAL_SORTIES))
            .text(" anti_air ")
            .num(count_standing(ANTI_AIR))
            .text(" aircraft ")
            .num(count_standing(AIRCRAFT))
            .text(" power_margin ")
            .num(
                get(me(), Prop::PowerOutput).unwrap_or(0)
                    - get(me(), Prop::PowerDrain).unwrap_or(0),
            )
            .log();
        Line::new()
            .text("ironmarshal: opening close ")
            .num(ld(&OPEN_CLOSE))
            .text(" nearest_start ")
            .num(ld(&OPEN_NEAREST_START))
            .text(" scout ")
            .num(ld(&OPEN_SCOUT_ORDERS))
            .text("/")
            .num(ld(&OPEN_SCOUT_REACHED))
            .text(" crate ")
            .num(ld(&OPEN_CRATE_SEEN))
            .text("/")
            .num(ld(&OPEN_CRATE_DISPATCH))
            .text("/")
            .num(ld(&OPEN_CRATE_TAKEN))
            .text(" neutral ")
            .num(ld(&OPEN_NEUTRAL_SEEN))
            .text("/")
            .num(ld(&OPEN_CAPTURE_DISPATCH))
            .text("/")
            .num(ld(&OPEN_CAPTURED))
            .text(" gar ")
            .num(ld(&OPEN_GARRISON_DISPATCH))
            .text("/")
            .num(ld(&OPEN_GARRISONED))
            .text(" steal ")
            .num(ld(&OPEN_STEAL_DISPATCH))
            .text(" eng_early ")
            .num(ld(&OPEN_ENG_EARLY))
            .log();
        Line::new()
            .text("ironmarshal: combined veh/veh2/aa/support/inf/inf2/air/naval ")
            .num(count_standing(VEHICLE))
            .text("/")
            .num(count_standing(VEHICLE2))
            .text("/")
            .num(count_standing(ANTI_AIR))
            .text("/")
            .num(count_standing(SUPPORT))
            .text("/")
            .num(count_standing(INFANTRY))
            .text("/")
            .num(count_standing(INFANTRY2))
            .text("/")
            .num(count_standing(AIRCRAFT))
            .text("/")
            .num(count_standing(NAVAL) + count_standing(NAVAL2))
            .text(" queued_vehicles ")
            .num(ld(&QUEUED_VEHICLES))
            .text(" queued_aa ")
            .num(ld(&QUEUED_AA))
            .text(" veh2q/supq/blockcore ")
            .num(ld(&VEH2_QUEUED))
            .text("/")
            .num(ld(&SUPPORT_QUEUED))
            .text("/")
            .num(ld(&VEH2_BLOCK_MAINCORE))
            .text(" aa_defense ")
            .num(count_standing(AA_DEFENSE))
            .text(" yards ")
            .num(count_standing(YARD))
            .text(" mcvs ")
            .num(count_standing(MCV))
            .text(" depot ")
            .num(count_standing(DEPOT))
            .text(" zombie visits/mcv/eng ")
            .num(ld(&ZOMBIE_VISITS))
            .text("/")
            .num(ld(&ZOMBIE_MCV_QUEUED))
            .text("/")
            .num(ld(&ZOMBIE_ENG_QUEUED))
            .text(" stage2 rskip/mcvq/depotb/expt ")
            .num(ld(&REBUILD_PREREQ_SKIPS))
            .text("/")
            .num(ld(&MCV_QUEUE_CONFIRMED))
            .text(",")
            .num(ld(&MCV_QUEUE_FAILED))
            .text(",")
            .num(ld(&MCV_QUEUE_COMPLETED))
            .text("/")
            .num(ld(&DEPOT_INSURANCE_BUILT))
            .text("/")
            .num(ld(&EXPAND_SAVING_TIMEOUT))
            .text(" crisis_air/ground/destnone/reloc ")
            .num(ld(&CRISIS_AIR_EVALS))
            .text("/")
            .num(ld(&CRISIS_GROUND_EVALS))
            .text("/")
            .num(ld(&CRISIS_DEST_NONE))
            .text("/")
            .num(ld(&RELOCATIONS))
            .log();
        Line::new()
            .text("ironmarshal: region rej/abandon/min_d2 ")
            .num(ld(&REGION_REJECT))
            .text("/")
            .num(ld(&REGION_ABANDON))
            .text("/")
            .num(ld(&REGION_MIN_D2))
            .text(" def_cap/skips/frontier ")
            .num(ld(&DEF_CAP))
            .text("/")
            .num(ld(&DEF_CAP_SKIPS))
            .text("/")
            .num(ld(&DEF_FRONTIER_ANCHOR))
            .text(" aa_floor/pipe/bypass/gunskip ")
            .num(ld(&AA_FLOOR))
            .text("/")
            .num(ld(&AA_PIPELINE))
            .text("/")
            .num(ld(&AA_FLOOR_BYPASS))
            .text("/")
            .num(ld(&AA_GUN_SKIPS))
            .text(" aa_type ")
            .num(ty(ANTI_AIR).0)
            .text(" diag_pub ")
            .num(ld(&DIAG_PUB))
            .log();
        Line::new()
            .text("ironmarshal: airline evals ")
            .num(ld(&AIR_EVALS))
            .text(" block_money ")
            .num(ld(&AIR_BLOCK_MONEY))
            .text(" money_max ")
            .num(ld(&AIR_MONEY_MAX))
            .text(" queued ")
            .num(ld(&AIR_QUEUED))
            .text(" order_err ")
            .num(ld(&AIR_ORDER_ERR))
            .text(" ammo_max ")
            .num(ld(&AIR_AMMO_MAX))
            .text(" strike_block wing/intel/other/front/ammo ")
            .num(ld(&AIR_BLOCK_WING))
            .text("/")
            .num(ld(&AIR_BLOCK_INTEL))
            .text("/")
            .num(ld(&AIR_BLOCK_OTHER))
            .text("/")
            .num(ld(&AIR_BLOCK_FRONT))
            .text("/")
            .num(ld(&AIR_BLOCK_AMMO))
            .log();
        Line::new()
            .text("ironmarshal: s3gate ")
            .num(ld(&GATE_BLOCK[0]))
            .text("/")
            .num(ld(&GATE_BLOCK[1]))
            .text("/")
            .num(ld(&GATE_BLOCK[2]))
            .text(" ")
            .num(ld(&GATE_BLOCK[3]))
            .text("/")
            .num(ld(&GATE_BLOCK[4]))
            .text("/")
            .num(ld(&GATE_BLOCK[5]))
            .text(" ")
            .num(ld(&GATE_BLOCK[6]))
            .text(" ")
            .num(ld(&GATE_BLOCK[7]))
            .text(" ")
            .num(ld(&GATE_BLOCK[8]))
            .text("/")
            .num(ld(&GATE_BLOCK[9]))
            .text(" ")
            .num(ld(&GATE_BLOCK[10]))
            .text("/")
            .num(ld(&GATE_BLOCK[11]))
            .text("/")
            .num(ld(&GATE_BLOCK[12]))
            .text("/")
            .num(ld(&GATE_BLOCK[13]))
            .text(" ")
            .num(ld(&GATE_BLOCK[14]))
            .text(" ")
            .num(ld(&GATE_BLOCK[15]))
            .text(" mem rec/used/clear/hold ")
            .num(ld(&MEM_RECORDED))
            .text("/")
            .num(ld(&MEM_USED))
            .text("/")
            .num(ld(&MEM_CLEARED))
            .text("/")
            .num(ld(&MEM_HOLD))
            .text(" scout_reissue ")
            .num(ld(&SCOUT_REISSUE))
            .text(" neutral_close ")
            .num(ld(&NEUTRAL_CLOSE))
            .log();
        Line::new()
            .text("ironmarshal: engchain queued/max/task_b/n/s/resblk/gateblk/coolblk/team/houses/tcapblk/tdispblk ")
            .num(ld(&ENG_QUEUED))
            .text("/")
            .num(ld(&ENG_MAX))
            .text("/")
            .num(ld(&ENG_TASK_BRIDGE))
            .text("/")
            .num(ld(&ENG_TASK_NEUTRAL))
            .text("/")
            .num(ld(&ENG_TASK_STEAL))
            .text("/")
            .num(ld(&ENG_RESERVE_BLOCK))
            .text("/")
            .num(ld(&ENG_GATE_BLOCK))
            .text("/")
            .num(ld(&ENG_COOLDOWN_BLOCK))
            .text("/")
            .num(ld(&ENG_TEAM_SEEN))
            .text("/")
            .num(ld(&ENG_HOUSES))
            .text("/")
            .num(ld(&ENG_TEAM_CAP_BLOCK))
            .text("/")
            .num(ld(&ENG_TEAM_DISP_BLOCK))
            .log();
        Line::new()
            .text("ironmarshal: s4 type_unres/rule_redir/qref/ref_other/waveblk/waveheld/nopack/coolblk/shiprej/navalq/swq ")
            .num(ld(&TYPE_UNRESOLVED))
            .text("/")
            .num(ld(&RULE_REDIRECTS))
            .text("/")
            .num(ld(&QUEUE_REFUSED))
            .text("/")
            .num(ld(&REFUSED_OTHER))
            .text("/")
            .num(ld(&WAVE_BLOCK_CORE))
            .text("/")
            .num(ld(&WAVE_HELD))
            .text("/")
            .num(ld(&CRISIS_NOPACK))
            .text("/")
            .num(ld(&CRISIS_COOLDOWN_BLOCK))
            .text("/")
            .num(ld(&SHIPYARD_WATER_REJECTS))
            .text("/")
            .num(ld(&NAVAL_QUEUED))
            .text("/")
            .num(ld(&SW_BUILDING_QUEUED))
            .log();
        Line::new()
            .text(
                "ironmarshal: s5 shipblk_f/r/m navalcap/retreat gi_dep/undep/max standoff/supseen ",
            )
            .num(ld(&S5_SHIP_BLK_FRAME))
            .text("/")
            .num(ld(&S5_SHIP_BLK_REF))
            .text("/")
            .num(ld(&S5_SHIP_BLK_MONEY))
            .text(" ")
            .num(ld(&S5_NAVAL_CAPITAL))
            .text("/")
            .num(ld(&S5_NAVAL_RETREAT))
            .text(" ")
            .num(ld(&S5_GI_DEPLOY))
            .text("/")
            .num(ld(&S5_GI_UNDEPLOY))
            .text("/")
            .num(ld(&S5_GI_DEPLOYED_MAX))
            .text(" ")
            .num(ld(&S5_STANDOFF))
            .text("/")
            .num(ld(&S5_SUPPORT_SEEN))
            .log();
        Line::new()
            .text("ironmarshal: s6 harv_want/peak yuri_blk defskip disc thief_q/disp ")
            .num(ld(&S6_HARV_WANT))
            .text("/")
            .num(ld(&S6_HARV_PEAK))
            .text(" ")
            .num(ld(&S6_YURI_EXTRA_BLK))
            .text(" ")
            .num(ld(&S6_DEF_LEAN_SKIP))
            .text(" ")
            .num(ld(&S6_DISC_DRAIN))
            .text(" ")
            .num(ld(&S6_THIEF_Q))
            .text("/")
            .num(ld(&S6_THIEF_DISP))
            .log();
    }
    match next {
        Mode::Defend => {
            // Heavy threat: recall everything home first (defend
            // orders the whole army to the yard); micro focus-fire
            // must not veto the recall while a wave is out.
            if threat >= 8 || ld(&ENEMY_POWER_NEAR) >= 64 {
                defend(yard_cell);
            } else if budget_left() <= 350_000 || !micro(yard_cell, frame, next) {
                defend(yard_cell);
            }
        }
        Mode::Attack => {
            // No suicide wave with the starting escort: the economy
            // (refinery + war factory) must stand first, and the
            // wave needs a tank core, not an infantry headcount.
            let main_vehicles =
                count_standing(VEHICLE) + count_standing(VEHICLE2) + count_standing(SUPPORT);
            // Wave gate: Allied brutal cell launched ZERO waves --
            // main vehicles peaked at 10 (< 14 core gate) while
            // infantry inflated to 17, so Attack mode never fired
            // (Logan: attacks not active). Allied core gate 10
            // with the same 1/3 share; other sides unchanged.
            let wave_ready = if WAVE_GATE_ON && ld(&SIDE) == 1 {
                (main_vehicles >= 10 && main_vehicles * 3 >= army)
                    || decision::wave_ready_with_air(main_vehicles, army, count_standing(AIRCRAFT))
            } else {
                decision::wave_ready_with_air(main_vehicles, army, count_standing(AIRCRAFT))
            };
            // Third-site hold: after the third relocation the
            // wave left the naked site at 30841 (army26) and the
            // yard died undefended. No wave for 12000f after a
            // third-or-later arrival; the army is the defense.
            let third_hold = ld(&SIDE) == 1
                && ld(&ALLY_SEEN_MAX) == 0
                && ld(&RELOCATIONS) >= 3
                && frame - ld(&RELOCATE_ARRIVED_FRAME) < 12000;
            if !tier().should_attack(next, army, since_wave, threshold) || third_hold {
                gate_inc(10);
                st(&WAVE_HELD, ld(&WAVE_HELD) + 1);
            } else if !wave_ready
                || count_standing(REFINERY) == 0
                || count_standing(WAR_FACTORY) == 0
            {
                gate_inc(11);
                st(&WAVE_BLOCK_CORE, ld(&WAVE_BLOCK_CORE) + 1);
            }
            if tier().should_attack(next, army, since_wave, threshold)
                && !third_hold
                && wave_ready
                && count_standing(REFINERY) > 0
                && count_standing(WAR_FACTORY) > 0
            {
                attack_wave(yard_cell, frame, threshold);
            }
        }
        Mode::Develop => {}
    }
    ally_aid(frame, next);
    ally_negotiate(yard_cell, frame, next, army, threat);
    diag_publish(yard_cell, frame, next, army);
}

/// Ally negotiation over the shared intent interface
/// (`IronMarshalAllyIntent`, host-gated to allied houses):
/// publish our wave target (kind 1) or yard/rally cell (kind 2)
/// every 300 frames, read allies' intents, and act on them --
/// idle rally yields space near an ally rally cell (ore/bridge
/// deconfliction, in `idle_regroup`), and a fresh ally wave
/// target pulls an assist wave when we have a spare army and no
/// home threat (joint timing instead of piecemeal arrival).
/// Counters prove each leg ran; 1v1 has no ally and stays inert.
pub(crate) fn ally_negotiate(yard_cell: Cell, frame: i64, _next: Mode, _army: i64, _threat: i64) {
    if frame % 300 >= 45 || budget_left() <= 300_000 {
        return;
    }
    let Ok(prop) = Prop::named("IronMarshalAllyIntent") else {
        return;
    };
    // Publish: wave target while a wave is out, else the yard.
    let (kind, cell) = if frame - ld(&WAVE_FRAME) < 1800 && ld(&WAVE_TARGET_CELL) != 0 {
        (1i64, Cell(ld(&WAVE_TARGET_CELL)))
    } else {
        (2i64, yard_cell)
    };
    let packed = kind * 1_000_000 + i64::from(cell.x()) * 1000 + i64::from(cell.y());
    if set(me(), prop, packed).is_ok() {
        st(&INTENT_PUB, ld(&INTENT_PUB) + 1);
    }
    // Read allies (host returns 0 for non-allies and stale).
    let mut find =
        Find::houses()
            .seen_by(me())
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64);
    let mut page = [NO_HANDLE; 16];
    let Ok((count, _)) = find.page(&mut page, 0) else {
        return;
    };
    let mut best_kind = 0i64;
    let mut best_cell = Cell(0);
    for &raw in &page[..count] {
        if raw == me().0 {
            continue;
        }
        let value = get(House(raw), prop).unwrap_or(0);
        if value <= 0 {
            continue;
        }
        let k = value / 1_000_000;
        let c = Cell::at(((value / 1000) % 1000) as u16, (value % 1000) as u16);
        // Wave intent outranks rally intent.
        if k > best_kind || (k == 1 && best_kind == 2) {
            best_kind = k;
            best_cell = c;
        }
    }
    if best_kind == 0 {
        return;
    }
    st(&INTENT_SEEN, ld(&INTENT_SEEN) + 1);
    st(&ALLY_INTENT_KIND, best_kind);
    st(&ALLY_INTENT_CELL, best_cell.0);
    st(&ALLY_INTENT_FRAME, frame);
    // Joint timing read: an ally wave intent near our own wave
    // target counts as coordinated. Ordering an assist wave on
    // the ally target ablated badly (Death1 60000 -> 43475, all
    // seats defeated: the assist stripped home defense and fed
    // piecemeal), so negotiation informs timing, it does not
    // override the wave layer's own target choice.
    if best_kind == 1
        && ld(&WAVE_TARGET_CELL) != 0
        && frame - ld(&WAVE_FRAME) < 1800
        && distance2(best_cell, Cell(ld(&WAVE_TARGET_CELL))) <= 900
    {
        st(&INTENT_JOIN, ld(&INTENT_JOIN) + 1);
    }
    if frame % 3000 < 45 {
        Line::new()
            .text("ironmarshal: intent pub/seen/yield/join ")
            .num(ld(&INTENT_PUB))
            .text("/")
            .num(ld(&INTENT_SEEN))
            .text("/")
            .num(ld(&INTENT_YIELD))
            .text("/")
            .num(ld(&INTENT_JOIN))
            .log();
    }
}

/// Diagnostic overlay markers (`IronMarshalDiag`, host-gated
/// to allied houses like ally intent): publish decision cells
/// every 300 frames for the opt-in local overlay (I toggles,
/// U cycles the selected bot seat). Kinds: 1 wave target,
/// 2 yard, 3 relocate destination, 4 expansion destination,
/// 5 threat peak, 6 enemy intel, 7 regroup/sector, 8 mode/
/// army. Read-only bookkeeping on the host -- not saved, not
/// hashed, and publishing changes no orders.
pub(crate) fn diag_publish(yard_cell: Cell, frame: i64, mode: Mode, army: i64) {
    if frame % 300 >= 45 || budget_left() <= 300_000 {
        return;
    }
    let Ok(prop) = Prop::named("IronMarshalDiag") else {
        return;
    };
    let wave = if frame - ld(&WAVE_FRAME) < 1800 {
        ld(&WAVE_TARGET_CELL)
    } else {
        0
    };
    let markers: [(i64, Cell); 7] = [
        (1, Cell(wave)),
        (2, yard_cell),
        (3, Cell(ld(&RELOCATE_CELL))),
        (4, Cell(ld(&EXPAND_CELL))),
        (5, Cell(ld(&ENEMY_PEAK_CELL))),
        (6, Cell(ld(&INTEL_CELL))),
        (7, Cell(ld(&REGROUP_CELL))),
    ];
    for (kind, cell) in markers {
        let packed = kind * 1_000_000 + i64::from(cell.x()) * 1000 + i64::from(cell.y());
        if set(me(), prop, packed).is_ok() {
            st(&DIAG_PUB, ld(&DIAG_PUB) + 1);
        }
    }
    let mode_code = match mode {
        Mode::Develop => 0,
        Mode::Attack => 1,
        Mode::Defend => 2,
    };
    let packed = 8_000_000 + mode_code * 1000 + army.clamp(0, 511);
    if set(me(), prop, packed).is_ok() {
        st(&DIAG_PUB, ld(&DIAG_PUB) + 1);
    }
}

/// Visible enemy composition counts for counter-production
/// (fair play: `Visible` only).
pub(crate) fn scan_enemy_composition(yard_cell: Cell) {
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let (mut air, mut inf, mut veh) = (0i64, 0i64, 0i64);
    let (mut harv, mut refinery_cell) = (0i64, 0i64);
    let (mut power_near, mut power_intel, mut peak_cell, mut peak_power) = (0i64, 0i64, 0i64, 0i64);
    let mut power_total = 0i64;
    let (mut air_power_near, mut air_near) = (0i64, 0i64);
    let (mut power_far, mut air_power_far, mut air_far) = (0i64, 0i64, 0i64);
    let (mut peak_far_cell, mut peak_far_power) = (0i64, 0i64);
    let mut threat = 0i64;
    let (mut scanned, mut truncated, mut min_dist, mut near_count) = (0i64, 0i64, -1i64, 0i64);
    let mut enemy_owners = [0i64; 8];
    let mut enemy_owner_count = 0usize;
    let intel = Cell(ld(&INTEL_CELL));
    for _ in 0..4 {
        let Ok((count, next)) = find.page(&mut page, after) else {
            break;
        };
        scanned += count as i64;
        for &raw in &page[..count] {
            let unit = Techno(raw);
            let unit_type = get(unit, Prop::Type).unwrap_or(0);
            let is_harvester =
                (0..SIDES.len()).any(|side| ld(&TYPES[side][HARVESTER]) == unit_type);
            let is_refinery = (0..SIDES.len()).any(|side| ld(&TYPES[side][REFINERY]) == unit_type);
            if is_harvester {
                harv += 1;
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            if is_refinery {
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    refinery_cell = cell.0;
                }
            }
            let category = get(unit, Prop::Category).unwrap_or(-1);
            match category {
                c if c == Category::Aircraft as i64 => air += 1,
                c if c == Category::Infantry as i64 => inf += 1,
                c if c == Category::Vehicle as i64 => veh += 1,
                _ => {}
            }
            if category == Category::Infantry as i64
                || category == Category::Vehicle as i64
                || category == Category::Aircraft as i64
            {
                let cost = if unit_type > 0 {
                    get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                } else {
                    700
                };
                let hp = get(unit, Prop::HealthPercent).unwrap_or(100);
                let power = decision::unit_power(cost, hp, 100);
                power_total += power;
                if let Ok(cell) = get(unit, Prop::Cell).map(Cell) {
                    if ld(&SIDE) == 1 {
                        let d = isqrt(distance2(cell, yard_cell));
                        if min_dist < 0 || d < min_dist {
                            min_dist = d;
                        }
                        if d <= 45 {
                            near_count += 1;
                        }
                    }
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 2025 {
                        air_power_near += power;
                        air_near += 1;
                    }
                    // Crisis early warning: air groups tracked to 70
                    // cells, ground power to 45. Ground at 70 ablated
                    // bot-hardening2: staging armies counted as a
                    // crisis and seed1/13/ally1/7 relocated into
                    // death (MCV lost, buildings 5/0/0).
                    if category == Category::Aircraft as i64 && distance2(cell, yard_cell) <= 4900 {
                        air_power_far += power;
                        air_far += 1;
                    }
                    if distance2(cell, yard_cell) <= 2025 {
                        power_far += power;
                        if let Ok(owner) = get(unit, Prop::Owner) {
                            if owner > 0
                                && !enemy_owners[..enemy_owner_count].contains(&owner)
                                && enemy_owner_count < enemy_owners.len()
                            {
                                enemy_owners[enemy_owner_count] = owner;
                                enemy_owner_count += 1;
                            }
                        }
                        if power > peak_far_power {
                            peak_far_power = power;
                            peak_far_cell = cell.0;
                        }
                    }
                    if distance2(cell, yard_cell) <= 900 {
                        power_near += power;
                        if power > peak_power {
                            peak_power = power;
                            peak_cell = cell.0;
                        }
                    }
                    // Threat for Defend mode: ground combat units
                    // within 28 cells (early recall; the old 20-cell
                    // radius noticed the counterattack too late).
                    if (category == Category::Infantry as i64
                        || category == Category::Vehicle as i64)
                        && distance2(cell, yard_cell) <= 784
                    {
                        threat += 1;
                    }
                    if ld(&INTEL_CELL) != 0 && distance2(cell, intel) <= 225 {
                        power_intel += power;
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        after = next;
        if scanned >= 128 {
            truncated = 1;
        }
    }
    st(&SCAN_OBJECTS, scanned);
    st(&SCAN_TRUNCATED, truncated);
    if truncated != 0 {
        st(&SCAN_TRUNC_EVALS, ld(&SCAN_TRUNC_EVALS) + 1);
    }
    st(&ENEMY_MIN_DIST, min_dist);
    st(&ENEMY_NEAR_COUNT, near_count);
    st(&THREAT_NEAR, threat);
    if threat > 0 || power_near > 0 {
        st(&LAST_THREAT_FRAME, i64::from(frame()));
    }
    st(&ENEMY_HOUSES_NEAR, enemy_owner_count as i64);
    st(&ENEMY_POWER_NEAR, power_near);
    st(&ENEMY_AIR_POWER_NEAR, air_power_near);
    st(&ENEMY_AIR_NEAR, air_near);
    st(&ENEMY_POWER_FAR, power_far);
    st(&ENEMY_AIR_POWER_FAR, air_power_far);
    st(&ENEMY_AIR_FAR, air_far);
    if peak_far_cell != 0 {
        st(&ENEMY_PEAK_FAR_CELL, peak_far_cell);
    }
    st(&ENEMY_POWER_TOTAL, power_total);
    st(&ENEMY_POWER_INTEL, power_intel);
    if peak_cell != 0 {
        st(&ENEMY_PEAK_CELL, peak_cell);
        st(&ENEMY_PEAK_FRAME, i64::from(frame()));
    }
    st(&ENEMY_AIR, air);
    if air > 0 {
        st(&AIR_INTEL_FRAME, i64::from(frame()));
        st(&AIR_INTEL_COUNT, air);
    }
    st(&ENEMY_INF, inf);
    st(&ENEMY_VEH, veh);
    // Refinery-preferred stable intel ablated mixed (amazon
    // buildings 26->21, BayOPigs spent +6902): the moving
    // harvester proxy apparently steers waves/harass better than
    // a fixed base anchor. Keep the original cell selection;
    // decay downstream is the retained intel fix.
    if refinery_cell != 0 {
        st(&INTEL_CELL, refinery_cell);
        st(&INTEL_FRAME, i64::from(frame()));
        st(&INTEL_HARVESTERS, harv);
        st(&INTEL_REFINERY, 1);
    }
}

pub(crate) fn mem_record(cell: Cell, power: i64) {
    let frame = i64::from(frame());
    let mut oldest = 0usize;
    for i in 0..24 {
        if ld(&MEM_CELL[i]) != 0 && distance2(Cell(ld(&MEM_CELL[i])), cell) <= 36 {
            st(&MEM_FRAME[i], frame);
            st(&MEM_POWER[i], power);
            return;
        }
        if ld(&MEM_FRAME[i]) < ld(&MEM_FRAME[oldest]) {
            oldest = i;
        }
    }
    st(&MEM_CELL[oldest], cell.0);
    st(&MEM_FRAME[oldest], frame);
    st(&MEM_POWER[oldest], power);
    st(&MEM_RECORDED, ld(&MEM_RECORDED) + 1);
}
pub(crate) fn mem_target(frame: i64) -> Option<Cell> {
    if !STAGE3_MEM_ON {
        return None;
    }
    let mut best: Option<Cell> = None;
    let mut best_power = -1i64;
    for i in 0..24 {
        let age = frame - ld(&MEM_FRAME[i]);
        if ld(&MEM_CELL[i]) == 0 || age > 5400 {
            if ld(&MEM_CELL[i]) != 0 && age > 5400 {
                st(&MEM_CELL[i], 0);
                st(&MEM_CLEARED, ld(&MEM_CLEARED) + 1);
            }
            continue;
        }
        if ld(&MEM_POWER[i]) > best_power {
            best_power = ld(&MEM_POWER[i]);
            best = Some(Cell(ld(&MEM_CELL[i])));
        }
    }
    best
}
pub(crate) fn mem_power_near(target: Cell, frame: i64) -> i64 {
    if !STAGE3_MEM_ON {
        return 0;
    }
    let mut sum = 0i64;
    for i in 0..24 {
        let age = frame - ld(&MEM_FRAME[i]);
        if ld(&MEM_CELL[i]) != 0 && age <= 5400 && distance2(Cell(ld(&MEM_CELL[i])), target) <= 625
        {
            sum += ld(&MEM_POWER[i]) * (5400 - age.max(0)) / 5400;
        }
    }
    sum
}
pub(crate) fn collect_army(army: &mut [Techno; 96]) -> usize {
    let len = collect(VEHICLE, army, 0);
    let len = collect(VEHICLE2, army, len);
    let len = collect(ANTI_AIR, army, len);
    let len = collect(SUPPORT, army, len);
    let len = collect(INFANTRY, army, len);
    let mut len = collect(INFANTRY2, army, len);
    // Opening scouts stay on their fog-probe legs instead of being
    // recalled by defend/wave orders (frame < 9000 only).
    if i64::from(frame()) < if SCOUT_EXT_ON { 27000 } else { 18000 } || ld(&OPEN_CRATE_UNIT) != 0 {
        let mut write = 0;
        for read in 0..len {
            if !is_open_scout(army[read]) && army[read].0 != ld(&OPEN_CRATE_UNIT) {
                army[write] = army[read];
                write += 1;
            }
        }
        len = write;
    }
    len
}

/// Playtest idle/rally care: produced units idle at the factory
/// exit, often parked on the ore field strangling harvesters,
/// and idle guards do not engage enemies at their feet. Every
/// 450 frames, home-area idle combat units attack-move to a
/// rally ring offset chosen away from refineries (stage4 peak-chase
/// ablated: idle units attack-moving a fresh enemy peak Death1
/// 53815 -> 43017, waves 0 -- reserve chased and died); an idle unit
/// with enemies on top of it attack-moves its own cell.
pub(crate) fn idle_regroup(yard_cell: Cell, frame: i64) {
    let mut refs = [Techno(NO_HANDLE); 8];
    let rlen = collect(REFINERY, &mut refs, 0);
    let offsets = [
        (12i64, 0i64),
        (-12, 0),
        (0, 12),
        (0, -12),
        (12, 12),
        (-12, -12),
    ];
    let mut rally = yard_cell;
    let mut best = i64::MIN;
    for (dx, dy) in offsets {
        let cell = Cell::at(
            (i64::from(yard_cell.x()) + dx).clamp(2, 249) as u16,
            (i64::from(yard_cell.y()) + dy).clamp(2, 249) as u16,
        );
        let mut score = distance2(cell, yard_cell);
        // Ally negotiation yield: do not rally on top of an
        // ally's published rally/yard cell (ore and bridge-head
        // space belongs to whoever claimed it first).
        if ld(&ALLY_INTENT_KIND) == 2 && frame - ld(&ALLY_INTENT_FRAME) < 900 {
            let ally_cell = Cell(ld(&ALLY_INTENT_CELL));
            if distance2(cell, ally_cell) < 100 {
                score = score.min(distance2(cell, ally_cell));
                st(&INTENT_YIELD, ld(&INTENT_YIELD) + 1);
            }
        }
        for &r in &refs[..rlen] {
            if let Ok(rc) = get(r, Prop::Cell).map(Cell) {
                score = score.min(distance2(cell, rc));
            }
        }
        if score > best {
            best = score;
            rally = cell;
        }
    }
    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    let mut moved = 0i64;
    let mut engaged = 0i64;
    for &unit in &army[..len] {
        if is_retreating(unit, frame)
            || is_hero_squad(unit)
            || is_open_scout(unit)
            || in_squad(&HARASS, unit)
            || in_squad(&DUAL, unit)
            || in_squad(&AMBUSH, unit)
        {
            continue;
        }
        let mission = get(unit, Prop::Mission).unwrap_or(-1);
        let idle_mission = mission == Mission::Guard as i64
            || mission == Mission::AreaGuard as i64
            || mission == Mission::Stop as i64;
        // Idle engage: a unit that finished its attack-move and
        // stands still with enemies at its feet is not in a
        // guard mission, so the old filter skipped it (Logan:
        // troops stand still while the enemy attacks). Not-moving
        // units may engage; rally regroup stays guard-only.
        if !idle_mission && !(IDLE_ENGAGE_ON && get(unit, Prop::Moving).unwrap_or(1) == 0) {
            if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
                gate_inc(8);
            }
            continue;
        }
        let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
            continue;
        };
        if distance2(cell, yard_cell) > 2025 {
            if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
                gate_inc(9);
            }
            continue; // front-line idle is the wave's business
        }
        if get(unit, Prop::NearbyEnemyCount).unwrap_or(0) > 0 {
            let _ = me().order(&Order::attack_move(&[unit], cell));
            engaged += 1;
            st(&IDLE_ENGAGED, ld(&IDLE_ENGAGED) + 1);
        } else if idle_mission && frame % 900 < 45 && distance2(cell, rally) > 225 {
            let _ = me().order(&Order::attack_move(&[unit], rally));
            moved += 1;
        }
    }
    if moved + engaged > 0 {
        Line::new()
            .text("ironmarshal: idle regroup moved ")
            .num(moved)
            .text(" engaged ")
            .num(engaged)
            .log();
    }
}

pub(crate) fn defend(yard_cell: Cell) {
    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    let frame = i64::from(frame());
    let mut keep = [Techno(NO_HANDLE); 96];
    let mut keep_len = 0usize;
    for &unit in &army[..len] {
        if is_retreating(unit, frame) || in_squad(&AMBUSH, unit) || is_hero_squad(unit) {
            continue;
        }
        // Multi-front: side lines are not recalled by a routine
        // defend order (that collapsed every second front); only a
        // heavy threat (>=12 near) pulls them home.
        if ld(&THREAT_NEAR) < 12 && (in_squad(&HARASS, unit) || in_squad(&DUAL, unit)) {
            continue;
        }
        if ld(&WEIJIU_SINCE) > 0
            && get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, yard_cell) > 900)
        {
            continue;
        }
        // Stage4 advantage read: a light probe (below the heavy
        // recall line threat >= 8 / power >= 64) is answered by the
        // home force only -- distant wave units are not recalled
        // across the map for a fight the reserve already wins, and
        // tanks cannot answer an air probe at all. Heavy threat
        // still recalls everything (strategy heavy branch).
        if ld(&THREAT_NEAR) < 8
            && ld(&ENEMY_POWER_NEAR) < 64
            && get(unit, Prop::Cell)
                .map(Cell)
                .is_ok_and(|c| distance2(c, yard_cell) > 2025)
        {
            continue;
        }
        keep[keep_len] = unit;
        keep_len += 1;
    }
    if keep_len == 0 {
        return;
    }
    let (army, len) = (keep, keep_len);
    // Fight at home: attack-move onto the yard area; visible enemies
    // there are engaged on the way.
    let _ = order_attack_move(&army[..len], yard_cell);
}

pub(crate) fn attack_wave(yard_cell: Cell, frame: i64, threshold: i64) {
    // M5c lesson (ablated on amazon): splitting the wave into formation
    // groups with offset destinations feeds units in piecemeal and loses
    // the deathball trade M5b won with. The wave stays one attack-move
    // blob; tactical value comes from micro (focus/retreat) between
    // waves, not from splitting the order.
    let mut army = [Techno(NO_HANDLE); 96];
    let len = collect_army(&mut army);
    if (len as i64) < threshold {
        return;
    }
    // Harass squad is independent: it never joins the deathball wave.
    let mut wave = [Techno(NO_HANDLE); 96];
    let mut wave_len = 0usize;
    for &unit in &army[..len] {
        if !HARASS.iter().any(|h| ld(h) == unit.0 && unit.0 != 0) && !is_hero_squad(unit) {
            wave[wave_len] = unit;
            wave_len += 1;
        }
    }
    let (mut army, len) = (wave, wave_len);
    if (len as i64) < threshold {
        return;
    }
    // Reserve composition: collect_army returns vehicles first and
    // infantry last, so the old tail reserve kept infantry home
    // and sent every tank (Logan: no tanks defending). Partition
    // infantry to the front so the tail reserve is vehicles.
    {
        let mut ordered = [Techno(NO_HANDLE); 96];
        let mut olen = 0usize;
        // Stage5 support-first partition ablated: Death1
        // 53815 -> 45119 (AA/support sent, main reserve thinner
        // in the trade). Keep infantry-front / vehicle-tail.
        for pass in 0..2 {
            for &unit in &army[..len] {
                let t = get(unit, Prop::Type).unwrap_or(0);
                let infantry = t == ty(INFANTRY).0 || t == ty(INFANTRY2).0;
                if (pass == 0) == infantry {
                    ordered[olen] = unit;
                    olen += 1;
                }
            }
        }
        army = ordered;
    }
    let reserve = tier().reserve_count(Mode::Attack, len as i64) as usize;
    let send = len - reserve.min(len);
    let (mut focus_building, mut target) = match visible_enemy_building(yard_cell) {
        Some((building, cell)) => {
            st(&SCOUT_TARGET, 0);
            (Some(building), cell)
        }
        // Enemy memory first: remembered enemy building beats a
        // blind start-waypoint scout target (scout_target almost
        // always returns Some, so memory-after-scout was inert).
        None => match mem_target(frame) {
            Some(cell) => {
                st(&MEM_USED, ld(&MEM_USED) + 1);
                (None, cell)
            }
            None => match scout_target(&army[..send], yard_cell, frame) {
                Some(cell) => (None, cell),
                None => {
                    gate_inc(12);
                    return;
                }
            },
        },
    };
    // Stage4 local odds: do not suicide the wave into a defended
    // base it cannot trade with. Visible enemy combat + defense
    // buildings within 25 cells of the target vs the send force;
    // unfavorable -> hit the outer intel/ore cell instead, badly
    // unfavorable -> hold ~900 frames and keep gathering.
    {
        let mut own_power = 0i64;
        for &unit in &army[..send] {
            let t = get(unit, Prop::Type).unwrap_or(0);
            let cost = if t > 0 {
                get(Techno(t), Prop::Cost).unwrap_or(700)
            } else {
                700
            };
            own_power +=
                decision::unit_power(cost, get(unit, Prop::HealthPercent).unwrap_or(100), 100);
        }
        let mut enemy_local = 0i64;
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64);
        let mut page = [NO_HANDLE; 32];
        let mut after = 0;
        for _ in 0..4 {
            let Ok((count, next)) = find.page(&mut page, after) else {
                break;
            };
            for &raw in &page[..count] {
                let unit = Techno(raw);
                let Ok(cell) = get(unit, Prop::Cell).map(Cell) else {
                    continue;
                };
                if distance2(cell, target) > 625 {
                    continue;
                }
                let category = get(unit, Prop::Category).unwrap_or(-1);
                let unit_type = get(unit, Prop::Type).unwrap_or(0);
                let is_defense = (0..SIDES.len()).any(|side| {
                    ld(&TYPES[side][DEFENSE]) == unit_type
                        || ld(&TYPES[side][AA_DEFENSE]) == unit_type
                });
                if category == Category::Infantry as i64
                    || category == Category::Vehicle as i64
                    || category == Category::Aircraft as i64
                    || is_defense
                {
                    let cost = if unit_type > 0 {
                        get(Techno(unit_type), Prop::Cost).unwrap_or(700)
                    } else {
                        700
                    };
                    let power = decision::unit_power(
                        cost,
                        get(unit, Prop::HealthPercent).unwrap_or(100),
                        100,
                    );
                    enemy_local += if is_defense { power * 2 } else { power };
                }
            }
            if next == 0 {
                break;
            }
            after = next;
        }
        // Memory defense: remembered defense power near target
        // counts even when currently unseen (fog), decayed.
        let mem_def = mem_power_near(target, frame);
        if mem_def > 0 && enemy_local == 0 {
            st(&MEM_HOLD, ld(&MEM_HOLD) + 1);
        }
        // Ablation: adding mem_def to enemy_local held waves in
        // 4v4 (Death1 55516->46218, Death7 40391->32361); memory
        // defense is counted, not added. Target fallback retained.
        let _ = mem_def;
        let verdict = decision::wave_local_verdict(own_power, enemy_local, send as i64);
        if verdict != 0 {
            let intel = Cell(ld(&INTEL_CELL));
            let mem_cell = mem_target(frame);
            let intel_ok = verdict == 1
                && ((ld(&INTEL_CELL) != 0
                    && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2
                    && distance2(intel, target) > 900)
                    || mem_cell.is_some_and(|c| distance2(c, target) > 900));
            if intel_ok {
                Line::new()
                    .text("ironmarshal: wave retarget outer own ")
                    .num(own_power)
                    .text(" enemy_local ")
                    .num(enemy_local)
                    .log();
                if ld(&INTEL_CELL) != 0
                    && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2
                    && distance2(intel, target) > 900
                {
                    target = intel;
                } else if let Some(cell) = mem_cell {
                    st(&MEM_USED, ld(&MEM_USED) + 1);
                    target = cell;
                }
                focus_building = None;
            } else {
                Line::new()
                    .text("ironmarshal: wave held own ")
                    .num(own_power)
                    .text(" enemy_local ")
                    .num(enemy_local)
                    .log();
                gate_inc(13);
                st(&WAVE_FRAME, frame - tier().wave_cooldown + 900);
                return;
            }
        }
    }
    // M5e-2 dual-route: flank (<=35%) to the intel cell when gates
    // pass; otherwise the whole wave stays one deathball.
    let mut main_send = send;
    // Flank target: fresh intel cell when it is a genuinely second
    // axis; otherwise a perpendicular offset from the main target
    // (feint sector). The intel-only version never fired in team
    // games -- intel was stale or on top of the main target.
    let intel_cell = Cell(ld(&INTEL_CELL));
    let intel_fresh = ld(&INTEL_CELL) != 0
        && frame - ld(&INTEL_FRAME) <= decision::INTEL_VALID_FRAMES * 2
        && distance2(intel_cell, target) > 64;
    let flank_target = if intel_fresh {
        intel_cell
    } else {
        let side = if ld(&WAVES) % 2 == 0 { 1i64 } else { -1 };
        Cell::at(
            (i64::from(target.x()) + 12 * side).clamp(2, 249) as u16,
            (i64::from(target.y()) - 12 * side).clamp(2, 249) as u16,
        )
    };
    if DUAL_ON
        && ld(&DUAL_START) <= 0
        && frame >= ld(&DUAL_UNTIL)
        && ld(&DUAL_COUNT) < decision::DUAL_MAX_PER_MATCH
        && len >= 30
    {
        let flank = (send as i64 * 25 / 100).clamp(4, 12);
        let own_power = decision::unit_power(900, 100, 100) * send as i64;
        let flank_power = decision::unit_power(900, 100, 100) * flank;
        let eta_main = decision::eta_frames(isqrt(distance2(yard_cell, target)), 100)
            + ld(&BOTTLENECK_WAIT).max(0) * 15;
        let eta_flank = decision::eta_frames(isqrt(distance2(yard_cell, flank_target)), 100)
            + ld(&BOTTLENECK_WAIT).max(0) * 15;
        if front_slot_open(frame, len as i64)
            && decision::occupation_ok(
                len as i64,
                harass_alive() + squad_alive(&AMBUSH),
                flank,
                tier().reserve_percent,
            )
            && decision::dual_eligible(
                len as i64,
                flank,
                own_power,
                flank_power,
                if intel_fresh {
                    decision::decayed_power(ld(&ENEMY_POWER_INTEL), frame - ld(&INTEL_FRAME))
                } else {
                    0
                },
                eta_main,
                eta_flank,
                if intel_fresh {
                    frame - ld(&INTEL_FRAME)
                } else {
                    0
                },
            )
        {
            let f = flank as usize;
            if order_attack_move(&army[send - f..send], flank_target) {
                for (i, h) in DUAL.iter().enumerate() {
                    st(h, if i < f { army[send - f + i].0 } else { 0 });
                }
                st(&DUAL_START, flank);
                st(&DUAL_SINCE, frame);
                st(&DUAL_CELL, flank_target.0);
                st(&DUAL_MAIN_CELL, target.0);
                st(&DUAL_COUNT, ld(&DUAL_COUNT) + 1);
                main_send = send - f;
                Line::new()
                    .text("ironmarshal: dual start count ")
                    .num(ld(&DUAL_COUNT))
                    .text(" flank ")
                    .num(flank)
                    .text(" main ")
                    .num(main_send as i64)
                    .text(" sector ")
                    .num(decision::sector_of(
                        i64::from(flank_target.x()) - i64::from(yard_cell.x()),
                        i64::from(flank_target.y()) - i64::from(yard_cell.y()),
                        ld(&MF_SECTORS),
                    ))
                    .text(" fronts ")
                    .num(active_fronts(frame))
                    .log();
            }
        }
    }
    // Ally coordination: ally combat units already near the target
    // means a joint timing window; we keep the same target.
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64);
        let mut page = [NO_HANDLE; 16];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            let near = page[..count]
                .iter()
                .filter(|&&raw| {
                    get(Techno(raw), Prop::Cell)
                        .map(Cell)
                        .is_ok_and(|c| distance2(c, target) <= 900)
                })
                .count();
            if near > 0 {
                st(&ALLY_COORD, ld(&ALLY_COORD) + 1);
                Line::new()
                    .text("ironmarshal: ally coordinated attack ally_units ")
                    .num(near as i64)
                    .text(" count ")
                    .num(ld(&ALLY_COORD))
                    .log();
            }
        }
    }
    if order_attack_move(&army[..main_send], target) {
        st(&WAVE_FRAME, frame);
        st(&WAVE_TARGET_CELL, target.0);
        st(&WAVES, ld(&WAVES) + 1);
        if let Some(building) = focus_building {
            st(&FOCUS, building.0);
            st(&FOCUS_FRAME, frame);
        }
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
pub(crate) fn visible_enemy_building(from: Cell) -> Option<(Techno, Cell)> {
    // Team-play joint timing: enemy buildings already near ally
    // combat units get a utility bonus, so independent bot seats
    // converge on the same target in the same window instead of
    // four separate waves hitting four bases.
    let mut ally_cells = [0i64; 32];
    let mut ally_len = 0usize;
    {
        let mut find = Find::objects()
            .seen_by(me())
            .where_prop(Prop::Visible, Op::Eq, 1)
            .where_prop(Prop::Relation, Op::Eq, Relation::Ally as i64);
        let mut page = [NO_HANDLE; 32];
        if let Ok((count, _)) = find.page(&mut page, 0) {
            for &raw in &page[..count] {
                if ally_len < ally_cells.len()
                    && get(Techno(raw), Prop::Category).unwrap_or(-1) != Category::Building as i64
                {
                    if let Ok(cell) = get(Techno(raw), Prop::Cell).map(Cell) {
                        ally_cells[ally_len] = cell.0;
                        ally_len += 1;
                    }
                }
            }
        }
    }
    let mut find = Find::objects()
        .seen_by(me())
        .where_prop(Prop::Visible, Op::Eq, 1)
        .where_prop(Prop::Relation, Op::Eq, Relation::Enemy as i64)
        .where_prop(Prop::Category, Op::Eq, Category::Building as i64);
    let mut page = [NO_HANDLE; 32];
    let mut after = 0;
    let mut best: Option<(Techno, Cell)> = None;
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
            let joint = ally_cells[..ally_len]
                .iter()
                .any(|&c| distance2(cell, Cell(c)) <= 400);
            // Ablation: remembered-target utility +2000 hurt
            // Death1 55516->44832; memory steers crisis dest only.
            let utility = decision::target_utility(distance2(cell, from), health, 0)
                + if joint { 4000 } else { 0 };
            if utility > best_utility {
                best_utility = utility;
                best = Some((building, cell));
            }
            if STAGE3_MEM_ON {
                // Zero-extra-scan record: this loop already paid
                // the find; scan-time recording flipped ops budget
                // gates and stopped a seat in 4v4 (Death1 v6).
                mem_record(cell, 10);
            }
        }
        if next == 0 {
            break;
        }
        after = next;
    }
    best
}
