use crate::decoded::{Presence, SampleAt};
use crate::demo::DemoHeader;
use crate::event_facts::{EventFacts, event_tables};
use crate::table::{
    Column, ColumnKind, ColumnSpec, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::{PlayerSlot, Side, SteamId, Team, Tick};

/// The fact tables of one match: what the demo says, shaped for storage.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchFacts {
    pub header: DemoHeader,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub kills: Vec<KillFact>,
    /// One entry per round, in round order.
    pub ticks: Vec<RoundTicks>,
    pub events: EventFacts,
    /// The weapon and place names the tick columns point into.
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
    /// Counted from 1.
    pub number: u16,
    pub start: Tick,
    pub freeze_end: Tick,
    pub end: Tick,
    /// The last tick that belongs to this round: the tick before the next
    /// round starts.
    pub last: Tick,
    pub winner: Side,
    /// The team on the T side this round. With it a round's score and each
    /// player's side are known without reading a tick.
    pub t_team: Team,
    /// Who was in the round when it went live: bit `n` is set for the
    /// player in slot `n`.
    pub lineup: u16,
    /// The game's own word for how the round ended.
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
}

/// Rounds won by each team.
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
    /// `None` when the world did it: a fall, the bomb.
    pub attacker: Option<PlayerSlot>,
    pub assister: Option<PlayerSlot>,
    /// The game's own name for the weapon, until the weapon table exists.
    pub weapon: String,
    pub headshot: bool,
    /// The assister's part was a flash, not damage.
    pub flash_assist: bool,
}

/// Every tick of one round for every player, as columns. There is a row for
/// each player at each tick whether or not the player was there, sorted by
/// player then tick, so a sample is found by arithmetic: see `row`.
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
    /// An index into the match's names: the weapon in the player's hands.
    pub weapon: Vec<u16>,
    /// How long the flash that last hit the player lasts, in seconds.
    pub flash_seconds: Vec<f32>,
    pub scoped: Vec<bool>,
    /// An index into the match's names: where the player stands.
    pub place: Vec<u16>,
    pub alive: Vec<bool>,
    pub presence: Vec<Presence>,
    /// How far down the player is crouched, from 0 (standing) to 255.
    pub duck: Vec<u8>,
    pub airborne: Vec<bool>,
    pub walking: Vec<bool>,
    /// The movement and fire keys held down: see `Keys`.
    pub keys: Vec<u8>,
    /// Who has the player on their radar: bit `n` is set for the player
    /// in slot `n`. The game's own rough check, a few ticks behind.
    pub spotted_by: Vec<u16>,
}

impl RoundTicks {
    /// A round in which nobody has been seen yet.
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

    /// Copies one decoded sample into a row of every column.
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

    /// Where a player's sample at a tick sits in every column, or `None`
    /// outside the round.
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

/// The weapon and place names the tick table's two index columns point
/// into, in index order.
pub(crate) static NAMES: TableSpec = TableSpec {
    file: "names.parquet",
    columns: &[column("name", ColumnKind::Texts, Packing::Plain)],
};

/// In a column that names a player, the world.
const NO_PLAYER: i32 = -1;

pub(crate) fn player_rows(players: &[PlayerFact]) -> RowGroup {
    let column = |value: fn(&PlayerFact) -> i32| players.iter().map(value).collect();
    vec![
        Column::Ints(column(|player| i32::from(player.slot.0))),
        Column::Longs(
            players
                .iter()
                .map(|player| player.steam_id.0.cast_signed())
                .collect(),
        ),
        Column::Texts(players.iter().map(|player| player.name.clone()).collect()),
        Column::Texts(
            players
                .iter()
                .map(|player| team_name(player.team))
                .collect(),
        ),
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
            team: team_named(&team[row])?,
        })
    };
    (0..slot.len()).map(player).collect()
}

pub(crate) fn round_rows(rounds: &[RoundFact]) -> RowGroup {
    let column = |value: fn(&RoundFact) -> i32| rounds.iter().map(value).collect();
    vec![
        Column::Ints(column(|round| i32::from(round.number))),
        Column::Ints(column(|round| round.start.0)),
        Column::Ints(column(|round| round.freeze_end.0)),
        Column::Ints(column(|round| round.end.0)),
        Column::Ints(column(|round| round.last.0)),
        Column::Texts(rounds.iter().map(|round| side_name(round.winner)).collect()),
        Column::Texts(rounds.iter().map(|round| team_name(round.t_team)).collect()),
        Column::Ints(column(|round| i32::from(round.lineup))),
        Column::Texts(rounds.iter().map(|round| round.reason.clone()).collect()),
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
            winner: side_named(&winner[row])?,
            t_team: team_named(&t_team[row])?,
            lineup: u16::try_from(lineup[row]).map_err(|_| Damage("a lineup is out of range"))?,
            reason: reason[row].clone(),
        })
    };
    (0..number.len()).map(round).collect()
}

pub(crate) fn kill_rows(kills: &[KillFact]) -> RowGroup {
    let column = |value: fn(&KillFact) -> i32| kills.iter().map(value).collect();
    vec![
        Column::Ints(column(|kill| i32::from(kill.round))),
        Column::Ints(column(|kill| kill.tick.0)),
        Column::Ints(column(|kill| i32::from(kill.victim.0))),
        Column::Ints(column(|kill| slot_number(kill.attacker))),
        Column::Ints(column(|kill| slot_number(kill.assister))),
        Column::Texts(kills.iter().map(|kill| kill.weapon.clone()).collect()),
        Column::Flags(kills.iter().map(|kill| kill.headshot).collect()),
        Column::Flags(kills.iter().map(|kill| kill.flash_assist).collect()),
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
        Column::Ints(round.presence.iter().map(presence_number).collect()),
        small(&round.duck),
        Column::Flags(round.airborne.clone()),
        Column::Flags(round.walking.clone()),
        small(&round.keys),
        index(&round.spotted_by),
    ]
}

/// A round's tick columns as they are read, before they are checked.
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

/// The round, its first tick, and how many players and ticks it has.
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
            .map(presence_from)
            .collect::<Result<_, _>>()?,
        duck: narrowed(columns.duck, "a crouch is out of range")?,
        airborne: columns.airborne,
        walking: columns.walking,
        keys: narrowed(columns.keys, "a set of keys is out of range")?,
        spotted_by: narrowed(columns.spotted_by, "a set of spotters is out of range")?,
    })
}

/// A column of whole numbers as the narrower type it is kept in.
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

fn team_name(team: Team) -> String {
    match team {
        Team::A => "a".to_owned(),
        Team::B => "b".to_owned(),
    }
}

fn team_named(name: &str) -> Result<Team, Damage> {
    match name {
        "a" => Ok(Team::A),
        "b" => Ok(Team::B),
        _ => Err(Damage("a team is neither a nor b")),
    }
}

fn side_name(side: Side) -> String {
    match side {
        Side::T => "t".to_owned(),
        Side::Ct => "ct".to_owned(),
    }
}

fn side_named(name: &str) -> Result<Side, Damage> {
    match name {
        "t" => Ok(Side::T),
        "ct" => Ok(Side::Ct),
        _ => Err(Damage("a side is neither t nor ct")),
    }
}

fn presence_number(presence: &Presence) -> i32 {
    match presence {
        Presence::Absent => 0,
        Presence::T => 1,
        Presence::Ct => 2,
    }
}

fn presence_from(number: i32) -> Result<Presence, Damage> {
    match number {
        0 => Ok(Presence::Absent),
        1 => Ok(Presence::T),
        2 => Ok(Presence::Ct),
        _ => Err(Damage("a presence is none of absent, T and CT")),
    }
}

pub(crate) fn fact_tables(facts: &MatchFacts) -> Vec<StoredTable> {
    let mut tables = vec![
        StoredTable {
            spec: &PLAYERS,
            groups: vec![player_rows(&facts.players)],
        },
        StoredTable {
            spec: &ROUNDS,
            groups: vec![round_rows(&facts.rounds)],
        },
        StoredTable {
            spec: &KILLS,
            groups: vec![kill_rows(&facts.kills)],
        },
        StoredTable {
            spec: &TICKS,
            groups: facts.ticks.iter().map(round_tick_rows).collect(),
        },
        StoredTable {
            spec: &NAMES,
            groups: vec![name_rows(&facts.names)],
        },
    ];
    tables.extend(event_tables(&facts.events));
    tables
}
