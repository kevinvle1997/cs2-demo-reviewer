use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{DAMAGES, SHOTS};
use crate::facts::{KILLS, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, seconds_measure};
use crate::model::LostDuel;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// C9: a fight in which the player shot at their killer, landed nothing
/// and died. It is what a clip is recorded for.
pub(crate) struct WhiffedDuel;

static READS: [&TableSpec; 4] = [&SHOTS, &DAMAGES, &KILLS, &TICKS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // One or two bullets that miss are a peek that went wrong. From the
    // third on the player had the time to land one.
    ThresholdSpec {
        key: "whiff_shots",
        default: 3.0,
        min: 1.0,
        max: 10.0,
        unit: Unit::Count,
    },
];

impl Rule for WhiffedDuel {
    fn key(&self) -> &'static str {
        "whiffed_duel"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::WhiffedDuel]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[enough] = limits else {
            return Vec::new();
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| whiffed(&duel, enough)).collect()
    }
}

fn whiffed(duel: &LostDuel<'_>, enough: f32) -> Option<Finding> {
    let loser = duel.loser;
    let shot_enough = f32::from(loser.shots) >= enough;
    if !shot_enough || loser.hits > 0 || duel.death.after_the_end {
        return None;
    }
    let lasted = duel.death.tick.0 - loser.first_shot?.0;
    let plain = |what, value| Evidence {
        what,
        value,
        limit: None,
    };
    Some(Finding {
        flag: Flag::WhiffedDuel,
        player: loser.player,
        round: duel.death.round,
        event: duel.death.order,
        tick: duel.death.tick,
        severity: 0.0,
        evidence: vec![
            plain(EvidenceKind::Killer, Measure::Player(duel.winner.player)),
            Evidence {
                what: EvidenceKind::ShotsFired,
                value: Measure::Count(u32::from(loser.shots)),
                limit: Some(Measure::Count(enough.round() as u32)),
            },
            plain(EvidenceKind::ShotsHit, Measure::Count(0)),
            plain(
                EvidenceKind::DuelLength,
                seconds_measure((f64::from(lasted) / TICKS_PER_SECOND) as f32),
            ),
        ],
    })
}
