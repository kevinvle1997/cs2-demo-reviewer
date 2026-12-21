//! Every rule against scenarios written out by hand: one that it flags,
//! ones that it does not, and one just to each side of every threshold.
//! The structural tests hold the rule list itself to its promises.

use std::collections::BTreeSet;

use csmango_engine::{
    Blinded, Death, DecodedDemo, Engagement, EvidenceKind, Flag, Gear, GrenadeEffect, GrenadeKind,
    Language, MatchModel, MetricKind, PlayerSlot, RULES, Rule, RuleInput, Shot, Side, Spot, Tick,
    evidence_key, flag_key, match_model, metric_key, words_in,
};
use strum::IntoEnumIterator;

mod common;
mod decisions;
mod mechanics;

use common::{facts_of, two_round_demo};

/// Which side of a threshold a scenario sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Edge {
    Under,
    Over,
}

struct Scenario {
    rule: &'static str,
    what: &'static str,
    /// The threshold this scenario sits just to one side of.
    edge: Option<(&'static str, Edge)>,
    deaths: Vec<Death>,
    grenades: Vec<GrenadeEffect>,
    shots: Vec<Shot>,
    engagements: Vec<Engagement>,
    /// The demo the facts come from, when not the two-round demo.
    demo: Option<DecodedDemo>,
    /// The players' gear, when not what the demo gives.
    gear: Option<Vec<Gear>>,
    flags: Vec<Flag>,
}

fn spot(x: f32) -> Spot {
    Spot { x, y: 0.0, z: 0.0 }
}

/// A death the untraded-death rule flags as isolated.
fn death() -> Death {
    Death {
        round: 1,
        order: 0,
        tick: Tick(120),
        victim: PlayerSlot(0),
        side: Side::T,
        killer: Some(PlayerSlot(2)),
        spot: spot(0.0),
        killer_spot: Some(spot(1000.0)),
        place: 0,
        traded_after: None,
        teammates_alive: 1,
        nearest_teammate: Some(900.0),
        after_the_end: false,
    }
}

/// A flash by slot 0 that blinded nobody.
fn flash() -> GrenadeEffect {
    GrenadeEffect {
        round: 1,
        order: 0,
        kind: GrenadeKind::Flash,
        thrower: PlayerSlot(0),
        tick: Tick(115),
        blinded: Vec::new(),
        enemy_damage: 0,
        team_damage: 0,
        after_the_end: false,
    }
}

fn blinded(player: u8, seconds: f32) -> Blinded {
    Blinded {
        player: PlayerSlot(player),
        seconds,
        teammate: player < 2,
    }
}

/// A scenario of a rule that it does not flag, until told otherwise.
fn scenario(rule: &'static str, what: &'static str) -> Scenario {
    Scenario {
        rule,
        what,
        edge: None,
        deaths: Vec::new(),
        grenades: Vec::new(),
        shots: Vec::new(),
        engagements: Vec::new(),
        demo: None,
        gear: None,
        flags: Vec::new(),
    }
}

impl Scenario {
    fn deaths(mut self, deaths: Vec<Death>) -> Self {
        self.deaths = deaths;
        self
    }

    fn grenade(mut self, grenade: GrenadeEffect) -> Self {
        self.grenades = vec![grenade];
        self
    }

    fn shots(mut self, shots: Vec<Shot>) -> Self {
        self.shots = shots;
        self
    }

    fn fight(mut self, engagement: Engagement) -> Self {
        self.engagements = vec![engagement];
        self
    }

    fn demo(mut self, demo: DecodedDemo) -> Self {
        self.demo = Some(demo);
        self
    }

    fn gear(mut self, gear: Vec<Gear>) -> Self {
        self.gear = Some(gear);
        self
    }

    fn flagged_each(mut self, flags: Vec<Flag>) -> Self {
        self.flags = flags;
        self
    }

    fn flagged(mut self, flag: Flag) -> Self {
        self.flags = vec![flag];
        self
    }

    fn under(mut self, threshold: &'static str) -> Self {
        self.edge = Some((threshold, Edge::Under));
        self
    }

    fn over(mut self, threshold: &'static str) -> Self {
        self.edge = Some((threshold, Edge::Over));
        self
    }
}

fn untraded_death_edges() -> Vec<Scenario> {
    let untraded = |what| scenario("untraded_death", what);
    let traded_after = |ticks| Death {
        traded_after: Some(ticks),
        ..death()
    };
    let teammate_at = |units| Death {
        nearest_teammate: Some(units),
        ..death()
    };
    vec![
        untraded("the killer dies at five seconds exactly")
            .deaths(vec![traded_after(320)])
            .under("trade_window"),
        untraded("the killer dies a tick too late")
            .deaths(vec![traded_after(321)])
            .flagged(Flag::UntradedDeathIsolated)
            .over("trade_window"),
        untraded("a teammate at the distance itself")
            .deaths(vec![teammate_at(750.0)])
            .flagged(Flag::UntradedDeathTeammateClose)
            .under("isolated_distance"),
        untraded("a teammate a unit past it")
            .deaths(vec![teammate_at(751.0)])
            .flagged(Flag::UntradedDeathIsolated)
            .over("isolated_distance"),
    ]
}

fn untraded_death_others() -> Vec<Scenario> {
    let untraded = |what| scenario("untraded_death", what);
    let alone = Death {
        teammates_alive: 0,
        nearest_teammate: None,
        ..death()
    };
    let by_a_teammate = Death {
        killer: None,
        killer_spot: None,
        ..death()
    };
    let too_late = Death {
        after_the_end: true,
        ..death()
    };
    vec![
        untraded("a death far from anyone, never answered")
            .deaths(vec![death()])
            .flagged(Flag::UntradedDeathIsolated),
        untraded("the last one alive has nobody to trade for them").deaths(vec![alone]),
        untraded("a teammate's bullet or a fall is nobody to trade").deaths(vec![by_a_teammate]),
        untraded("a death after the round is decided").deaths(vec![too_late]),
    ]
}

fn blinding(who: Blinded) -> GrenadeEffect {
    GrenadeEffect {
        blinded: vec![who],
        ..flash()
    }
}

fn team_flash_scenarios() -> Vec<Scenario> {
    let team_flash = |what| scenario("team_flash", what);
    let too_late = GrenadeEffect {
        after_the_end: true,
        ..blinding(blinded(1, 3.0))
    };
    vec![
        team_flash("a teammate blind for just over the cutoff")
            .grenade(blinding(blinded(1, 1.2)))
            .flagged(Flag::TeamFlash)
            .over("team_blind_seconds"),
        team_flash("a teammate blind for the cutoff itself")
            .grenade(blinding(blinded(1, 1.1)))
            .under("team_blind_seconds"),
        team_flash("only an enemy is blinded").grenade(blinding(blinded(2, 3.0))),
        team_flash("a flash thrown after the round is decided").grenade(too_late),
    ]
}

fn team_flash_death_scenarios() -> Vec<Scenario> {
    let team_flash = |what| scenario("team_flash", what);
    let dies_at = |tick| Death {
        victim: PlayerSlot(1),
        tick: Tick(tick),
        ..death()
    };
    vec![
        team_flash("the blinded teammate dies before seeing again")
            .grenade(blinding(blinded(1, 2.0)))
            .deaths(vec![dies_at(115 + 128)])
            .flagged(Flag::TeamFlashDeath),
        team_flash("the blinded teammate dies a tick after seeing again")
            .grenade(blinding(blinded(1, 2.0)))
            .deaths(vec![dies_at(115 + 129)])
            .flagged(Flag::TeamFlash),
    ]
}

fn no_effect_scenarios() -> Vec<Scenario> {
    let no_effect = |what| scenario("no_effect_utility", what);
    let he = |damage| GrenadeEffect {
        kind: GrenadeKind::He,
        enemy_damage: damage,
        ..flash()
    };
    let smoke = GrenadeEffect {
        kind: GrenadeKind::Smoke,
        ..flash()
    };
    vec![
        no_effect("a flash nobody saw")
            .grenade(flash())
            .flagged(Flag::FlashNoEffect),
        no_effect("an enemy blind for just under the cutoff")
            .grenade(blinding(blinded(2, 1.0)))
            .flagged(Flag::FlashNoEffect)
            .under("enemy_blind_seconds"),
        no_effect("an enemy blind for the cutoff itself")
            .grenade(blinding(blinded(2, 1.1)))
            .over("enemy_blind_seconds"),
        no_effect("an HE grenade that hurt nobody")
            .grenade(he(0))
            .flagged(Flag::HeNoEffect)
            .under("he_damage"),
        no_effect("an HE grenade that took one health")
            .grenade(he(1))
            .over("he_damage"),
        no_effect("a smoke is not judged").grenade(smoke),
    ]
}

/// A death at `x` to a killer at `killer_x`, in a round.
fn dies(round: u16, x: f32, killer_x: f32) -> Death {
    Death {
        round,
        spot: spot(x),
        killer_spot: Some(spot(killer_x)),
        ..death()
    }
}

/// Two deaths in one spot to one angle, then a third.
fn twice_then(third: Death) -> Vec<Death> {
    vec![dies(1, 0.0, 1000.0), dies(2, 0.0, 1000.0), third]
}

fn repeated_spot_edges() -> Vec<Scenario> {
    let spot = |what| scenario("repeated_death_spot", what);
    vec![
        spot("the third death at the spot distance itself")
            .deaths(twice_then(dies(3, 250.0, 1000.0)))
            .flagged(Flag::RepeatedDeathSpot)
            .under("spot_distance"),
        spot("the third death a unit past it")
            .deaths(twice_then(dies(3, 251.0, 1000.0)))
            .over("spot_distance"),
        spot("the third killer at the killer distance itself")
            .deaths(twice_then(dies(3, 0.0, 1400.0)))
            .flagged(Flag::RepeatedDeathSpot)
            .under("killer_distance"),
        spot("the third killer a unit past it")
            .deaths(twice_then(dies(3, 0.0, 1401.0)))
            .over("killer_distance"),
    ]
}

fn repeated_spot_others() -> Vec<Scenario> {
    let spot = |what| scenario("repeated_death_spot", what);
    let other_side = Death {
        side: Side::Ct,
        ..dies(3, 0.0, 1000.0)
    };
    vec![
        spot("three deaths in one spot to one angle")
            .deaths(twice_then(dies(3, 0.0, 1000.0)))
            .flagged(Flag::RepeatedDeathSpot)
            .over("repeat_deaths"),
        spot("two deaths in one spot")
            .deaths(vec![dies(1, 0.0, 1000.0), dies(2, 0.0, 1000.0)])
            .under("repeat_deaths"),
        spot("the third death is on the other side").deaths(twice_then(other_side)),
    ]
}

fn scenarios() -> Vec<Scenario> {
    let mut all = untraded_death_edges();
    all.extend(untraded_death_others());
    all.extend(team_flash_scenarios());
    all.extend(team_flash_death_scenarios());
    all.extend(no_effect_scenarios());
    all.extend(repeated_spot_edges());
    all.extend(repeated_spot_others());
    all.extend(mechanics::scenarios());
    all.extend(decisions::scenarios());
    all
}

fn rule_named(key: &str) -> &'static dyn Rule {
    let rule = RULES.iter().find(|rule| rule.spec().key == key);
    *rule.expect("a scenario names a rule of the list")
}

#[test]
fn every_scenario_is_flagged_as_its_rule_should_flag_it() {
    for scenario in scenarios() {
        let demo = scenario.demo.unwrap_or_else(two_round_demo);
        let (facts, _) = facts_of(demo);
        let facts = facts.expect("a scenario's demo passes the gate");
        let from_the_demo = match_model(&facts);
        let model = MatchModel {
            deaths: scenario.deaths,
            grenades: scenario.grenades,
            shots: scenario.shots,
            engagements: scenario.engagements,
            gear: scenario.gear.unwrap_or(from_the_demo.gear.clone()),
            ..from_the_demo
        };
        let input = RuleInput {
            facts: &facts,
            model: &model,
        };
        let rule = rule_named(scenario.rule);
        let limits: Vec<f32> = rule
            .spec()
            .thresholds
            .iter()
            .map(|spec| spec.default)
            .collect();
        let found: Vec<Flag> = rule
            .run(&input, &limits)
            .iter()
            .map(|finding| finding.flag)
            .collect();
        assert_eq!(
            found, scenario.flags,
            "{}: {}",
            scenario.rule, scenario.what
        );
    }
}

#[test]
fn every_rule_has_a_scenario_it_flags_one_it_does_not_and_both_sides_of_each_threshold() {
    let scenarios = scenarios();
    for rule in RULES {
        let own = || {
            scenarios
                .iter()
                .filter(|scenario| scenario.rule == rule.spec().key)
        };
        assert!(
            own().any(|scenario| !scenario.flags.is_empty()),
            "{} has a scenario it flags",
            rule.spec().key
        );
        assert!(
            own().any(|scenario| scenario.flags.is_empty()),
            "{} has a scenario it does not flag",
            rule.spec().key
        );
        for flag in rule.spec().flags {
            assert!(
                own().any(|scenario| scenario.flags.contains(flag)),
                "{} has a scenario that raises {flag:?}",
                rule.spec().key
            );
        }
        for spec in rule.spec().thresholds {
            let edges: BTreeSet<Edge> = own()
                .filter_map(|scenario| scenario.edge)
                .filter(|(key, _)| *key == spec.key)
                .map(|(_, edge)| edge)
                .collect();
            assert_eq!(
                edges,
                BTreeSet::from([Edge::Under, Edge::Over]),
                "{} has a scenario on each side of {}",
                rule.spec().key,
                spec.key
            );
        }
    }
}

#[test]
fn every_rule_declares_a_unique_key_what_it_reads_and_thresholds_inside_their_ranges() {
    let keys: BTreeSet<&str> = RULES.iter().map(|rule| rule.spec().key).collect();
    assert_eq!(keys.len(), RULES.len(), "no two rules share a key");
    let mut threshold_keys = BTreeSet::new();
    for rule in RULES {
        assert!(
            rule.spec().version >= 1,
            "{} has a version",
            rule.spec().key
        );
        assert!(
            !rule.spec().reads.is_empty(),
            "{} says what it reads",
            rule.spec().key
        );
        assert!(
            !rule.spec().flags.is_empty(),
            "{} raises a flag",
            rule.spec().key
        );
        for spec in rule.spec().thresholds {
            assert!(
                spec.min <= spec.default && spec.default <= spec.max && spec.min < spec.max,
                "{}: the default of {} lies inside its range",
                rule.spec().key,
                spec.key
            );
            assert!(
                threshold_keys.insert(spec.key),
                "{} is the key of one threshold only",
                spec.key
            );
        }
    }
}

#[test]
fn every_flag_is_raised_by_exactly_one_rule() {
    for flag in Flag::iter() {
        let raisers = RULES
            .iter()
            .filter(|rule| rule.spec().flags.contains(&flag));
        assert_eq!(raisers.count(), 1, "{flag:?} belongs to one rule");
    }
}

#[test]
fn every_rule_flag_threshold_and_kind_of_evidence_has_its_words() {
    let words = words_in(Language::English);
    let has = |key: String| words.placeholders(&key).is_some();
    for rule in RULES {
        assert!(
            has(format!("rule_{}", rule.spec().key)),
            "{} has a name",
            rule.spec().key
        );
        for spec in rule.spec().thresholds {
            assert!(
                has(format!("threshold_{}", spec.key)),
                "{} is explained",
                spec.key
            );
        }
    }
    for kind in MetricKind::iter() {
        let key = metric_key(kind);
        assert!(has(format!("metric_{key}")), "{key} has a name");
    }
    for flag in Flag::iter() {
        let key = flag_key(flag);
        assert!(has(format!("flag_{key}")), "{key} has a name");
        assert!(has(format!("flag_{key}_why")), "{key} says why it matters");
    }
    let fillable = BTreeSet::from(["value".to_owned(), "limit".to_owned()]);
    for kind in EvidenceKind::iter() {
        let key = format!("evidence_{}", evidence_key(kind));
        let placeholders = words.placeholders(&key);
        assert!(
            placeholders.is_some_and(|names| names.contains("value") && names.is_subset(&fillable)),
            "{key} is a sentence around the value, and the limit if it has one"
        );
    }
}
