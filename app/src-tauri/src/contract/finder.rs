//! Blueprint finder in contract form (addendum §7.19), shared by the real and the mock
//! backend: both run the core merge (`blueprints::finder::build`); only where the catalogue
//! and the owned sets come from differs (cached game data and the channel data folders vs a
//! synthetic build in memory).

use super::types::*;
use starorg_core::blueprints::finder::{self, Kind};
use starorg_core::first_seen::{self, FirstSeen};

pub fn kind(k: Kind) -> BlueprintKind {
    match k {
        Kind::ShipComponent => BlueprintKind::ShipComponent,
        Kind::ShipWeapon => BlueprintKind::ShipWeapon,
        Kind::FpsWeapon => BlueprintKind::FpsWeapon,
        Kind::Armor => BlueprintKind::Armor,
        Kind::FpsAmmo => BlueprintKind::FpsAmmo,
        Kind::MissionItem => BlueprintKind::MissionItem,
        Kind::Other => BlueprintKind::Other,
    }
}

fn earn(e: finder::Earn<u32>) -> BlueprintEarn {
    BlueprintEarn {
        mission: e.mission,
        award: match e.award {
            finder::Award::Guaranteed => BlueprintAward::Guaranteed,
            finder::Award::GuaranteedPool => BlueprintAward::GuaranteedPool,
            finder::Award::Chance => BlueprintAward::Chance,
        },
        odds: e.odds,
        variants: e.variants,
        pool: e.pool,
        pick: e.pick,
        channels: e.channels,
    }
}

/// A core [`first_seen::AddedIn`] in contract form.
pub fn added(a: first_seen::AddedIn) -> AddedIn {
    AddedIn {
        version: a.version,
        build: a.build,
        at_or_before: a.at_or_before,
        live: a.live,
        ptu_only: a.ptu_only,
        removed: a.removed,
        earlier: a.earlier,
        origin: match a.origin {
            first_seen::Origin::Index => AddedOrigin::Index,
            first_seen::Origin::Local => AddedOrigin::Local,
        },
    }
}

fn mission(m: finder::Mission, fs: &FirstSeen) -> BlueprintMission {
    let ids = m.contract_ids.0.iter().map(String::as_str);
    BlueprintMission {
        added: fs.earliest(first_seen::Kind::Contracts, ids).map(added),
        title: m.title,
        record: m.record,
        generator: m.generator,
        factions: m.factions,
        reputation: m.reputation,
        systems: m.systems,
        kinds: m.kinds,
        requires: m.requires,
        contracts: m.contracts,
        rep_changes: m
            .rep_changes
            .into_iter()
            .map(|r| BlueprintRepChange {
                faction: r.faction,
                name: r.name,
                amount: r.amount,
                affinity: r.affinity,
            })
            .collect(),
    }
}

fn owner(o: finder::Owner) -> BlueprintOwner {
    BlueprintOwner {
        channel: o.channel,
        character: o.character,
        sources: o.sources,
        acquired: o.acquired,
        marked: o.marked,
        favorite: o.favorite,
        ambiguous: o.ambiguous,
    }
}

/// The finder in contract form, each blueprint and mission with when it was added (`fs`).
pub fn contract(f: finder::Finder, fs: &FirstSeen) -> BlueprintFinder {
    BlueprintFinder {
        channels: f
            .channels
            .into_iter()
            .map(|c| BlueprintFinderChannel {
                channel: c.channel,
                catalog: c.catalog,
                characters: c.characters,
                owned: c.owned,
                skipped: c.skipped,
            })
            .collect(),
        characters: f
            .characters
            .into_iter()
            .map(|c| BlueprintFinderCharacter {
                id: c.id,
                name: c.name,
                last_seen: c.last_seen,
                channels: c.channels,
            })
            .collect(),
        rows: f
            .rows
            .into_iter()
            .map(|r| BlueprintRow {
                // Name rows match no single blueprint.
                added: r
                    .record
                    .is_some()
                    .then(|| fs.added(first_seen::Kind::Blueprints, &r.key))
                    .flatten()
                    .map(added),
                key: r.key,
                name: r.name,
                record: r.record,
                kind: kind(r.kind),
                type_label: r.type_label,
                class: r.class,
                manufacturer: r.manufacturer,
                manufacturer_name: r.manufacturer_name,
                size: r.size.map(u32::from),
                grade: r.grade,
                channels: r.channels,
                candidates: r.candidates,
                owners: r.owners.into_iter().map(owner).collect(),
                maybe: r.maybe.into_iter().map(owner).collect(),
                earn: r.earn.into_iter().map(earn).collect(),
                earn_read: r.earn_read,
            })
            .collect(),
        missions: f.missions.into_iter().map(|m| mission(m, fs)).collect(),
        added_refreshing: false,
    }
}

/// The channels a request names, in the install's order (the current one first when the
/// app asks for it first). Empty = all.
pub fn pick<'a>(all: &'a [String], req: &[String]) -> Result<Vec<&'a String>, AppError> {
    if req.is_empty() {
        return Ok(all.iter().collect());
    }
    req.iter()
        .map(|c| {
            all.iter()
                .find(|a| a.eq_ignore_ascii_case(c))
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::NotFound,
                        format!("no channel {c} in this install"),
                    )
                })
        })
        .collect()
}
