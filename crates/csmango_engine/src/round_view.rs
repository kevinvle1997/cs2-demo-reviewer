//! What the replay's panels show of one round: the marks on its timeline,
//! and at one moment its roster, its kill feed, its grenades and its bomb.

use crate::constants::{
    BOMB_MARK_RADIUS, BURST_RADIUS, BURST_TICKS, DECOY_LIFE_TICKS, DECOY_RADIUS, FIRE_LIFE_TICKS,
    FIRE_RADIUS, GRENADE_DOT_RADIUS, KILL_FEED_ROWS, SMOKE_LIFE_TICKS, SMOKE_RADIUS,
};
use crate::decoded::{BombMoment, GrenadeKind, Presence};
use crate::event_facts::{BombFact, DamageFact, EventFacts, GrenadeFact, GrenadePaths, ShotFact};
use crate::facts::{KillFact, PlayerFact, RoundFact, RoundTicks};
use crate::finding::Flag;
use crate::maps::{MapProjection, radar_pos};
use crate::playback::share_of_round;
use crate::scene::{BombMark, BombShown, DrawList, GrenadeMark, ViewTransform, screen_pos};
use crate::types::{PlayerSlot, Side, Tick};

/// The rows of the event tables that belong to one round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundEvents<'a> {
    pub kills: &'a [KillFact],
    pub shots: &'a [ShotFact],
    pub damages: &'a [DamageFact],
    pub grenades: &'a [GrenadeFact],
    pub bomb: &'a [BombFact],
    /// Every round's flights: a grenade names its rows.
    pub paths: &'a GrenadePaths,
}

/// Each table is stored in round order, so a round's rows are found by
/// halving and never by reading the match through.
pub fn round_events<'a>(
    kills: &'a [KillFact],
    events: &'a EventFacts,
    round: u16,
) -> RoundEvents<'a> {
    RoundEvents {
        kills: of_round(kills, round, |kill| kill.round),
        shots: of_round(&events.shots, round, |shot| shot.round),
        damages: of_round(&events.damages, round, |hit| hit.round),
        grenades: of_round(&events.grenades, round, |grenade| grenade.round),
        bomb: of_round(&events.bomb, round, |event| event.round),
        paths: &events.paths,
    }
}

pub(crate) fn of_round<T>(rows: &[T], round: u16, round_of: impl Fn(&T) -> u16) -> &[T] {
    let first = rows.partition_point(|row| round_of(row) < round);
    let end = rows.partition_point(|row| round_of(row) <= round);
    rows.get(first..end).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// The freeze time ends and the round goes live.
    Live,
    /// Someone dies. The side is the one that lost the player.
    Kill(Side),
    BombPlanted,
    BombDefused,
    BombExploded,
    /// The round is decided.
    End,
    /// A rule flagged this moment.
    Flag(Flag),
    /// The user marked this moment.
    Bookmark,
}

/// A mark on a round's timeline, placed as the scrub bar places a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundMarker {
    /// From 0 at the round's start to 1 at its last tick.
    pub share: f32,
    pub kind: MarkerKind,
}

/// The marks of one round, from left to right.
pub fn round_markers(
    round: &RoundFact,
    events: &RoundEvents<'_>,
    players: &[PlayerFact],
) -> Vec<RoundMarker> {
    let mut marks = vec![
        (round.freeze_end, MarkerKind::Live),
        (round.end, MarkerKind::End),
    ];
    marks.extend(events.kills.iter().filter_map(|kill| {
        let victim = players.get(usize::from(kill.victim.0))?;
        Some((kill.tick, MarkerKind::Kill(round.side_of(victim.team))))
    }));
    marks.extend(events.bomb.iter().filter_map(|event| {
        let kind = match event.moment {
            BombMoment::Planted => MarkerKind::BombPlanted,
            BombMoment::Defused => MarkerKind::BombDefused,
            BombMoment::Exploded => MarkerKind::BombExploded,
            BombMoment::PickedUp
            | BombMoment::Dropped
            | BombMoment::PlantStarted
            | BombMoment::DefuseStarted => return None,
        };
        Some((event.tick, kind))
    }));
    marks.sort_by_key(|(tick, _)| *tick);
    let marker = |(tick, kind): (Tick, MarkerKind)| RoundMarker {
        share: share_of_round(f64::from(tick.0), round),
        kind,
    };
    marks.into_iter().map(marker).collect()
}

/// The marks of the moments the user marked in one round.
pub fn bookmark_markers(round: &RoundFact, bookmarks: &[(u16, Tick)]) -> Vec<RoundMarker> {
    bookmarks
        .iter()
        .filter(|(of, _)| *of == round.number)
        .map(|(_, tick)| RoundMarker {
            share: share_of_round(f64::from(tick.0), round),
            kind: MarkerKind::Bookmark,
        })
        .collect()
}

/// The kills the feed shows at `tick`: the round's latest, oldest first.
pub fn kill_feed(kills: &[KillFact], tick: Tick) -> &[KillFact] {
    let seen = kills.partition_point(|kill| kill.tick <= tick);
    let first = seen.saturating_sub(KILL_FEED_ROWS);
    kills.get(first..seen).unwrap_or_default()
}

/// The last thing that happened to the bomb by `tick`.
fn bomb_event_at(bomb: &[BombFact], tick: Tick) -> Option<&BombFact> {
    let seen = bomb.partition_point(|event| event.tick <= tick);
    bomb.get(seen.checked_sub(1)?)
}

/// Who has the bomb in hand at `tick`, if anyone.
pub fn bomb_carrier(bomb: &[BombFact], tick: Tick) -> Option<PlayerSlot> {
    let event = bomb_event_at(bomb, tick)?;
    match event.moment {
        BombMoment::PickedUp | BombMoment::PlantStarted => event.player,
        BombMoment::Dropped
        | BombMoment::Planted
        | BombMoment::DefuseStarted
        | BombMoment::Defused
        | BombMoment::Exploded => None,
    }
}

/// One player's line of the roster at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RosterLine {
    pub slot: PlayerSlot,
    pub side: Side,
    pub alive: bool,
    pub health: u8,
    pub armor: u8,
    pub helmet: bool,
    pub defuser: bool,
    pub money: u16,
    /// The weapon in hand, as an index into the match's names.
    pub weapon: u16,
    pub bomb: bool,
}

/// The moment a roster is read at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RosterAt<'a> {
    pub ticks: &'a RoundTicks,
    pub tick: Tick,
    pub bomb: &'a [BombFact],
}

/// Refills `out` with everyone who is in the round at that moment, in
/// slot order.
pub fn fill_roster(at: &RosterAt<'_>, out: &mut Vec<RosterLine>) {
    out.clear();
    let carrier = bomb_carrier(at.bomb, at.tick);
    let slots = (0..at.ticks.players).map(PlayerSlot);
    out.extend(slots.filter_map(|slot| roster_line(slot, at, carrier)));
}

fn roster_line(
    slot: PlayerSlot,
    at: &RosterAt<'_>,
    carrier: Option<PlayerSlot>,
) -> Option<RosterLine> {
    let ticks = at.ticks;
    let row = ticks.row(slot, at.tick)?;
    let side = match ticks.presence[row] {
        Presence::Absent => return None,
        Presence::T => Side::T,
        Presence::Ct => Side::Ct,
    };
    let alive = ticks.alive[row];
    Some(RosterLine {
        slot,
        side,
        alive,
        health: if alive { ticks.health[row] } else { 0 },
        armor: ticks.armor[row],
        helmet: ticks.helmet[row],
        defuser: ticks.defuser[row],
        money: ticks.money[row],
        weapon: ticks.weapon[row],
        bomb: alive && carrier == Some(slot),
    })
}

/// One moment of a round's grenades and bomb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EventScene<'a> {
    pub events: RoundEvents<'a>,
    /// The moment shown, with a fraction between two ticks.
    pub tick: f64,
    pub projection: &'a MapProjection,
    pub view: &'a ViewTransform,
}

/// Refills the grenades and the bomb of `out` in place.
pub fn fill_event_marks(scene: &EventScene<'_>, out: &mut DrawList) {
    out.grenades.clear();
    let grenades = scene.events.grenades.iter();
    out.grenades
        .extend(grenades.filter_map(|grenade| grenade_mark(grenade, scene)));
    out.bomb = bomb_mark(scene);
}

fn bomb_mark(scene: &EventScene<'_>) -> Option<BombMark> {
    let event = bomb_event_at(scene.events.bomb, Tick(scene.tick.floor() as i32))?;
    let shown = match event.moment {
        BombMoment::PickedUp | BombMoment::PlantStarted => return None,
        BombMoment::Dropped => BombShown::Dropped,
        BombMoment::Planted | BombMoment::DefuseStarted => BombShown::Planted,
        BombMoment::Defused => BombShown::Defused,
        BombMoment::Exploded => BombShown::Exploded,
    };
    let at = radar_pos(event.x, event.y, scene.projection);
    Some(BombMark {
        center: screen_pos(at, scene.view),
        radius: BOMB_MARK_RADIUS * scene.view.scale,
        shown,
    })
}

/// How long a grenade does what it does when the demo names no end.
fn life_ticks(kind: GrenadeKind) -> i32 {
    match kind {
        GrenadeKind::Smoke => SMOKE_LIFE_TICKS,
        GrenadeKind::Fire => FIRE_LIFE_TICKS,
        GrenadeKind::Decoy => DECOY_LIFE_TICKS,
        GrenadeKind::Flash | GrenadeKind::He => BURST_TICKS,
    }
}

/// The size of a grenade's mark once it went off, in world units.
fn effect_radius(kind: GrenadeKind) -> f32 {
    match kind {
        GrenadeKind::Smoke => SMOKE_RADIUS,
        GrenadeKind::Fire => FIRE_RADIUS,
        GrenadeKind::Decoy => DECOY_RADIUS,
        GrenadeKind::Flash | GrenadeKind::He => BURST_RADIUS,
    }
}

fn grenade_mark(grenade: &GrenadeFact, scene: &EventScene<'_>) -> Option<GrenadeMark> {
    let now = scene.tick;
    if now < f64::from(grenade.thrown.0) {
        return None;
    }
    let went_off = grenade.effect.filter(|effect| now >= f64::from(effect.0));
    let Some(effect) = went_off else {
        return flying_mark(grenade, scene);
    };
    let end = grenade
        .ended
        .map_or(effect.0 + life_ticks(grenade.kind), |ended| ended.0);
    let at = radar_pos(grenade.x, grenade.y, scene.projection);
    let world_to_screen = scene.view.scale / scene.projection.units_per_pixel;
    (now < f64::from(end)).then(|| GrenadeMark {
        center: screen_pos(at, scene.view),
        radius: effect_radius(grenade.kind) * world_to_screen,
        kind: grenade.kind,
        flying: false,
    })
}

/// A grenade on its way: between two rows of its flight it is part of the
/// way from one to the other. One that never went off is gone after its
/// last row.
fn flying_mark(grenade: &GrenadeFact, scene: &EventScene<'_>) -> Option<GrenadeMark> {
    let paths = scene.events.paths;
    let start = usize::try_from(grenade.path_start).ok()?;
    let end = start + usize::try_from(grenade.path_rows).ok()?;
    let ticks = paths.tick.get(start..end)?;
    let last = ticks.last()?;
    if grenade.effect.is_none() && scene.tick > f64::from(last.0) {
        return None;
    }
    let reached = ticks.partition_point(|tick| f64::from(tick.0) <= scene.tick);
    let row = start + reached.saturating_sub(1);
    let next = (row + 1).min(end - 1);
    let span = f64::from(paths.tick[next].0 - paths.tick[row].0);
    let past = if span > 0.0 {
        ((scene.tick - f64::from(paths.tick[row].0)) / span).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let between = |column: &[f32]| column[row] + (column[next] - column[row]) * past;
    let at = radar_pos(between(&paths.x), between(&paths.y), scene.projection);
    Some(GrenadeMark {
        center: screen_pos(at, scene.view),
        radius: GRENADE_DOT_RADIUS * scene.view.scale,
        kind: grenade.kind,
        flying: true,
    })
}
