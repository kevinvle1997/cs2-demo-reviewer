//! A metric: one number a rule measures for one player over a whole
//! match, kept as the two counts it is a share of. Metrics are stored
//! beside the findings, so the table's declaration and both directions
//! are here too.

use strum::{EnumIter, IntoEnumIterator};

use crate::facts::column;
use crate::table::{
    Column, ColumnKind, Damage, Packing, Reading, RowGroup, StoredTable, TableSpec,
};
use crate::types::PlayerSlot;

/// What a metric counts. A kind's name is stored with the match, so it is
/// never renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter)]
pub enum MetricKind {
    /// Bullets fired slowly enough to be accurate, of all bullets fired.
    AccurateSpeedShots,
    /// First bullets that landed, of first bullets meant for an enemy.
    FirstBulletHits,
    /// Later bullets of a spray that landed, of those meant for an enemy.
    SprayHits,
}

pub fn metric_key(kind: MetricKind) -> &'static str {
    match kind {
        MetricKind::AccurateSpeedShots => "accurate_speed_shots",
        MetricKind::FirstBulletHits => "first_bullet_hits",
        MetricKind::SprayHits => "spray_hits",
    }
}

fn metric_named(key: &str) -> Option<MetricKind> {
    MetricKind::iter().find(|kind| metric_key(*kind) == key)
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
    /// From 0 to 1. `None` when there was nothing to count.
    pub fn share(&self) -> Option<f32> {
        (self.whole > 0).then(|| self.part as f32 / self.whole as f32)
    }
}

/// One metric for each player who has something to count, from a list of
/// what each counted thing was: whose it was, and whether it is in the part.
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
