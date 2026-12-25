//! What the rules find in a fixture demo, as the text a file in
//! `fixtures/pinned` holds: one line for each stamp a stored match carries.

use std::fs;
use std::path::Path;

use csmango_engine::{
    Finding, MatchFacts, PlayerSlot, RULES, RuleRun, RuleSpec, RuleStamp, UNTUNED, finding_place,
    flag_key, metric_key, rule_stamps,
};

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
        lines.sort();
        lines
    }

    fn line(&self, stamp: &RuleStamp) -> String {
        let rule = RULES.iter().find(|rule| rule.spec().key == stamp.key);
        let mut found = match rule {
            Some(rule) => self.by_rule(rule.spec()),
            None => self.places(),
        };
        found.each.sort();
        let digest = digest(&found.each.join("\n"));
        let counts = found.counts.join(" ");
        format!("{} | {counts} | {digest:016x}", stamped(stamp))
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

/// The stamps that now answer for something else than the file says.
fn moved_under_their_stamp<'a>(pinned: &[&str], now: &'a [String]) -> Vec<&'a str> {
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
         version of each (a rule's is in its RuleSpec), then put this in {file}:\n{as_a_file}\n"
    );
    assert!(
        kept == now,
        "{file} is not what the rules find in the fixture now. If the change is meant, the \
         file is:\n{as_a_file}\n"
    );
}
