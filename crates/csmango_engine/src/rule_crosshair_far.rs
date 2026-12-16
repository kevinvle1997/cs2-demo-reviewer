use crate::event_facts::SHOTS;
use crate::facts::{KILLS, TICKS};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, degrees_measure};
use crate::model::LostDuel;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// C7: a lost fight that began with the player's crosshair far from the
/// enemy. Walls are not known yet, so the angle is taken half a second
/// before the first bullet whether or not the enemy could be seen then.
pub(crate) struct CrosshairFar;

static READS: [&TableSpec; 3] = [&SHOTS, &TICKS, &KILLS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // In a professional match three quarters of the players who lost a
    // fight had their crosshair within 26 degrees of the enemy half a
    // second before it, and one in ten was 76 degrees off. Past 45 the
    // player was looking somewhere else.
    ThresholdSpec {
        key: "far_degrees",
        default: 45.0,
        min: 15.0,
        max: 120.0,
        unit: Unit::Degrees,
    },
];

impl Rule for CrosshairFar {
    fn key(&self) -> &'static str {
        "crosshair_far"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::CrosshairFar]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[far] = limits else {
            return Vec::new();
        };
        let lost = input.model.lost_duels();
        lost.filter_map(|duel| far_off(&duel, far)).collect()
    }
}

fn far_off(duel: &LostDuel<'_>, far: f32) -> Option<Finding> {
    let off = duel.loser.crosshair_off?;
    if off < far || duel.death.after_the_end {
        return None;
    }
    Some(Finding {
        flag: Flag::CrosshairFar,
        player: duel.loser.player,
        round: duel.death.round,
        event: duel.death.order,
        tick: duel.death.tick,
        severity: 0.0,
        evidence: vec![
            Evidence {
                what: EvidenceKind::Killer,
                value: Measure::Player(duel.winner.player),
                limit: None,
            },
            Evidence {
                what: EvidenceKind::CrosshairOff,
                value: degrees_measure(off),
                limit: Some(degrees_measure(far)),
            },
        ],
    })
}
