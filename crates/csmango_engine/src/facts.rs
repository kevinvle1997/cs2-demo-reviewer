use strum::IntoEnumIterator;

use crate::constants::TICKS_PER_SECOND;
use crate::decoded::{Presence, SampleAt};
use crate::demo::DemoHeader;
use crate::event_facts::{EventFacts, event_tables};
use crate::table::{
    Column, ColumnKind, ColumnSpec, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::{PlayerSlot, Side, SteamId, Team, Tick};

#[derive(Clone, Debug, PartialEq)]
pub struct MatchFacts {
    pub header: DemoHeader,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub kills: Vec<KillFact>,
    pub ticks: Vec<RoundTicks>,
    pub events: EventFacts,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFact {
    pub slot: PlayerSlot,
    pub steam_id: SteamId,
    pub name: String,
    pub team: Team,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoundFact {
    pub number: u16,
    pub start: Tick,
    pub freeze_end: Tick,
    pub end: Tick,
    pub last: Tick,
    pub winner: Side,
    pub t_team: Team,
    pub lineup: u16,
    pub reason: String,
}

impl RoundFact {
    pub fn winning_team(&self) -> Team {
        match self.winner {
            Side::T => self.t_team,
            Side::Ct => self.t_team.other(),
        }
    }

    pub fn side_of(&self, team: Team) -> Side {
        if team == self.t_team {
            Side::T
        } else {
            Side::Ct
        }
    }

    pub fn played(&self, slot: PlayerSlot) -> bool {
        slot.0 < 16 && self.lineup & (1 << slot.0) != 0
    }

    /// Like the game's own round timer, the clock starts when freeze time
    /// ends, so a moment in freeze time reads 0:00.
    pub fn seconds_live_at(&self, tick: Tick) -> u32 {
        let ticks = f64::from((tick.0 - self.freeze_end.0).max(0));
        (ticks / TICKS_PER_SECOND) as u32
    }

    pub fn clock_at(&self, tick: Tick) -> String {
        clock_text(self.seconds_live_at(tick))
    }
}

pub fn clock_text(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub team_a: u16,
    pub team_b: u16,
}

pub fn score(rounds: &[RoundFact]) -> Score {
    let won_by = |team: Team| {
        let won = rounds.iter().filter(|round| round.winning_team() == team);
        u16::try_from(won.count()).unwrap_or(u16::MAX)
    };
    Score {
        team_a: won_by(Team::A),
        team_b: won_by(Team::B),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KillFact {
    pub round: u16,
    pub tick: Tick,
    pub victim: PlayerSlot,
    pub attacker: Option<PlayerSlot>,
    pub assister: Option<PlayerSlot>,
    pub weapon: String,
    pub headshot: bool,
    pub flash_assist: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoundTicks {
    pub round: u16,
    pub first: Tick,
    pub ticks: u32,
    pub players: u8,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub yaw: Vec<f32>,
    pub pitch: Vec<f32>,
    pub velocity_x: Vec<f32>,
    pub velocity_y: Vec<f32>,
    pub velocity_z: Vec<f32>,
    pub health: Vec<u8>,
    pub armor: Vec<u8>,
    pub helmet: Vec<bool>,
    pub defuser: Vec<bool>,
    pub money: Vec<u16>,
    pub weapon: Vec<u16>,
    pub flash_seconds: Vec<f32>,
    pub scoped: Vec<bool>,
    pub place: Vec<u16>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
    pub duck: Vec<u8>,
    pub airborne: Vec<bool>,
    pub walking: Vec<bool>,
    pub keys: Vec<u8>,
    pub spotted_by: Vec<u16>,
}

impl RoundTicks {
    pub fn absent(round: &RoundFact, players: u8) -> Self {
        let ticks = (round.last.0 - round.start.0 + 1).max(0).cast_unsigned();
        let rows = ticks as usize * usize::from(players);
        Self {
            round: round.number,
            first: round.start,
            ticks,
            players,
            x: vec![0.0; rows],
            y: vec![0.0; rows],
            z: vec![0.0; rows],
            yaw: vec![0.0; rows],
            pitch: vec![0.0; rows],
            velocity_x: vec![0.0; rows],
            velocity_y: vec![0.0; rows],
            velocity_z: vec![0.0; rows],
            health: vec![0; rows],
            armor: vec![0; rows],
            helmet: vec![false; rows],
            defuser: vec![false; rows],
            money: vec![0; rows],
            weapon: vec![0; rows],
            flash_seconds: vec![0.0; rows],
            scoped: vec![false; rows],
            place: vec![0; rows],
            alive: vec![false; rows],
            presence: vec![Presence::Absent; rows],
            duck: vec![0; rows],
            airborne: vec![false; rows],
            walking: vec![false; rows],
            keys: vec![0; rows],
            spotted_by: vec![0; rows],
        }
    }

    pub fn put(&mut self, row: usize, sample: SampleAt<'_>) {
        let SampleAt { samples, index } = sample;
        self.x[row] = samples.x[index];
        self.y[row] = samples.y[index];
        self.z[row] = samples.z[index];
        self.yaw[row] = samples.yaw[index];
        self.pitch[row] = samples.pitch[index];
        self.velocity_x[row] = samples.velocity_x[index];
        self.velocity_y[row] = samples.velocity_y[index];
        self.velocity_z[row] = samples.velocity_z[index];
        self.health[row] = samples.health[index];
        self.armor[row] = samples.armor[index];
        self.helmet[row] = samples.helmet[index];
        self.defuser[row] = samples.defuser[index];
        self.money[row] = samples.money[index];
        self.weapon[row] = samples.weapon[index];
        self.flash_seconds[row] = samples.flash_seconds[index];
        self.scoped[row] = samples.scoped[index];
        self.place[row] = samples.place[index];
        self.alive[row] = samples.alive[index];
        self.presence[row] = samples.presence[index];
        self.duck[row] = samples.duck[index];
        self.airborne[row] = samples.airborne[index];
        self.walking[row] = samples.walking[index];
        self.keys[row] = samples.keys[index];
    }

    pub fn row(&self, slot: PlayerSlot, tick: Tick) -> Option<usize> {
        let offset = u32::try_from(tick.0 - self.first.0).ok()?;
        let inside = offset < self.ticks && slot.0 < self.players;
        inside.then(|| usize::from(slot.0) * self.ticks as usize + offset as usize)
    }
}

// How each fact table is kept on disk: its declaration, then both
// directions, with the columns in declared order in all three.

pub(crate) const fn column(name: &'static str, kind: ColumnKind, packing: Packing) -> ColumnSpec {
    ColumnSpec {
        name,
        kind,
        packing,
    }
}

pub(crate) static PLAYERS: TableSpec = TableSpec {
    file: "players.parquet",
    columns: &[
        column("slot", ColumnKind::Ints, Packing::Plain),
        column("steam_id", ColumnKind::Longs, Packing::Plain),
        column("name", ColumnKind::Texts, Packing::Plain),
        column("team", ColumnKind::Texts, Packing::Dictionary),
    ],
};

pub(crate) static ROUNDS: TableSpec = TableSpec {
    file: "rounds.parquet",
    columns: &[
        column("number", ColumnKind::Ints, Packing::Plain),
        column("start", ColumnKind::Ints, Packing::Plain),
        column("freeze_end", ColumnKind::Ints, Packing::Plain),
        column("end", ColumnKind::Ints, Packing::Plain),
        column("last", ColumnKind::Ints, Packing::Plain),
        column("winner", ColumnKind::Texts, Packing::Dictionary),
        column("t_team", ColumnKind::Texts, Packing::Dictionary),
        column("lineup", ColumnKind::Ints, Packing::Plain),
        column("reason", ColumnKind::Texts, Packing::Dictionary),
    ],
};

pub(crate) static KILLS: TableSpec = TableSpec {
    file: "kills.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("victim", ColumnKind::Ints, Packing::Plain),
        column("attacker", ColumnKind::Ints, Packing::Plain),
        column("assister", ColumnKind::Ints, Packing::Plain),
        column("weapon", ColumnKind::Texts, Packing::Dictionary),
        column("headshot", ColumnKind::Flags, Packing::Plain),
        column("flash_assist", ColumnKind::Flags, Packing::Plain),
    ],
};

/// One row group per round, sorted by player then tick, with a row for every
/// player at every tick, so a sample's row follows from its slot and tick.
pub(crate) static TICKS: TableSpec = TableSpec {
    file: "ticks.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Dictionary),
        column("player", ColumnKind::Ints, Packing::Dictionary),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("x", ColumnKind::Floats, Packing::SplitBytes),
        column("y", ColumnKind::Floats, Packing::SplitBytes),
        column("z", ColumnKind::Floats, Packing::SplitBytes),
        column("yaw", ColumnKind::Floats, Packing::SplitBytes),
        column("pitch", ColumnKind::Floats, Packing::SplitBytes),
        column("velocity_x", ColumnKind::Floats, Packing::SplitBytes),
        column("velocity_y", ColumnKind::Floats, Packing::SplitBytes),
        column("velocity_z", ColumnKind::Floats, Packing::SplitBytes),
        column("health", ColumnKind::Ints, Packing::Dictionary),
        column("armor", ColumnKind::Ints, Packing::Dictionary),
        column("helmet", ColumnKind::Flags, Packing::Plain),
        column("defuser", ColumnKind::Flags, Packing::Plain),
        column("money", ColumnKind::Ints, Packing::Dictionary),
        column("weapon", ColumnKind::Ints, Packing::Dictionary),
        column("flash_seconds", ColumnKind::Floats, Packing::Dictionary),
        column("scoped", ColumnKind::Flags, Packing::Plain),
        column("place", ColumnKind::Ints, Packing::Dictionary),
        column("alive", ColumnKind::Flags, Packing::Plain),
        column("presence", ColumnKind::Ints, Packing::Dictionary),
        column("duck", ColumnKind::Ints, Packing::Dictionary),
        column("airborne", ColumnKind::Flags, Packing::Plain),
        column("walking", ColumnKind::Flags, Packing::Plain),
        column("keys", ColumnKind::Ints, Packing::Dictionary),
        column("spotted_by", ColumnKind::Ints, Packing::Dictionary),
    ],
};

pub(crate) static NAMES: TableSpec = TableSpec {
    file: "names.parquet",
    columns: &[column("name", ColumnKind::Texts, Packing::Plain)],
};

const NO_PLAYER: i32 = -1;

pub(crate) fn player_rows(players: &[PlayerFact]) -> RowGroup {
    vec![
        ints(players, |player| i32::from(player.slot.0)),
        longs(players, |player| player.steam_id.0.cast_signed()),
        texts(players, |player| player.name.clone()),
        texts(players, |player| team_name(player.team).to_owned()),
    ]
}

pub(crate) fn players_from(group: RowGroup) -> Result<Vec<PlayerFact>, Damage> {
    let mut read = Reading::of(group);
    let (slot, steam_id) = (read.ints()?, read.longs()?);
    let (name, team) = (read.texts()?, read.texts()?);
    let player = |row: usize| {
        Ok(PlayerFact {
            slot: slot_from(slot[row])?.ok_or(Damage("a player has no slot"))?,
            steam_id: SteamId(steam_id[row].cast_unsigned()),
            name: name[row].clone(),
            team: named(team[row].as_str(), team_name, TEAM_UNKNOWN)?,
        })
    };
    (0..slot.len()).map(player).collect()
}

pub(crate) fn round_rows(rounds: &[RoundFact]) -> RowGroup {
    vec![
        ints(rounds, |round| i32::from(round.number)),
        ints(rounds, |round| round.start.0),
        ints(rounds, |round| round.freeze_end.0),
        ints(rounds, |round| round.end.0),
        ints(rounds, |round| round.last.0),
        texts(rounds, |round| side_name(round.winner).to_owned()),
        texts(rounds, |round| team_name(round.t_team).to_owned()),
        ints(rounds, |round| i32::from(round.lineup)),
        texts(rounds, |round| round.reason.clone()),
    ]
}

pub(crate) fn rounds_from(group: RowGroup) -> Result<Vec<RoundFact>, Damage> {
    let mut read = Reading::of(group);
    let (number, start, freeze_end) = (read.ints()?, read.ints()?, read.ints()?);
    let (end, last) = (read.ints()?, read.ints()?);
    let (winner, t_team) = (read.texts()?, read.texts()?);
    let (lineup, reason) = (read.ints()?, read.texts()?);
    let round = |row: usize| {
        Ok(RoundFact {
            number: round_number(number[row])?,
            start: Tick(start[row]),
            freeze_end: Tick(freeze_end[row]),
            end: Tick(end[row]),
            last: Tick(last[row]),
            winner: named(
                winner[row].as_str(),
                side_name,
                "a side is neither t nor ct",
            )?,
            t_team: named(t_team[row].as_str(), team_name, TEAM_UNKNOWN)?,
            lineup: u16::try_from(lineup[row]).map_err(|_| Damage("a lineup is out of range"))?,
            reason: reason[row].clone(),
        })
    };
    (0..number.len()).map(round).collect()
}

pub(crate) fn kill_rows(kills: &[KillFact]) -> RowGroup {
    vec![
        ints(kills, |kill| i32::from(kill.round)),
        ints(kills, |kill| kill.tick.0),
        ints(kills, |kill| i32::from(kill.victim.0)),
        ints(kills, |kill| slot_number(kill.attacker)),
        ints(kills, |kill| slot_number(kill.assister)),
        texts(kills, |kill| kill.weapon.clone()),
        flags(kills, |kill| kill.headshot),
        flags(kills, |kill| kill.flash_assist),
    ]
}

pub(crate) fn kills_from(group: RowGroup) -> Result<Vec<KillFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick, victim) = (read.ints()?, read.ints()?, read.ints()?);
    let (attacker, assister) = (read.ints()?, read.ints()?);
    let (weapon, headshot, flash_assist) = (read.texts()?, read.flags()?, read.flags()?);
    let kill = |row: usize| {
        Ok(KillFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            victim: slot_from(victim[row])?.ok_or(Damage("a kill has no victim"))?,
            attacker: slot_from(attacker[row])?,
            assister: slot_from(assister[row])?,
            weapon: weapon[row].clone(),
            headshot: headshot[row],
            flash_assist: flash_assist[row],
        })
    };
    (0..round.len()).map(kill).collect()
}

pub(crate) fn round_tick_rows(round: &RoundTicks) -> RowGroup {
    let rows = round.x.len();
    let ticks = round.ticks as usize;
    let small =
        |values: &[u8]| Column::Ints(values.iter().map(|value| i32::from(*value)).collect());
    let index =
        |values: &[u16]| Column::Ints(values.iter().map(|value| i32::from(*value)).collect());
    let tick_of = |row: usize| round.first.0 + (row % ticks) as i32;
    vec![
        Column::Ints(vec![i32::from(round.round); rows]),
        Column::Ints((0..rows).map(|row| (row / ticks) as i32).collect()),
        Column::Ints((0..rows).map(tick_of).collect()),
        Column::Floats(round.x.clone()),
        Column::Floats(round.y.clone()),
        Column::Floats(round.z.clone()),
        Column::Floats(round.yaw.clone()),
        Column::Floats(round.pitch.clone()),
        Column::Floats(round.velocity_x.clone()),
        Column::Floats(round.velocity_y.clone()),
        Column::Floats(round.velocity_z.clone()),
        small(&round.health),
        small(&round.armor),
        Column::Flags(round.helmet.clone()),
        Column::Flags(round.defuser.clone()),
        index(&round.money),
        index(&round.weapon),
        Column::Floats(round.flash_seconds.clone()),
        Column::Flags(round.scoped.clone()),
        index(&round.place),
        Column::Flags(round.alive.clone()),
        Column::Ints(
            round
                .presence
                .iter()
                .copied()
                .map(presence_number)
                .collect(),
        ),
        small(&round.duck),
        Column::Flags(round.airborne.clone()),
        Column::Flags(round.walking.clone()),
        small(&round.keys),
        index(&round.spotted_by),
    ]
}

struct TickColumns {
    round: Vec<i32>,
    player: Vec<i32>,
    tick: Vec<i32>,
    position: [Vec<f32>; 3],
    view: [Vec<f32>; 2],
    velocity: [Vec<f32>; 3],
    health: Vec<i32>,
    armor: Vec<i32>,
    helmet: Vec<bool>,
    defuser: Vec<bool>,
    money: Vec<i32>,
    weapon: Vec<i32>,
    flash_seconds: Vec<f32>,
    scoped: Vec<bool>,
    place: Vec<i32>,
    alive: Vec<bool>,
    presence: Vec<i32>,
    duck: Vec<i32>,
    airborne: Vec<bool>,
    walking: Vec<bool>,
    keys: Vec<i32>,
    spotted_by: Vec<i32>,
}

fn tick_columns(group: RowGroup) -> Result<TickColumns, Damage> {
    let mut read = Reading::of(group);
    Ok(TickColumns {
        round: read.ints()?,
        player: read.ints()?,
        tick: read.ints()?,
        position: [read.floats()?, read.floats()?, read.floats()?],
        view: [read.floats()?, read.floats()?],
        velocity: [read.floats()?, read.floats()?, read.floats()?],
        health: read.ints()?,
        armor: read.ints()?,
        helmet: read.flags()?,
        defuser: read.flags()?,
        money: read.ints()?,
        weapon: read.ints()?,
        flash_seconds: read.floats()?,
        scoped: read.flags()?,
        place: read.ints()?,
        alive: read.flags()?,
        presence: read.ints()?,
        duck: read.ints()?,
        airborne: read.flags()?,
        walking: read.flags()?,
        keys: read.ints()?,
        spotted_by: read.ints()?,
    })
}

fn tick_shape(columns: &TickColumns) -> Result<(u16, Tick, u8, u32), Damage> {
    let (Some(round), Some(first), Some(last_player)) = (
        columns.round.first(),
        columns.tick.first(),
        columns.player.last(),
    ) else {
        return Err(Damage("a round has no ticks"));
    };
    let players = u8::try_from(last_player + 1).map_err(|_| Damage("a round has no players"))?;
    let rows = columns.tick.len();
    let ticks = rows / usize::from(players).max(1);
    let every_player_has_every_tick = ticks * usize::from(players) == rows;
    if !every_player_has_every_tick {
        return Err(Damage("a round lacks a row for some player at some tick"));
    }
    let ticks = u32::try_from(ticks).map_err(|_| Damage("a round is too long"))?;
    Ok((round_number(*round)?, Tick(*first), players, ticks))
}

pub(crate) fn round_ticks_from(group: RowGroup) -> Result<RoundTicks, Damage> {
    let columns = tick_columns(group)?;
    let (round, first, players, ticks) = tick_shape(&columns)?;
    let [x, y, z] = columns.position;
    let [yaw, pitch] = columns.view;
    let [velocity_x, velocity_y, velocity_z] = columns.velocity;
    Ok(RoundTicks {
        round,
        first,
        ticks,
        players,
        x,
        y,
        z,
        yaw,
        pitch,
        velocity_x,
        velocity_y,
        velocity_z,
        health: narrowed(columns.health, "a health is out of range")?,
        armor: narrowed(columns.armor, "an armor is out of range")?,
        helmet: columns.helmet,
        defuser: columns.defuser,
        money: narrowed(columns.money, "a sum of money is out of range")?,
        weapon: narrowed(columns.weapon, "a weapon name is out of range")?,
        flash_seconds: columns.flash_seconds,
        scoped: columns.scoped,
        place: narrowed(columns.place, "a place name is out of range")?,
        alive: columns.alive,
        presence: columns
            .presence
            .into_iter()
            .map(|number| {
                named(
                    number,
                    presence_number,
                    "a presence is none of absent, T and CT",
                )
            })
            .collect::<Result<_, _>>()?,
        duck: narrowed(columns.duck, "a crouch is out of range")?,
        airborne: columns.airborne,
        walking: columns.walking,
        keys: narrowed(columns.keys, "a set of keys is out of range")?,
        spotted_by: narrowed(columns.spotted_by, "a set of spotters is out of range")?,
    })
}

fn narrowed<T: TryFrom<i32>>(numbers: Vec<i32>, damage: &'static str) -> Result<Vec<T>, Damage> {
    let narrow = |number| T::try_from(number).map_err(|_| Damage(damage));
    numbers.into_iter().map(narrow).collect()
}

pub(crate) fn name_rows(names: &[String]) -> RowGroup {
    vec![Column::Texts(names.to_vec())]
}

pub(crate) fn names_from(group: RowGroup) -> Result<Vec<String>, Damage> {
    Reading::of(group).texts()
}

pub(crate) fn round_number(number: i32) -> Result<u16, Damage> {
    u16::try_from(number).map_err(|_| Damage("a round number is out of range"))
}

pub(crate) fn slot_number(slot: Option<PlayerSlot>) -> i32 {
    slot.map_or(NO_PLAYER, |slot| i32::from(slot.0))
}

pub(crate) fn slot_from(number: i32) -> Result<Option<PlayerSlot>, Damage> {
    if number == NO_PLAYER {
        return Ok(None);
    }
    let slot = u8::try_from(number).map_err(|_| Damage("a player slot is out of range"))?;
    Ok(Some(PlayerSlot(slot)))
}

pub(crate) fn ints<T>(rows: &[T], value: fn(&T) -> i32) -> Column {
    Column::Ints(rows.iter().map(value).collect())
}

fn longs<T>(rows: &[T], value: fn(&T) -> i64) -> Column {
    Column::Longs(rows.iter().map(value).collect())
}

pub(crate) fn floats<T>(rows: &[T], value: fn(&T) -> f32) -> Column {
    Column::Floats(rows.iter().map(value).collect())
}

pub(crate) fn texts<T>(rows: &[T], value: fn(&T) -> String) -> Column {
    Column::Texts(rows.iter().map(value).collect())
}

pub(crate) fn flags<T>(rows: &[T], value: fn(&T) -> bool) -> Column {
    Column::Flags(rows.iter().map(value).collect())
}

pub(crate) fn named<E: IntoEnumIterator + Copy, K: PartialEq>(
    key: K,
    key_of: fn(E) -> K,
    damage: &'static str,
) -> Result<E, Damage> {
    E::iter()
        .find(|each| key_of(*each) == key)
        .ok_or(Damage(damage))
}

pub(crate) fn one_group(spec: &'static TableSpec, group: RowGroup) -> StoredTable {
    StoredTable {
        spec,
        groups: vec![group],
    }
}

const TEAM_UNKNOWN: &str = "a team is neither a nor b";

fn team_name(team: Team) -> &'static str {
    match team {
        Team::A => "a",
        Team::B => "b",
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::T => "t",
        Side::Ct => "ct",
    }
}

fn presence_number(presence: Presence) -> i32 {
    match presence {
        Presence::Absent => 0,
        Presence::T => 1,
        Presence::Ct => 2,
    }
}

pub(crate) fn fact_tables(facts: &MatchFacts) -> Vec<StoredTable> {
    let mut tables = vec![
        one_group(&PLAYERS, player_rows(&facts.players)),
        one_group(&ROUNDS, round_rows(&facts.rounds)),
        one_group(&KILLS, kill_rows(&facts.kills)),
        StoredTable {
            spec: &TICKS,
            groups: facts.ticks.iter().map(round_tick_rows).collect(),
        },
        one_group(&NAMES, name_rows(&facts.names)),
    ];
    tables.extend(event_tables(&facts.events));
    tables
}
