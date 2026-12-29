use crate::constants::TICKS_PER_SECOND;
use crate::decoded::GrenadeKind;
use crate::event_facts::{BLINDS, DAMAGES, GRENADES};
use crate::facts::{KILLS, PLAYERS, ROUNDS, TICKS};
use crate::finding::{
    EvidenceKind, Finding, Flag, FlagTopic, count_measure, evidence, evidence_against,
    player_evidence, seconds_measure,
};
use crate::model::{Blinded, Death, GrenadeEffect};
use crate::rule::{FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit};
use crate::table::TableSpec;

pub(crate) struct TeamFlash;

static READS: [&TableSpec; 7] = [
    &GRENADES, &BLINDS, &KILLS, &DAMAGES, &TICKS, &PLAYERS, &ROUNDS,
];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // Leetify's cutoff for a flash that counts: under 1.1 seconds a player
    // sees again before an enemy can use it.
    ThresholdSpec {
        key: "team_blind_seconds",
        default: 1.1,
        min: 0.5,
        max: 3.0,
        unit: Unit::Seconds,
        fewer_flags: FewerFlags::Higher,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "team_flash",
    version: 1,
    reads: &READS,
    flags: &[
        FlagSpec::mistake(Flag::TeamFlash, FlagTopic::Utility, 2.0),
        FlagSpec::mistake(Flag::TeamFlashDeath, FlagTopic::Utility, 5.0),
    ],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for TeamFlash {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let flashes = input.model.grenades.iter();
        flashes
            .filter(|flash| flash.kind == GrenadeKind::Flash && !flash.after_the_end)
            .filter_map(|flash| team_flash(flash, &input.model.deaths, long))
            .collect()
    }
}

fn team_flash(flash: &GrenadeEffect, deaths: &[Death], long: f32) -> Option<Finding> {
    let blinded: Vec<&Blinded> = flash
        .blinded
        .iter()
        .filter(|blinded| blinded.teammate && blinded.seconds > long)
        .collect();
    let longest = blinded
        .iter()
        .map(|blinded| blinded.seconds)
        .reduce(f32::max)?;
    let mut evidence = vec![
        evidence(EvidenceKind::TeammatesBlinded, count_measure(blinded.len())),
        evidence_against(
            EvidenceKind::LongestBlind,
            seconds_measure(longest),
            seconds_measure(long),
        ),
    ];
    let died = blinded
        .iter()
        .filter(|blinded| died_blind(flash, blinded, deaths));
    evidence.extend(died.map(|blinded| player_evidence(EvidenceKind::DiedBlind, blinded.player)));
    let someone_died = evidence.len() > 2;
    Some(Finding {
        flag: flag_for(someone_died),
        player: flash.thrower,
        round: flash.round,
        event: flash.order,
        tick: flash.tick,
        severity: 0.0,
        evidence,
    })
}

fn flag_for(someone_died: bool) -> Flag {
    if someone_died {
        Flag::TeamFlashDeath
    } else {
        Flag::TeamFlash
    }
}

fn died_blind(flash: &GrenadeEffect, blinded: &Blinded, deaths: &[Death]) -> bool {
    let blind_ticks = f64::from(blinded.seconds) * TICKS_PER_SECOND;
    deaths.iter().any(|death| {
        death.round == flash.round
            && death.victim == blinded.player
            && death.killer.is_some()
            && death.tick >= flash.tick
            && f64::from(death.tick.0 - flash.tick.0) <= blind_ticks
    })
}
