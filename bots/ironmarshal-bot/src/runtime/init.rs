//! Seat binding, type lookup, and refusal subscription.

use crate::*;

pub(crate) fn start() {
    crate::world_model::intel::reset_scan_type_cache();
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
            names.anti_air,
            names.aircraft,
            names.hero,
            names.engineer,
            names.shipyard,
            names.naval,
            names.support,
            names.infantry2,
            names.naval2,
            names.aa_defense,
            names.depot,
            names.super1,
            names.super2,
            names.scout,
        ];
        for (slot, name) in all.iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            if let Ok(found) = TypeRef::techno_type(name) {
                st(&TYPES[side][slot], found.0);
            } else {
                // Stage-4 rules audit probe: a side-table name the
                // engine rules do not resolve is a dead slot
                // (YGAT lesson). Log side/slot/name once at start.
                st(&TYPE_UNRESOLVED, ld(&TYPE_UNRESOLVED) + 1);
                Line::new()
                    .text("ironmarshal: type unresolved side ")
                    .num(side as i64)
                    .text(" slot ")
                    .num(slot as i64)
                    .text(" name ")
                    .text(name)
                    .log();
            }
        }
    }
    for (side, names) in SIDES.iter().enumerate() {
        for (slot, name) in [names.super1_sw, names.super2_sw, "ChronoWarpSpecial"]
            .iter()
            .enumerate()
        {
            if let Ok(found) = TypeRef::super_weapon(name) {
                st(&SW_TYPES[side][slot], found.0);
            }
        }
    }
    for (slot, name) in ["CAOILD", "CAMACH", "CAHOSP", "CAAIRP", "CABHUT"]
        .iter()
        .enumerate()
    {
        if let Ok(found) = TypeRef::techno_type(name) {
            st(&TECH_TYPES[slot], found.0);
        }
    }
    // Yuri Prime type name varies by rules set; fall back to YURI.
    if ld(&TYPES[2][HERO]) == 0 {
        if let Ok(found) = TypeRef::techno_type("YURI") {
            st(&TYPES[2][HERO], found.0);
        }
    }
    st(&ON_MAP, Prop::named("OnMap").map_or(-1, |p| i64::from(p.0)));
    st(
        &VISIBLE_BRIDGE_NEEDS_REPAIR,
        Prop::named("VisibleBridgeNeedsRepair").map_or(0, |p| i64::from(p.0)),
    );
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
    let difficulty = Prop::named("Difficulty")
        .and_then(|prop| get(house, prop))
        .unwrap_or(1);
    st(&TIER, difficulty);
    // Country-specific radar/airforce types: Americans cannot build
    // GAAIRC (ForbiddenHouses) -- their airforce HQ is AMRADR, and
    // without it radar/lab/defense never unlock (Allied-seat
    // baseline buildings stuck at 7). Koreans keep GAAIRC (bench
    // verified radar builds); other Allied countries use GAAIRC.
    if let Ok(country_ref) = get(house, Prop::Country) {
        let mut buf = [0u8; 32];
        if let Ok(country) = vera20k_sdk::name_of(
            vera20k_sdk::NameKind::Country,
            TypeRef(country_ref).id(),
            &mut buf,
        ) {
            Line::new()
                .text("ironmarshal: country ")
                .text(country)
                .log();
            if country == "Americans" {
                if let Ok(found) = TypeRef::techno_type("AMRADR") {
                    st(&TYPES[1][RADAR], found.0);
                }
            }
        }
    }
    Line::new()
        .text("ironmarshal: seated on house ")
        .num(get(house, Prop::Index).unwrap_or(-1))
        .text(" tier ")
        .text(tier().name())
        .log();
    let _ = Trigger::on(Event::ORDER_REFUSED).enqueue(ON_REFUSED).done();
}
