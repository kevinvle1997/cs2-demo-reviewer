use crate::aim_view::FightEnd;
use crate::constants::{JIGGLE_BACK_SECONDS, WIDE_SWING_UNITS};
use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, TICKS};
use crate::finding::Finding;
use crate::metric::{Metric, MetricKind, PEEK_KINDS, PeekMeasure, metric_per_player};
use crate::peeks::{PeekKind, PeekLimits, PeekOutcome, match_peeks};
use crate::rule::{Rule, RuleInput, RuleSpec, ThresholdSpec, Unit};
use crate::table::TableSpec;
use crate::tuning::{Tuning, rule_limits};

/// Measures how each player peeks, and flags nothing: a peek is neither
/// right nor wrong on its own.
pub(crate) struct Peeks;

static READS: [&TableSpec; 4] = [&TICKS, &SHOTS, &DAMAGES, &KILLS];

static THRESHOLDS: [ThresholdSpec; 2] = [
    // A player is about 32 units wide. A swing that stops within two and a
    // half of them stays close to its corner; one that runs on past that
    // shows itself wide.
    ThresholdSpec {
        key: "wide_swing_units",
        default: WIDE_SWING_UNITS,
        min: 40.0,
        max: 200.0,
        unit: Unit::Units,
    },
    // A jiggle is out and straight back in: three quarters of a second is
    // the time to see and not be seen for long.
    ThresholdSpec {
        key: "jiggle_back_seconds",
        default: JIGGLE_BACK_SECONDS,
        min: 0.25,
        max: 1.5,
        unit: Unit::Seconds,
    },
];

static METRICS: [MetricKind; 12] = [
    MetricKind::Peek(PeekKind::Jiggle, PeekMeasure::ShotAt),
    MetricKind::Peek(PeekKind::Jiggle, PeekMeasure::FightsWon),
    MetricKind::Peek(PeekKind::Jiggle, PeekMeasure::FightsLost),
    MetricKind::Peek(PeekKind::Jiggle, PeekMeasure::Stopped),
    MetricKind::Peek(PeekKind::TightSwing, PeekMeasure::ShotAt),
    MetricKind::Peek(PeekKind::TightSwing, PeekMeasure::FightsWon),
    MetricKind::Peek(PeekKind::TightSwing, PeekMeasure::FightsLost),
    MetricKind::Peek(PeekKind::TightSwing, PeekMeasure::Stopped),
    MetricKind::Peek(PeekKind::WideSwing, PeekMeasure::ShotAt),
    MetricKind::Peek(PeekKind::WideSwing, PeekMeasure::FightsWon),
    MetricKind::Peek(PeekKind::WideSwing, PeekMeasure::FightsLost),
    MetricKind::Peek(PeekKind::WideSwing, PeekMeasure::Stopped),
];

static SPEC: RuleSpec = RuleSpec {
    key: "peeks",
    version: 1,
    reads: &READS,
    flags: &[],
    thresholds: &THRESHOLDS,
    metrics: &METRICS,
};

/// The peek thresholds as tuned: what the Peeks screen and the clips of
/// peeks read peeks with, so that they find the peeks the counts count.
pub fn peek_limits(tuning: &Tuning) -> PeekLimits {
    let limits = rule_limits(&Peeks, tuning);
    let value = |at: usize, default: f32| limits.get(at).copied().unwrap_or(default);
    PeekLimits {
        wide_units: value(0, WIDE_SWING_UNITS),
        back_seconds: value(1, JIGGLE_BACK_SECONDS),
    }
}

impl Rule for Peeks {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, _input: &RuleInput<'_>, _limits: &[f32]) -> Vec<Finding> {
        Vec::new()
    }

    fn measure(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Metric> {
        let &[wide_units, back_seconds] = limits else {
            return Vec::new();
        };
        let limits = PeekLimits {
            wide_units,
            back_seconds,
        };

        let peeks = match_peeks(input.facts, input.model, limits);
        PEEK_KINDS
            .into_iter()
            .flat_map(|kind| kind_metrics(&peeks, kind))
            .collect()
    }
}

fn kind_metrics(peeks: &[PeekOutcome], kind: PeekKind) -> Vec<Metric> {
    let of_kind = || peeks.iter().filter(move |found| found.peek.kind == kind);
    let fights = || of_kind().filter_map(|found| Some((found.peek.player, found.fight?.end)));
    let measure = |measure| MetricKind::Peek(kind, measure);
    [
        metric_per_player(
            measure(PeekMeasure::ShotAt),
            of_kind().map(|found| (found.peek.player, found.shot_at)),
        ),
        metric_per_player(
            measure(PeekMeasure::FightsWon),
            fights().map(|(player, end)| (player, end == FightEnd::Won)),
        ),
        metric_per_player(
            measure(PeekMeasure::FightsLost),
            fights().map(|(player, end)| (player, end == FightEnd::Lost)),
        ),
        metric_per_player(
            measure(PeekMeasure::Stopped),
            of_kind().filter_map(|found| Some((found.peek.player, found.stopped?))),
        ),
    ]
    .concat()
}
