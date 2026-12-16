use crate::decoded::GrenadeKind;
use crate::event_facts::{BLINDS, DAMAGES, GRENADES};
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, seconds_measure};
use crate::model::GrenadeEffect;
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// A5: a flash that blinded no enemy for long enough to matter, or an HE
/// grenade that hurt no enemy. "No effect" is all it says: a flash thrown
/// to make an enemy turn away did its job and is flagged all the same.
pub(crate) struct NoEffectUtility;

static READS: [&TableSpec; 3] = [&GRENADES, &BLINDS, &DAMAGES];

static THRESHOLDS: [ThresholdSpec; 2] = [
    // Leetify's cutoff for a flash that counts, the same one the team
    // flash rule uses.
    ThresholdSpec {
        key: "enemy_blind_seconds",
        default: 1.1,
        min: 0.1,
        max: 3.0,
        unit: Unit::Seconds,
    },
    // Any damage at all is an effect. Raise it to flag grenades that only
    // scratched someone.
    ThresholdSpec {
        key: "he_damage",
        default: 1.0,
        min: 1.0,
        max: 50.0,
        unit: Unit::Health,
    },
];

impl Rule for NoEffectUtility {
    fn key(&self) -> &'static str {
        "no_effect_utility"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::FlashNoEffect, Flag::HeNoEffect]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long, hurt] = limits else {
            return Vec::new();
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
        Evidence {
            what: EvidenceKind::EnemiesBlinded,
            value: Measure::Count(u32::try_from(enemies.count()).unwrap_or(u32::MAX)),
            limit: None,
        },
        Evidence {
            what: EvidenceKind::LongestEnemyBlind,
            value: seconds_measure(longest),
            limit: Some(seconds_measure(long)),
        },
    ];
    Some((Flag::FlashNoEffect, evidence))
}

fn he_without_effect(grenade: &GrenadeEffect, hurt: f32) -> Option<(Flag, Vec<Evidence>)> {
    let had_an_effect = f32::from(grenade.enemy_damage) >= hurt;
    if had_an_effect {
        return None;
    }
    let evidence = vec![Evidence {
        what: EvidenceKind::EnemyDamage,
        value: Measure::Health(u32::from(grenade.enemy_damage)),
        limit: Some(Measure::Health(hurt.round() as u32)),
    }];
    Some((Flag::HeNoEffect, evidence))
}
