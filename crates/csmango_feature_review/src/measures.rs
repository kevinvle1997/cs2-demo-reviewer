use csmango_engine::{
    Metric, MetricKind, OpenMatch, PEEK_KINDS, PeekKind, PeekMeasure, PlayerSlot, Words, metric_key,
};

use crate::queue::plain;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetricLine {
    pub name: String,
    pub value: String,
}

/// What the rules measured for one player over the open match, in the
/// order of the metric kinds. A metric with nothing counted is left out,
/// and so are the peek counts, which read as a table of their own.
pub fn metric_lines(open: &OpenMatch, player: PlayerSlot, words: &Words) -> Vec<MetricLine> {
    let own = open.metrics.iter().filter(|metric| metric.player == player);
    own.filter(|metric| !matches!(metric.kind, MetricKind::Peek(..)))
        .filter_map(|metric| {
            let share = metric.share()?;
            Some(MetricLine {
                name: words.sentence(&plain(format!("metric_{}", metric_key(metric.kind)))),
                value: format!("{:.0}% of {}", share * 100.0, metric.whole),
            })
        })
        .collect()
}

/// The headings over the cells of a `PeekLine`, in order. "Still" is
/// the peeks shot from whose first bullet left standing still.
pub const PEEK_HEADINGS: [&str; 5] = ["Times", "Shot at", "Won", "Lost", "Still"];

/// How many peeks of each kind the player made over the open match, in
/// the order of `PEEK_KINDS`.
pub fn peek_counts(open: &OpenMatch, player: PlayerSlot) -> [u32; 3] {
    PEEK_KINDS.map(|kind| {
        let times = MetricKind::Peek(kind, PeekMeasure::ShotAt);
        let is_it = |metric: &&Metric| metric.player == player && metric.kind == times;
        open.metrics
            .iter()
            .find(is_it)
            .map_or(0, |metric| metric.whole)
    })
}

/// One kind of peek, for one player over the open match: how many there
/// were, how many an enemy fired at, the fights won and lost from them,
/// and how many of the peeks shot from had their first bullet fired
/// standing still.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeekLine {
    pub kind: PeekKind,
    pub name: String,
    pub cells: [String; 5],
}

/// One line for each kind of peek, or none when the player made no peek.
pub fn peek_lines(open: &OpenMatch, player: PlayerSlot, words: &Words) -> Vec<PeekLine> {
    let lines: Vec<PeekLine> = PEEK_KINDS
        .into_iter()
        .map(|kind| peek_line(open, (player, kind), words))
        .collect();
    let made_one = lines.iter().any(|line| line.cells[0] != "0");
    if made_one { lines } else { Vec::new() }
}

fn peek_line(open: &OpenMatch, (player, kind): (PlayerSlot, PeekKind), words: &Words) -> PeekLine {
    let measured = |measure: PeekMeasure| {
        let is_it = |metric: &&Metric| {
            metric.player == player && metric.kind == MetricKind::Peek(kind, measure)
        };
        let metric = open.metrics.iter().find(is_it);
        metric.map(|metric| (metric.part, metric.whole))
    };
    let count = |measure| measured(measure).unwrap_or_default();
    let (shot_at, times) = count(PeekMeasure::ShotAt);
    let (won, lost) = (
        count(PeekMeasure::FightsWon).0,
        count(PeekMeasure::FightsLost).0,
    );
    let still = measured(PeekMeasure::Stopped)
        .map_or_else(|| "–".to_owned(), |(part, whole)| format!("{part}/{whole}"));
    PeekLine {
        kind,
        name: words.sentence(&plain(format!("peek_{}", peek_key(kind)))),
        cells: [
            times.to_string(),
            shot_at.to_string(),
            won.to_string(),
            lost.to_string(),
            still,
        ],
    }
}

fn peek_key(kind: PeekKind) -> &'static str {
    match kind {
        PeekKind::Jiggle => "jiggle",
        PeekKind::TightSwing => "tight_swing",
        PeekKind::WideSwing => "wide_swing",
    }
}
