use crate::decoded::GrenadeKind;
use crate::event_facts::{BLINDS, DAMAGES, GRENADES};
use crate::facts::{PLAYERS, ROUNDS};
use crate::finding::{
    Evidence, EvidenceKind, Finding, Flag, FlagTopic, Measure, count_measure, evidence,
    evidence_against, seconds_measure,
};
use crate::model::GrenadeEffect;
use crate::rule::{FewerFlags, FlagSpec, Rule, RuleInput, RuleSpec, ThresholdSpec, Unit};
use crate::table::TableSpec;

pub(crate) struct NoEffectUtility;

static READS: [&TableSpec; 5] = [&GRENADES, &BLINDS, &DAMAGES, &PLAYERS, &ROUNDS];

static THRESHOLDS: [ThresholdSpec; 2] = [
    ThresholdSpec {
        key: "enemy_blind_seconds",
        default: 1.1,
        min: 0.1,
        max: 3.0,
        unit: Unit::Seconds,
        fewer_flags: FewerFlags::Lower,
    },
    ThresholdSpec {
        key: "he_damage",
        default: 1.0,
        min: 1.0,
        max: 50.0,
        unit: Unit::Health,
        fewer_flags: FewerFlags::Lower,
    },
];

static SPEC: RuleSpec = RuleSpec {
    key: "no_effect_utility",
    version: 1,
    reads: &READS,
    flags: &[
        FlagSpec::mistake(Flag::FlashNoEffect, FlagTopic::Utility, 1.0),
        FlagSpec::mistake(Flag::HeNoEffect, FlagTopic::Utility, 1.0),
    ],
    thresholds: &THRESHOLDS,
    metrics: &[],
};

impl Rule for NoEffectUtility {
    fn spec(&self) -> &'static RuleSpec {
        &SPEC
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long, hurt] = limits else {
            unreachable!("rule_limits gives one limit per declared threshold");
        };
        let grenades = input.model.grenades.iter();
        grenades
            .filter(|grenade| !grenade.after_the_end)
            .filter_map(|grenade| {
                let (flag, evidence) = match grenade.kind {
                    GrenadeKind::Flash => flash_without_effect(grenade, long)?,
                    GrenadeKind::He => he_without_effect(grenade, hurt)?,
                    GrenadeKind::Smoke | GrenadeKind::Fire | GrenadeKind::Decoy => return None,
                };
                Some(Finding {
                    flag,
                    player: grenade.thrower,
                    round: grenade.round,
                    event: grenade.order,
                    tick: grenade.tick,
                    severity: 0.0,
                    evidence,
                })
            })
            .collect()
    }
}

fn flash_without_effect(flash: &GrenadeEffect, long: f32) -> Option<(Flag, Vec<Evidence>)> {
    let enemies = flash.blinded.iter().filter(|blinded| !blinded.teammate);
    let longest = enemies
        .clone()
        .map(|blinded| blinded.seconds)
        .fold(0.0, f32::max);
    let had_an_effect = longest >= long;
    if had_an_effect {
        return None;
    }
    let evidence = vec![
        evidence(EvidenceKind::EnemiesBlinded, count_measure(enemies.count())),
        evidence_against(
            EvidenceKind::LongestEnemyBlind,
            seconds_measure(longest),
            seconds_measure(long),
        ),
    ];
    Some((Flag::FlashNoEffect, evidence))
}

fn he_without_effect(grenade: &GrenadeEffect, hurt: f32) -> Option<(Flag, Vec<Evidence>)> {
    let had_an_effect = f32::from(grenade.enemy_damage) >= hurt;
    if had_an_effect {
        return None;
    }
    let evidence = vec![evidence_against(
        EvidenceKind::EnemyDamage,
        Measure::Health(u32::from(grenade.enemy_damage)),
        Measure::Health(hurt.round() as u32),
    )];
    Some((Flag::HeNoEffect, evidence))
}
