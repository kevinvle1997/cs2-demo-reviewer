use crate::facts::column;
use crate::peeks::PeekKind;
use crate::table::{
    Column, ColumnKind, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::PlayerSlot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricKind {
    AccurateSpeedShots,
    FirstBulletHits,
    SprayHits,
    Peek(PeekKind, PeekMeasure),
}

/// What is counted of one kind of peek.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PeekMeasure {
    /// Of the peeks: those an enemy fired at. Its whole is how many there were.
    ShotAt,
    /// Of the fights the peeks began: those the player won.
    FightsWon,
    /// Of the fights the peeks began: those the player died in.
    FightsLost,
    /// Of the peeks the player shot from: those whose first bullet left
    /// while standing still enough to be accurate.
    Stopped,
}

pub const PEEK_KINDS: [PeekKind; 3] = [PeekKind::Jiggle, PeekKind::TightSwing, PeekKind::WideSwing];

pub const PEEK_MEASURES: [PeekMeasure; 4] = [
    PeekMeasure::ShotAt,
    PeekMeasure::FightsWon,
    PeekMeasure::FightsLost,
    PeekMeasure::Stopped,
];

impl MetricKind {
    /// Every kind, in order.
    pub fn all() -> impl Iterator<Item = Self> {
        let peeks = PEEK_KINDS.into_iter().flat_map(|kind| {
            PEEK_MEASURES
                .into_iter()
                .map(move |measure| Self::Peek(kind, measure))
        });
        [
            Self::AccurateSpeedShots,
            Self::FirstBulletHits,
            Self::SprayHits,
        ]
        .into_iter()
        .chain(peeks)
    }
}

pub fn metric_key(kind: MetricKind) -> &'static str {
    match kind {
        MetricKind::AccurateSpeedShots => "accurate_speed_shots",
        MetricKind::FirstBulletHits => "first_bullet_hits",
        MetricKind::SprayHits => "spray_hits",
        MetricKind::Peek(kind, measure) => peek_key(kind, measure),
    }
}

fn peek_key(kind: PeekKind, measure: PeekMeasure) -> &'static str {
    const KEYS: [[&str; 4]; 3] = [
        [
            "jiggle_shot_at",
            "jiggle_fights_won",
            "jiggle_fights_lost",
            "jiggle_stopped",
        ],
        [
            "tight_swing_shot_at",
            "tight_swing_fights_won",
            "tight_swing_fights_lost",
            "tight_swing_stopped",
        ],
        [
            "wide_swing_shot_at",
            "wide_swing_fights_won",
            "wide_swing_fights_lost",
            "wide_swing_stopped",
        ],
    ];
    let kind = match kind {
        PeekKind::Jiggle => 0,
        PeekKind::TightSwing => 1,
        PeekKind::WideSwing => 2,
    };
    let measure = match measure {
        PeekMeasure::ShotAt => 0,
        PeekMeasure::FightsWon => 1,
        PeekMeasure::FightsLost => 2,
        PeekMeasure::Stopped => 3,
    };
    KEYS[kind][measure]
}

fn metric_named(key: &str) -> Option<MetricKind> {
    MetricKind::all().find(|kind| metric_key(*kind) == key)
}

/// `part` of `whole`: both counts, so that a metric reads back from disk
/// exactly as it was written and can be summed over matches later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Metric {
    pub kind: MetricKind,
    pub player: PlayerSlot,
    pub part: u32,
    pub whole: u32,
}

impl Metric {
    pub fn share(&self) -> Option<f32> {
        (self.whole > 0).then(|| self.part as f32 / self.whole as f32)
    }
}

pub(crate) fn metric_per_player(
    kind: MetricKind,
    counted: impl Iterator<Item = (PlayerSlot, bool)>,
) -> Vec<Metric> {
    let mut metrics: Vec<Metric> = Vec::new();
    for (player, in_the_part) in counted {
        let at = metrics.iter().position(|metric| metric.player == player);
        let at = at.unwrap_or_else(|| {
            metrics.push(Metric {
                kind,
                player,
                part: 0,
                whole: 0,
            });
            metrics.len() - 1
        });
        if let Some(metric) = metrics.get_mut(at) {
            metric.whole += 1;
            metric.part += u32::from(in_the_part);
        }
    }
    metrics
}

pub(crate) static METRICS: TableSpec = TableSpec {
    file: "metrics.parquet",
    columns: &[
        column("metric", ColumnKind::Texts, Packing::Dictionary),
        column("player", ColumnKind::Ints, Packing::Plain),
        column("part", ColumnKind::Ints, Packing::Plain),
        column("whole", ColumnKind::Ints, Packing::Plain),
    ],
};

pub(crate) fn metrics_table(metrics: &[Metric]) -> StoredTable {
    let count = |number: u32| i32::try_from(number).unwrap_or(i32::MAX);
    let ints = |value: &dyn Fn(&Metric) -> i32| Column::Ints(metrics.iter().map(value).collect());
    let group = vec![
        Column::Texts(
            metrics
                .iter()
                .map(|metric| metric_key(metric.kind).to_owned())
                .collect(),
        ),
        ints(&|metric| i32::from(metric.player.0)),
        ints(&|metric| count(metric.part)),
        ints(&|metric| count(metric.whole)),
    ];
    StoredTable {
        spec: &METRICS,
        groups: vec![group],
    }
}

pub(crate) fn metrics_from(group: RowGroup) -> Result<Vec<Metric>, Damage> {
    let mut reading = Reading::of(group);
    let (kinds, players) = (reading.texts()?, reading.ints()?);
    let (parts, wholes) = (reading.ints()?, reading.ints()?);
    let count = |number: i32| u32::try_from(number).map_err(|_| Damage("a metric's count"));
    (0..kinds.len())
        .map(|row| {
            Ok(Metric {
                kind: metric_named(&kinds[row])
                    .ok_or(Damage("a metric this version does not know"))?,
                player: PlayerSlot(
                    u8::try_from(players[row]).map_err(|_| Damage("a metric's player"))?,
                ),
                part: count(parts[row])?,
                whole: count(wholes[row])?,
            })
        })
        .collect()
}
