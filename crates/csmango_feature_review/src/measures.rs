use std::collections::BTreeMap;

use csmango_engine::{Message, OpenMatch, PlayerSlot, Words, metric_key};

/// One metric of one player, in the user's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetricLine {
    pub name: String,
    /// The share as a percentage, with the two counts behind it.
    pub value: String,
}

/// What the rules measured for one player over the open match, in the
/// order of the metric kinds. A metric with nothing counted is left out.
pub fn metric_lines(open: &OpenMatch, player: PlayerSlot, words: &Words) -> Vec<MetricLine> {
    let own = open.metrics.iter().filter(|metric| metric.player == player);
    own.filter_map(|metric| {
        let share = metric.share()?;
        let name = Message {
            key: format!("metric_{}", metric_key(metric.kind)),
            facts: BTreeMap::new(),
        };
        Some(MetricLine {
            name: words.sentence(&name),
            value: format!(
                "{:.0}% ({} of {})",
                share * 100.0,
                metric.part,
                metric.whole
            ),
        })
    })
    .collect()
}
