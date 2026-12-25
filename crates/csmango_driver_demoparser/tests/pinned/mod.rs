//! What the rules find in a fixture demo, as the text a file in
//! `fixtures/pinned` holds: one line for each stamp a stored match
//! carries, and one for the decode its facts came from.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use csmango_engine::{
    DECODE_VERSION, Death, Engagement, Finding, GrenadeEffect, MODEL_STAMP, MatchFacts,
    PLACES_STAMP, PeekOutcome, PlayerSlot, RULES, RoundTicks, RuleRun, RuleSpec, RuleStamp, Shot,
    UNTUNED, WEAPONS_STAMP, finding_place, flag_key, match_model, metric_key, peek_limits,
    rule_stamps, weapon_table,
};

/// The line of the decode. A stored match keeps its decode version beside
/// its stamps, and not among them.
const DECODE_STAMP: &str = "decode";

/// What every rule's line answers to as well as to its own stamp. With a
/// new one of these every stored match is made again, so no rule has to
/// raise its version for what moved with it.
const SHARED_BY_EVERY_RULE: [&str; 3] = [DECODE_STAMP, MODEL_STAMP, WEAPONS_STAMP];

/// FNV-1a over the text. Written out here because the digest has to be
/// the same on every system and under every toolchain, which the standard
/// library's hasher does not promise, and a hashing library belongs to
/// another driver.
fn digest(text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mixed = |digest: u64, byte: u8| (digest ^ u64::from(byte)).wrapping_mul(PRIME);
    text.bytes().fold(OFFSET, mixed)
}

/// What one stamp answers for: how many of each kind, and each one as a
/// line of whole numbers. The digest is taken of those lines, so it is the
/// same on every system.
#[derive(Default)]
struct Found {
    counts: Vec<String>,
    each: Vec<String>,
}

impl Found {
    fn add(&mut self, kind: &str, each: impl Iterator<Item = String>) {
        let before = self.each.len();
        self.each.extend(each);
        self.count(kind, self.each.len() - before);
    }

    fn count(&mut self, kind: &str, count: usize) {
        self.counts.push(format!("{kind}={count}"));
    }

    /// The tables of a decode that are pinned by their size alone.
    fn count_the_rest(&mut self, facts: &MatchFacts) {
        let events = &facts.events;
        self.count("damages", events.damages.len());
        self.count("blinds", events.blinds.len());
        self.count("grenades", events.grenades.len());
        self.count("grenade_path_points", events.paths.tick.len());
        self.count("bomb_events", events.bomb.len());
        self.count("purchases", events.purchases.len());
        self.count("names", facts.names.len());
    }

    fn into_line(mut self, stamp: &str) -> String {
        self.each.sort();
        let digest = digest(&self.each.join("\n"));
        let counts = self.counts.join(" ");
        format!("{stamp} | {counts} | {digest:016x}")
    }
}

pub(crate) struct Pinned<'a> {
    pub(crate) found: &'a RuleRun,
    pub(crate) facts: &'a MatchFacts,
}

impl Pinned<'_> {
    /// Sorted by key, so that two rules added at once do not meet in the
    /// file.
    fn lines(&self) -> Vec<String> {
        let stamps = rule_stamps(RULES, &UNTUNED);
        let mut lines: Vec<String> = stamps.iter().map(|stamp| self.line(stamp)).collect();
        let decode = format!("{DECODE_STAMP} v{DECODE_VERSION}");
        lines.push(self.decoded().into_line(&decode));
        lines.sort();
        lines
    }

    fn line(&self, stamp: &RuleStamp) -> String {
        let rule = RULES.iter().find(|rule| rule.spec().key == stamp.key);
        let found = match rule {
            Some(rule) => self.by_rule(rule.spec()),
            None => self.shared(&stamp.key),
        };
        found.into_line(&stamped(stamp))
    }

    /// The stamps that are no rule's.
    fn shared(&self, key: &str) -> Found {
        match key {
            PLACES_STAMP => self.places(),
            MODEL_STAMP => self.model(),
            WEAPONS_STAMP => self.weapons(),
            other => panic!("the stamp {other} has no line yet: write one in this file"),
        }
    }

    /// What the decode made of the demo: how many rows of each table, and
    /// what happened when, as whole numbers.
    fn decoded(&self) -> Found {
        let (facts, events) = (self.facts, &self.facts.events);
        let who = |slot: PlayerSlot| self.steam_id(slot);
        let mut found = Found::default();
        let players = facts.players.iter();
        found.add(
            "players",
            players.map(|player| format!("player {} {:?}", player.steam_id.0, player.team)),
        );
        found.add(
            "rounds",
            facts.rounds.iter().map(|round| {
                let ticks = [round.start, round.freeze_end, round.end, round.last];
                format!("round {} {ticks:?} {:?}", round.number, round.winner)
            }),
        );
        found.add(
            "kills",
            facts.kills.iter().map(|kill| {
                let by = (kill.attacker.map(who), &kill.weapon, kill.headshot);
                format!(
                    "kill {} {} {} {by:?}",
                    kill.round,
                    kill.tick.0,
                    who(kill.victim)
                )
            }),
        );
        found.add("ticks", facts.ticks.iter().map(tick_line));
        found.add(
            "shots",
            events.shots.iter().map(|shot| {
                let fired = (shot.tick.0, who(shot.shooter), &shot.weapon);
                format!("shot {} {fired:?}", shot.round)
            }),
        );
        found.count_the_rest(facts);
        found
    }

    /// What every rule is handed: each join of the model, as whole
    /// numbers.
    fn model(&self) -> Found {
        let model = match_model(self.facts, peek_limits(&UNTUNED));
        let mut found = Found::default();
        found.add("deaths", model.deaths.iter().map(|death| self.death(death)));
        let grenades = model.grenades.iter();
        found.add("grenades", grenades.map(|grenade| self.grenade(grenade)));
        found.add("shots", model.shots.iter().map(|shot| self.shot(shot)));
        let fights = model.engagements.iter();
        found.add("fights", fights.map(|fight| self.fight(fight)));
        found.add("peeks", model.peeks.iter().map(|peek| self.peek(peek)));
        found
    }

    fn death(&self, death: &Death) -> String {
        let joined = (death.traded_after, death.teammates_alive);
        let victim = self.steam_id(death.victim);
        format!("death {} {} {victim} {joined:?}", death.round, death.tick.0)
    }

    fn grenade(&self, grenade: &GrenadeEffect) -> String {
        let did = (
            grenade.blinded.len(),
            grenade.enemy_damage,
            grenade.team_damage,
        );
        let thrower = self.steam_id(grenade.thrower);
        let (round, tick) = (grenade.round, grenade.tick.0);
        format!(
            "grenade {round} {tick} {thrower} {:?} {did:?}",
            grenade.kind
        )
    }

    fn shot(&self, shot: &Shot) -> String {
        let at = shot.target.map(|target| self.steam_id(target));
        let shooter = self.steam_id(shot.shooter);
        let (round, tick, spray) = (shot.round, shot.tick.0, shot.spray);
        format!(
            "shot {round} {tick} {shooter} {:?} {spray} {at:?}",
            shot.class
        )
    }

    fn fight(&self, fight: &Engagement) -> String {
        let fighters = fight.fighters.each_ref().map(|fighter| {
            let counted = (fighter.shots, fighter.hits, fighter.damage);
            (self.steam_id(fighter.player), fighter.first_shot, counted)
        });
        let ticks = (fight.first.0, fight.last.0);
        format!(
            "fight {} {ticks:?} {fighters:?} {:?}",
            fight.round, fight.died
        )
    }

    fn peek(&self, found: &PeekOutcome) -> String {
        let peek = &found.peek;
        let came = (
            found.shot_at,
            found.fight.map(|fight| fight.end),
            found.stopped,
        );
        let player = self.steam_id(peek.player);
        let ticks = (peek.start.0, peek.out.0, peek.end.0);
        format!(
            "peek {} {ticks:?} {player} {:?} {came:?}",
            peek.round, peek.kind
        )
    }

    /// What the weapon table says of each thing fired in the demo. The
    /// model leaves out a shot the table lists no gun for, so how many
    /// those are is pinned too.
    fn weapons(&self) -> Found {
        let guns = weapon_table(self.facts.header.game_build);
        let mut fired: BTreeMap<&str, usize> = BTreeMap::new();
        for shot in &self.facts.events.shots {
            *fired.entry(shot.weapon.as_str()).or_default() += 1;
        }
        let (mut listed, mut with_no_gun) = (0, 0);
        let mut found = Found::default();
        for (name, shots) in &fired {
            let said = match guns.gun(name) {
                Some(gun) => {
                    listed += 1;
                    format!("{:?} {} {:?}", gun.class, gun.speed, gun.scoped_speed)
                }
                None => {
                    with_no_gun += shots;
                    "no listed gun".to_owned()
                }
            };
            found.each.push(format!("{name} {said}"));
        }
        found.count("guns", listed);
        found.count("shots_with_no_listed_gun", with_no_gun);
        found
    }

    fn by_rule(&self, spec: &RuleSpec) -> Found {
        let mut found = Found::default();
        for declared in spec.flags {
            let of_kind = self.flagged().filter(|flag| flag.flag == declared.flag);
            let moments: Vec<String> = of_kind.map(|flag| self.moment(flag)).collect();
            let key = flag_key(declared.flag);
            found.counts.push(format!("{key}={}", moments.len()));
            found.each.extend(moments);
        }
        for kind in spec.metrics {
            let key = metric_key(*kind);
            let measured = self.found.metrics.iter();
            let (mut part, mut whole) = (0, 0);
            for metric in measured.filter(|metric| metric.kind == *kind) {
                part += metric.part;
                whole += metric.whole;
                let player = self.steam_id(metric.player);
                let each = format!("{key} {player} {} {}", metric.part, metric.whole);
                found.each.push(each);
            }
            found.counts.push(format!("{key}={part}/{whole}"));
        }
        found
    }

    /// The stamp that is no rule's: where each flag happened.
    fn places(&self) -> Found {
        let placed = self.flagged().filter_map(|flag| {
            let place = finding_place(flag)?;
            Some(format!("{} {place}", self.moment(flag)))
        });
        let each: Vec<String> = placed.collect();
        Found {
            counts: vec![format!("flags_with_a_place={}", each.len())],
            each,
        }
    }

    fn flagged(&self) -> impl Iterator<Item = &Finding> {
        self.found.findings.iter().chain(&self.found.highlights)
    }

    /// What names a flag for good: its kind, who, which round, which tick.
    fn moment(&self, flag: &Finding) -> String {
        let player = self.steam_id(flag.player);
        let key = flag_key(flag.flag);
        format!("{key} {player} {} {}", flag.round, flag.tick.0)
    }

    fn steam_id(&self, slot: PlayerSlot) -> u64 {
        let player = self.facts.players.iter().find(|player| player.slot == slot);
        let player = player.expect("a flag and a measure are about a player of the match");
        player.steam_id.0
    }
}

/// The part of a line a stored match is stamped with. While it stays the
/// same, no stored match is looked at again.
fn stamped(stamp: &RuleStamp) -> String {
    let mut stamped = format!("{} v{}", stamp.key, stamp.version);
    if !stamp.limits.is_empty() {
        let limits: Vec<String> = stamp.limits.iter().map(f32::to_string).collect();
        stamped += " at ";
        stamped += &limits.join(",");
    }
    stamped
}

fn stamp_of(line: &str) -> &str {
    line.split_once(" | ").map_or(line, |(stamp, _)| stamp)
}

/// A round's ticks: how many, of how many players, and where everyone
/// stood over the round, as the sum of their positions in whole units.
fn tick_line(ticks: &RoundTicks) -> String {
    let positions = ticks.x.iter().chain(&ticks.y).chain(&ticks.z);
    let stood: i64 = positions.map(|at| at.round() as i64).sum();
    let rows = (ticks.first.0, ticks.ticks, ticks.players);
    format!("ticks {} {rows:?} {stood}", ticks.round)
}

fn key_of(line: &str) -> &str {
    line.split(' ').next().unwrap_or(line)
}

/// The stamps that now answer for something else than the file says.
fn moved_under_their_stamp<'a>(pinned: &[&str], now: &'a [String]) -> Vec<&'a str> {
    let kept: Vec<&str> = pinned.iter().map(|line| stamp_of(line)).collect();
    let is_new = |line: &&String| !kept.contains(&stamp_of(line));
    let mut new_stamps = now.iter().filter(is_new);
    if new_stamps.any(|line| SHARED_BY_EVERY_RULE.contains(&key_of(line))) {
        return Vec::new();
    }
    let moved = |line: &&String| {
        let was = pinned.iter().find(|was| stamp_of(was) == stamp_of(line));
        was.is_some_and(|was| was != line)
    };
    now.iter()
        .filter(moved)
        .map(|line| stamp_of(line))
        .collect()
}

/// Not ground truth: what the rules find in the match at their default
/// limits, pinned so that a change to a rule, to the model or to the
/// decode that moves a flag has to say so in the file, and has to raise
/// the version that makes stored matches catch up.
pub(crate) fn assert_the_rules_find_what_is_pinned(file: &str, pinned: &Pinned<'_>) {
    let now = pinned.lines();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kept = fs::read_to_string(repository.join(file))
        .unwrap_or_else(|error| panic!("{file} is kept in the repository, got {error}"));
    let kept: Vec<&str> = kept.lines().collect();
    let as_a_file = now.join("\n");
    let moved = moved_under_their_stamp(&kept, &now);
    assert!(
        moved.is_empty(),
        "under the same stamp as before, these now find something else in the fixture: \
         {moved:?}. A stored match is only looked at again when a stamp changes, so raise the \
         version of each (a rule's is in its RuleSpec, the model's and the places' in \
         review.rs, the decode's in constants.rs), then put this in {file}:\n{as_a_file}\n"
    );
    assert!(
        kept == now,
        "{file} is not what the rules find in the fixture now. If the change is meant, the \
         file is:\n{as_a_file}\n"
    );
}
