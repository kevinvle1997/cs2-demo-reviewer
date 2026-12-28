use crate::constants::TICKS_PER_SECOND;
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, Measure, evidence, evidence_against, seconds_measure,
    units_measure,
};
use crate::model::Death;
use crate::rule::{
    FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit, death_finding,
};
use crate::scoreboard::traded_within;
use crate::table::TableSpec;

pub(crate) struct UntradedDeath;

static READS: [&TableSpec; 4] = [&KILLS, &TICKS, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 2] = [
    ThresholdSpec {
        key: "trade_window",
        default: 5.0,
        min: 2.0,
        max: 8.0,
        unit: Unit::Seconds,
        fewer_flags: FewerFlags::Higher,
    },
    // About two seconds of running with a rifle out (215 units a second):
    // a teammate farther away than this could not have swung in time.
    ThresholdSpec {
        key: "isolated_distance",
        default: 750.0,
        min: 300.0,
        max: 1500.0,
        unit: Unit::Units,
        fewer_flags: FewerFlags::Neither,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "untraded_death",
    version: 1,
    reads: &READS,
    flags: &[
        FlagSpec::mistake(Flag::UntradedDeathIsolated, FlagTopic::Positioning, 4.0).in_a_fight(),
        FlagSpec::mistake(
            Flag::UntradedDeathTeammateClose,
            FlagTopic::Positioning,
            3.0,
        )
        .in_a_fight(),
    ],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for UntradedDeath {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[window, far] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let deaths = input.model.deaths.iter();
        deaths
            .filter_map(|death| untraded(death, window, far))
            .collect()
    }
}

fn untraded(death: &Death, window: f32, far: f32) -> Option<Finding> {
    let killer = death.killer?;
    let nearest = death.nearest_teammate?;
    let window_ticks = (f64::from(window) * TICKS_PER_SECOND) as i32;
    let traded = traded_within(death.traded_after, window_ticks);
    if traded || death.after_the_end {
        return None;
    }
    let flag = if nearest > far {
        Flag::UntradedDeathIsolated
    } else {
        Flag::UntradedDeathTeammateClose
    };
    Some(death_finding(
        flag,
        death,
        vec![
            evidence(EvidenceKind::Killer, Measure::Player(killer)),
            evidence(
                EvidenceKind::TeammatesAlive,
                Measure::Count(u32::from(death.teammates_alive)),
            ),
            evidence_against(
                EvidenceKind::NearestTeammate,
                units_measure(nearest),
                units_measure(far),
            ),
            evidence(EvidenceKind::TradeWindow, seconds_measure(window)),
        ],
    ))
}
