//! The fact tables with a row per thing that happened: damage, shots,
//! blinds, grenades and their paths, the bomb and purchases. Each has its
//! declaration, then both directions, with the columns in declared order
//! in all three.

use crate::decoded::{BombMoment, Bullet, GrenadeKind};
use crate::facts::{column, round_number, slot_from, slot_number};
use crate::table::{
    Column, ColumnKind, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::{PlayerSlot, Tick};

/// The event tables of one match, each in tick order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventFacts {
    pub damages: Vec<DamageFact>,
    pub shots: Vec<ShotFact>,
    pub blinds: Vec<BlindFact>,
    pub grenades: Vec<GrenadeFact>,
    pub paths: GrenadePaths,
    pub bomb: Vec<BombFact>,
    pub purchases: Vec<PurchaseFact>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DamageFact {
    pub round: u16,
    pub tick: Tick,
    pub victim: PlayerSlot,
    /// `None` when the world did it: a fall, the bomb, a fire nobody owns.
    pub attacker: Option<PlayerSlot>,
    pub weapon: String,
    /// As the game reports it, which can be more than the victim had left.
    pub health_damage: u16,
    pub armor_damage: u16,
    pub hit_group: String,
    pub health_left: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShotFact {
    pub round: u16,
    pub tick: Tick,
    pub shooter: PlayerSlot,
    pub weapon: String,
    /// Where the bullet went, when the weapon fired one and the demo says.
    pub bullet: Option<Bullet>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlindFact {
    pub round: u16,
    pub tick: Tick,
    pub victim: PlayerSlot,
    pub attacker: Option<PlayerSlot>,
    pub seconds: f32,
}

/// One thrown grenade, from the hand to the end of what it did.
#[derive(Clone, Debug, PartialEq)]
pub struct GrenadeFact {
    pub round: u16,
    pub kind: GrenadeKind,
    pub thrower: Option<PlayerSlot>,
    /// The first tick it was seen in the air.
    pub thrown: Tick,
    /// When it went off or started. `None` for one that never did: the
    /// round ended first, or a fire grenade burnt out in the air.
    pub effect: Option<Tick>,
    /// When a smoke, fire or decoy ended, if the demo says.
    pub ended: Option<Tick>,
    /// Where it went off, or where it was last seen.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Its flight: this many rows of the path table, from this row on.
    pub path_start: u32,
    pub path_rows: u32,
}

/// Where every grenade was at each tick of its flight, as columns. A
/// grenade names its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GrenadePaths {
    pub tick: Vec<Tick>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    A,
    B,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BombFact {
    pub round: u16,
    pub tick: Tick,
    pub moment: BombMoment,
    pub player: Option<PlayerSlot>,
    /// Known once the bomb is being planted.
    pub site: Option<Site>,
    /// Where the player stood, which is where the bomb is. An explosion
    /// names nobody and is where the plant was.
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PurchaseFact {
    pub round: u16,
    pub tick: Tick,
    pub buyer: PlayerSlot,
    pub item: String,
    pub cost: u16,
    pub sold: bool,
}

pub(crate) static DAMAGES: TableSpec = TableSpec {
    file: "damages.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("victim", ColumnKind::Ints, Packing::Plain),
        column("attacker", ColumnKind::Ints, Packing::Plain),
        column("weapon", ColumnKind::Texts, Packing::Dictionary),
        column("health_damage", ColumnKind::Ints, Packing::Plain),
        column("armor_damage", ColumnKind::Ints, Packing::Plain),
        column("hit_group", ColumnKind::Texts, Packing::Dictionary),
        column("health_left", ColumnKind::Ints, Packing::Plain),
    ],
};

pub(crate) static SHOTS: TableSpec = TableSpec {
    file: "shots.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("shooter", ColumnKind::Ints, Packing::Plain),
        column("weapon", ColumnKind::Texts, Packing::Dictionary),
        column("has_bullet", ColumnKind::Flags, Packing::Plain),
        column("x", ColumnKind::Floats, Packing::Plain),
        column("y", ColumnKind::Floats, Packing::Plain),
        column("z", ColumnKind::Floats, Packing::Plain),
        column("pitch", ColumnKind::Floats, Packing::Plain),
        column("yaw", ColumnKind::Floats, Packing::Plain),
        column("inaccuracy", ColumnKind::Floats, Packing::Plain),
        column("recoil_index", ColumnKind::Floats, Packing::Plain),
    ],
};

pub(crate) static BLINDS: TableSpec = TableSpec {
    file: "blinds.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("victim", ColumnKind::Ints, Packing::Plain),
        column("attacker", ColumnKind::Ints, Packing::Plain),
        column("seconds", ColumnKind::Floats, Packing::Plain),
    ],
};

pub(crate) static GRENADES: TableSpec = TableSpec {
    file: "grenades.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("kind", ColumnKind::Texts, Packing::Dictionary),
        column("thrower", ColumnKind::Ints, Packing::Plain),
        column("thrown", ColumnKind::Ints, Packing::Deltas),
        column("effect", ColumnKind::Ints, Packing::Plain),
        column("ended", ColumnKind::Ints, Packing::Plain),
        column("x", ColumnKind::Floats, Packing::Plain),
        column("y", ColumnKind::Floats, Packing::Plain),
        column("z", ColumnKind::Floats, Packing::Plain),
        column("path_start", ColumnKind::Ints, Packing::Deltas),
        column("path_rows", ColumnKind::Ints, Packing::Plain),
    ],
};

pub(crate) static GRENADE_PATHS: TableSpec = TableSpec {
    file: "grenade_paths.parquet",
    columns: &[
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("x", ColumnKind::Floats, Packing::SplitBytes),
        column("y", ColumnKind::Floats, Packing::SplitBytes),
        column("z", ColumnKind::Floats, Packing::SplitBytes),
    ],
};

pub(crate) static BOMB: TableSpec = TableSpec {
    file: "bomb.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("moment", ColumnKind::Texts, Packing::Dictionary),
        column("player", ColumnKind::Ints, Packing::Plain),
        column("site", ColumnKind::Texts, Packing::Dictionary),
        column("x", ColumnKind::Floats, Packing::Plain),
        column("y", ColumnKind::Floats, Packing::Plain),
        column("z", ColumnKind::Floats, Packing::Plain),
    ],
};

pub(crate) static PURCHASES: TableSpec = TableSpec {
    file: "purchases.parquet",
    columns: &[
        column("round", ColumnKind::Ints, Packing::Deltas),
        column("tick", ColumnKind::Ints, Packing::Deltas),
        column("buyer", ColumnKind::Ints, Packing::Plain),
        column("item", ColumnKind::Texts, Packing::Dictionary),
        column("cost", ColumnKind::Ints, Packing::Plain),
        column("sold", ColumnKind::Flags, Packing::Plain),
    ],
};

/// In a column that holds a tick, no tick.
const NO_TICK: i32 = -1;

/// A column of whole numbers, one per row.
fn ints<T>(rows: &[T], value: fn(&T) -> i32) -> Column {
    Column::Ints(rows.iter().map(value).collect())
}

fn floats<T>(rows: &[T], value: fn(&T) -> f32) -> Column {
    Column::Floats(rows.iter().map(value).collect())
}

fn texts<T>(rows: &[T], value: fn(&T) -> String) -> Column {
    Column::Texts(rows.iter().map(value).collect())
}

fn flags<T>(rows: &[T], value: fn(&T) -> bool) -> Column {
    Column::Flags(rows.iter().map(value).collect())
}

fn damage_rows(damages: &[DamageFact]) -> RowGroup {
    vec![
        ints(damages, |damage| i32::from(damage.round)),
        ints(damages, |damage| damage.tick.0),
        ints(damages, |damage| i32::from(damage.victim.0)),
        ints(damages, |damage| slot_number(damage.attacker)),
        texts(damages, |damage| damage.weapon.clone()),
        ints(damages, |damage| i32::from(damage.health_damage)),
        ints(damages, |damage| i32::from(damage.armor_damage)),
        texts(damages, |damage| damage.hit_group.clone()),
        ints(damages, |damage| i32::from(damage.health_left)),
    ]
}

pub(crate) fn damages_from(group: RowGroup) -> Result<Vec<DamageFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick, victim) = (read.ints()?, read.ints()?, read.ints()?);
    let (attacker, weapon) = (read.ints()?, read.texts()?);
    let (health_damage, armor_damage) = (read.ints()?, read.ints()?);
    let (hit_group, health_left) = (read.texts()?, read.ints()?);
    let damage = |row: usize| {
        Ok(DamageFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            victim: slot_from(victim[row])?.ok_or(Damage("a hit has no victim"))?,
            attacker: slot_from(attacker[row])?,
            weapon: weapon[row].clone(),
            health_damage: small(health_damage[row])?,
            armor_damage: small(armor_damage[row])?,
            hit_group: hit_group[row].clone(),
            health_left: u8::try_from(health_left[row])
                .map_err(|_| Damage("a health is out of range"))?,
        })
    };
    (0..round.len()).map(damage).collect()
}

/// A shot with no bullet keeps zeros in the bullet's columns.
fn shot_rows(shots: &[ShotFact]) -> RowGroup {
    let of_bullet = |value: fn(&Bullet) -> f32| {
        let column = shots
            .iter()
            .map(|shot| shot.bullet.as_ref().map_or(0.0, value));
        Column::Floats(column.collect())
    };
    vec![
        ints(shots, |shot| i32::from(shot.round)),
        ints(shots, |shot| shot.tick.0),
        ints(shots, |shot| i32::from(shot.shooter.0)),
        texts(shots, |shot| shot.weapon.clone()),
        flags(shots, |shot| shot.bullet.is_some()),
        of_bullet(|bullet| bullet.x),
        of_bullet(|bullet| bullet.y),
        of_bullet(|bullet| bullet.z),
        of_bullet(|bullet| bullet.pitch),
        of_bullet(|bullet| bullet.yaw),
        of_bullet(|bullet| bullet.inaccuracy),
        of_bullet(|bullet| bullet.recoil_index),
    ]
}

pub(crate) fn shots_from(group: RowGroup) -> Result<Vec<ShotFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick) = (read.ints()?, read.ints()?);
    let (shooter, weapon, has_bullet) = (read.ints()?, read.texts()?, read.flags()?);
    let origin = [read.floats()?, read.floats()?, read.floats()?];
    let (pitch, yaw) = (read.floats()?, read.floats()?);
    let (inaccuracy, recoil_index) = (read.floats()?, read.floats()?);
    let bullet = |row: usize| Bullet {
        x: origin[0][row],
        y: origin[1][row],
        z: origin[2][row],
        pitch: pitch[row],
        yaw: yaw[row],
        inaccuracy: inaccuracy[row],
        recoil_index: recoil_index[row],
    };
    let shot = |row: usize| {
        Ok(ShotFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            shooter: slot_from(shooter[row])?.ok_or(Damage("a shot has no shooter"))?,
            weapon: weapon[row].clone(),
            bullet: has_bullet[row].then(|| bullet(row)),
        })
    };
    (0..round.len()).map(shot).collect()
}

fn blind_rows(blinds: &[BlindFact]) -> RowGroup {
    vec![
        ints(blinds, |blind| i32::from(blind.round)),
        ints(blinds, |blind| blind.tick.0),
        ints(blinds, |blind| i32::from(blind.victim.0)),
        ints(blinds, |blind| slot_number(blind.attacker)),
        floats(blinds, |blind| blind.seconds),
    ]
}

pub(crate) fn blinds_from(group: RowGroup) -> Result<Vec<BlindFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick, victim) = (read.ints()?, read.ints()?, read.ints()?);
    let (attacker, seconds) = (read.ints()?, read.floats()?);
    let blind = |row: usize| {
        Ok(BlindFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            victim: slot_from(victim[row])?.ok_or(Damage("a blind has no victim"))?,
            attacker: slot_from(attacker[row])?,
            seconds: seconds[row],
        })
    };
    (0..round.len()).map(blind).collect()
}

fn grenade_rows(grenades: &[GrenadeFact]) -> RowGroup {
    vec![
        ints(grenades, |grenade| i32::from(grenade.round)),
        texts(grenades, |grenade| kind_name(grenade.kind).to_owned()),
        ints(grenades, |grenade| slot_number(grenade.thrower)),
        ints(grenades, |grenade| grenade.thrown.0),
        ints(grenades, |grenade| tick_number(grenade.effect)),
        ints(grenades, |grenade| tick_number(grenade.ended)),
        floats(grenades, |grenade| grenade.x),
        floats(grenades, |grenade| grenade.y),
        floats(grenades, |grenade| grenade.z),
        ints(grenades, |grenade| grenade.path_start.cast_signed()),
        ints(grenades, |grenade| grenade.path_rows.cast_signed()),
    ]
}

pub(crate) fn grenades_from(group: RowGroup) -> Result<Vec<GrenadeFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, kind, thrower) = (read.ints()?, read.texts()?, read.ints()?);
    let (thrown, effect, ended) = (read.ints()?, read.ints()?, read.ints()?);
    let (x, y, z) = (read.floats()?, read.floats()?, read.floats()?);
    let (path_start, path_rows) = (read.ints()?, read.ints()?);
    let grenade = |row: usize| {
        Ok(GrenadeFact {
            round: round_number(round[row])?,
            kind: kind_named(&kind[row])?,
            thrower: slot_from(thrower[row])?,
            thrown: Tick(thrown[row]),
            effect: tick_from(effect[row]),
            ended: tick_from(ended[row]),
            x: x[row],
            y: y[row],
            z: z[row],
            path_start: row_count(path_start[row])?,
            path_rows: row_count(path_rows[row])?,
        })
    };
    (0..round.len()).map(grenade).collect()
}

fn path_rows(paths: &GrenadePaths) -> RowGroup {
    vec![
        Column::Ints(paths.tick.iter().map(|tick| tick.0).collect()),
        Column::Floats(paths.x.clone()),
        Column::Floats(paths.y.clone()),
        Column::Floats(paths.z.clone()),
    ]
}

pub(crate) fn paths_from(group: RowGroup) -> Result<GrenadePaths, Damage> {
    let mut read = Reading::of(group);
    let tick = read.ints()?.into_iter().map(Tick).collect();
    Ok(GrenadePaths {
        tick,
        x: read.floats()?,
        y: read.floats()?,
        z: read.floats()?,
    })
}

fn bomb_rows(bomb: &[BombFact]) -> RowGroup {
    vec![
        ints(bomb, |event| i32::from(event.round)),
        ints(bomb, |event| event.tick.0),
        texts(bomb, |event| moment_name(event.moment).to_owned()),
        ints(bomb, |event| slot_number(event.player)),
        texts(bomb, |event| site_name(event.site).to_owned()),
        floats(bomb, |event| event.x),
        floats(bomb, |event| event.y),
        floats(bomb, |event| event.z),
    ]
}

pub(crate) fn bomb_from(group: RowGroup) -> Result<Vec<BombFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick, moment) = (read.ints()?, read.ints()?, read.texts()?);
    let (player, site) = (read.ints()?, read.texts()?);
    let (x, y, z) = (read.floats()?, read.floats()?, read.floats()?);
    let event = |row: usize| {
        Ok(BombFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            moment: moment_named(&moment[row])?,
            player: slot_from(player[row])?,
            site: site_named(&site[row])?,
            x: x[row],
            y: y[row],
            z: z[row],
        })
    };
    (0..round.len()).map(event).collect()
}

fn purchase_rows(purchases: &[PurchaseFact]) -> RowGroup {
    vec![
        ints(purchases, |purchase| i32::from(purchase.round)),
        ints(purchases, |purchase| purchase.tick.0),
        ints(purchases, |purchase| i32::from(purchase.buyer.0)),
        texts(purchases, |purchase| purchase.item.clone()),
        ints(purchases, |purchase| i32::from(purchase.cost)),
        flags(purchases, |purchase| purchase.sold),
    ]
}

pub(crate) fn purchases_from(group: RowGroup) -> Result<Vec<PurchaseFact>, Damage> {
    let mut read = Reading::of(group);
    let (round, tick, buyer) = (read.ints()?, read.ints()?, read.ints()?);
    let (item, cost, sold) = (read.texts()?, read.ints()?, read.flags()?);
    let purchase = |row: usize| {
        Ok(PurchaseFact {
            round: round_number(round[row])?,
            tick: Tick(tick[row]),
            buyer: slot_from(buyer[row])?.ok_or(Damage("a purchase has no buyer"))?,
            item: item[row].clone(),
            cost: small(cost[row])?,
            sold: sold[row],
        })
    };
    (0..round.len()).map(purchase).collect()
}

fn small(number: i32) -> Result<u16, Damage> {
    u16::try_from(number).map_err(|_| Damage("a small number is out of range"))
}

fn row_count(number: i32) -> Result<u32, Damage> {
    u32::try_from(number).map_err(|_| Damage("a row count is out of range"))
}

fn tick_number(tick: Option<Tick>) -> i32 {
    tick.map_or(NO_TICK, |tick| tick.0)
}

fn tick_from(number: i32) -> Option<Tick> {
    (number != NO_TICK).then_some(Tick(number))
}

fn kind_name(kind: GrenadeKind) -> &'static str {
    match kind {
        GrenadeKind::Flash => "flash",
        GrenadeKind::He => "he",
        GrenadeKind::Smoke => "smoke",
        GrenadeKind::Fire => "fire",
        GrenadeKind::Decoy => "decoy",
    }
}

fn kind_named(name: &str) -> Result<GrenadeKind, Damage> {
    match name {
        "flash" => Ok(GrenadeKind::Flash),
        "he" => Ok(GrenadeKind::He),
        "smoke" => Ok(GrenadeKind::Smoke),
        "fire" => Ok(GrenadeKind::Fire),
        "decoy" => Ok(GrenadeKind::Decoy),
        _ => Err(Damage("a grenade is of no known kind")),
    }
}

fn moment_name(moment: BombMoment) -> &'static str {
    match moment {
        BombMoment::PickedUp => "picked_up",
        BombMoment::Dropped => "dropped",
        BombMoment::PlantStarted => "plant_started",
        BombMoment::Planted => "planted",
        BombMoment::DefuseStarted => "defuse_started",
        BombMoment::Defused => "defused",
        BombMoment::Exploded => "exploded",
    }
}

fn moment_named(name: &str) -> Result<BombMoment, Damage> {
    match name {
        "picked_up" => Ok(BombMoment::PickedUp),
        "dropped" => Ok(BombMoment::Dropped),
        "plant_started" => Ok(BombMoment::PlantStarted),
        "planted" => Ok(BombMoment::Planted),
        "defuse_started" => Ok(BombMoment::DefuseStarted),
        "defused" => Ok(BombMoment::Defused),
        "exploded" => Ok(BombMoment::Exploded),
        _ => Err(Damage("a bomb event is of no known kind")),
    }
}

fn site_name(site: Option<Site>) -> &'static str {
    match site {
        Some(Site::A) => "a",
        Some(Site::B) => "b",
        None => "",
    }
}

fn site_named(name: &str) -> Result<Option<Site>, Damage> {
    match name {
        "a" => Ok(Some(Site::A)),
        "b" => Ok(Some(Site::B)),
        "" => Ok(None),
        _ => Err(Damage("a bomb site is neither a nor b")),
    }
}

pub(crate) fn event_tables(events: &EventFacts) -> Vec<StoredTable> {
    let one_group = |spec, group| StoredTable {
        spec,
        groups: vec![group],
    };
    vec![
        one_group(&DAMAGES, damage_rows(&events.damages)),
        one_group(&SHOTS, shot_rows(&events.shots)),
        one_group(&BLINDS, blind_rows(&events.blinds)),
        one_group(&GRENADES, grenade_rows(&events.grenades)),
        one_group(&GRENADE_PATHS, path_rows(&events.paths)),
        one_group(&BOMB, bomb_rows(&events.bomb)),
        one_group(&PURCHASES, purchase_rows(&events.purchases)),
    ]
}
