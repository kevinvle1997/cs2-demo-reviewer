use crate::constants::TICKS_PER_SECOND;
use crate::decoded::GrenadeKind;
use crate::event_facts::{BLINDS, GRENADES};
use crate::facts::KILLS;
use crate::finding::{Evidence, EvidenceKind, Finding, Flag, Measure, seconds_measure};
use crate::model::{Blinded, Death, GrenadeEffect};
use crate::rule::{Rule, RuleInput, ThresholdSpec, Unit};
use crate::table::TableSpec;

/// A3: a flash that blinded a teammate for long enough to matter. It is
/// raised to the graver flag when a blinded teammate died before the
/// blind wore off.
pub(crate) struct TeamFlash;

static READS: [&TableSpec; 3] = [&GRENADES, &BLINDS, &KILLS];

static THRESHOLDS: [ThresholdSpec; 1] = [
    // Leetify's cutoff for a flash that counts: under 1.1 seconds a player
    // sees again before an enemy can use it.
    ThresholdSpec {
        key: "team_blind_seconds",
        default: 1.1,
        min: 0.5,
        max: 3.0,
        unit: Unit::Seconds,
    },
];

impl Rule for TeamFlash {
    fn key(&self) -> &'static str {
        "team_flash"
    }

    fn version(&self) -> u16 {
        1
    }

    fn reads(&self) -> &'static [&'static TableSpec] {
        &READS
    }

    fn flags(&self) -> &'static [Flag] {
        &[Flag::TeamFlash, Flag::TeamFlashDeath]
    }

    fn thresholds(&self) -> &'static [ThresholdSpec] {
        &THRESHOLDS
    }

    fn run(&self, input: &RuleInput<'_>, limits: &[f32]) -> Vec<Finding> {
        let &[long] = limits else {
            return Vec::new();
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
        Evidence {
            what: EvidenceKind::TeammatesBlinded,
            value: Measure::Count(u32::try_from(blinded.len()).unwrap_or(u32::MAX)),
            limit: None,
        },
        Evidence {
            what: EvidenceKind::LongestBlind,
            value: seconds_measure(longest),
            limit: Some(seconds_measure(long)),
        },
    ];
    let died = blinded
        .iter()
        .filter(|blinded| died_blind(flash, blinded, deaths));
    evidence.extend(died.map(|blinded| Evidence {
        what: EvidenceKind::DiedBlind,
        value: Measure::Player(blinded.player),
        limit: None,
    }));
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

/// Whether the blinded player died to an enemy before seeing again.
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
