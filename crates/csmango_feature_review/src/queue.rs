use csmango_engine::{
    Finding, FindingFilter, Flag, FlagTopic, Message, OpenMatch, PlayerSlot, RULES, Settings,
    Words, evidence_message, finding_place, flag_key, place_title, queue_order,
};

use crate::constants::SHORT_LIST;

/// Which way a step through the queue goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

/// The review queue of one open match. Plain state the window holds:
/// nothing here reads the disk. A finding is named by its place in the
/// match's findings.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewQueue {
    filter: FindingFilter,
    /// The findings the filter shows, a kind at a time: the kind with the
    /// gravest flag first, and inside a kind, the place it happened most.
    order: Vec<usize>,
    selected: Option<usize>,
    /// The findings the user set aside as not a mistake. The queue leaves
    /// them out until asked to show them.
    set_aside: Vec<usize>,
    shows_set_aside: bool,
}

impl ReviewQueue {
    /// The queue as it opens: on the user's own flags when the user is in
    /// this match, and on everyone's when not.
    pub fn new(open: &OpenMatch, settings: &Settings) -> Self {
        let filter = FindingFilter {
            player: me_in(open, settings),
            ..FindingFilter::default()
        };
        Self {
            filter,
            order: queue_order(&open.findings, &filter),
            selected: None,
            set_aside: Vec::new(),
            shows_set_aside: false,
        }
    }

    /// The order of what a filter shows, less what is set aside unless
    /// that is shown too.
    fn order_of(&self, filter: &FindingFilter, open: &OpenMatch) -> Vec<usize> {
        let mut order = queue_order(&open.findings, filter);
        if !self.shows_set_aside {
            order.retain(|finding| !self.set_aside.contains(finding));
        }
        grouped(order, &open.findings)
    }

    /// How many flags of a kind the queue shows, and the place most of
    /// them happened at when that is two or more.
    pub fn pattern(&self, kind: Flag, open: &OpenMatch) -> Pattern {
        let of_kind: Vec<&Finding> = self
            .order
            .iter()
            .filter_map(|index| open.findings.get(*index))
            .filter(|finding| finding.flag == kind)
            .collect();
        let places = places_by_count(&of_kind);
        Pattern {
            count: of_kind.len(),
            place: places
                .into_iter()
                .next()
                .filter(|(_, count)| *count >= 2)
                .map(|(place, count)| (place_title(place), count)),
        }
    }

    /// The flags of a kind the queue shows, in its order.
    pub fn of_kind(&self, kind: Flag, open: &OpenMatch) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|index| open.findings.get(*index).is_some_and(|f| f.flag == kind))
            .collect()
    }

    /// The findings set aside as not a mistake are these now. A selected
    /// flag that was just set aside gives way to the one after it, so
    /// that setting a flag aside moves on as a verdict does.
    pub fn set_aside(&mut self, set_aside: Vec<usize>, open: &OpenMatch) {
        let after = self.place().map(|place| self.order[place + 1..].to_vec());
        self.set_aside = set_aside;
        self.order = self.order_of(&self.filter, open);
        let Some(selected) = self.selected else {
            return;
        };
        if self.order.contains(&selected) {
            return;
        }
        let next = after
            .unwrap_or_default()
            .into_iter()
            .find(|finding| self.order.contains(finding));
        self.selected = next.or_else(|| self.order.last().copied());
    }

    /// Shows the flags set aside among the rest, or leaves them out again.
    pub fn toggle_set_aside(&mut self, open: &OpenMatch) {
        self.shows_set_aside = !self.shows_set_aside;
        self.set_filter(self.filter, open);
    }

    pub fn shows_set_aside(&self) -> bool {
        self.shows_set_aside
    }

    /// How many of the flags the filter shows were set aside.
    pub fn set_aside_count(&self, open: &OpenMatch) -> usize {
        let shown = queue_order(&open.findings, &self.filter);
        shown
            .iter()
            .filter(|finding| self.set_aside.contains(finding))
            .count()
    }

    pub fn filter(&self) -> FindingFilter {
        self.filter
    }

    /// Shows what another filter shows. The selected flag stays selected
    /// if it is still shown.
    pub fn set_filter(&mut self, filter: FindingFilter, open: &OpenMatch) {
        self.filter = filter;
        self.order = self.order_of(&filter, open);
        self.selected = self.selected.filter(|finding| self.order.contains(finding));
    }

    /// The match's findings were made again with other thresholds, so a
    /// place among them names another flag now: nothing stays selected.
    pub fn findings_changed(&mut self, open: &OpenMatch) {
        self.set_filter(self.filter, open);
        self.selected = None;
    }

    /// How many flags the queue would show on one topic, or on all of
    /// them, for the player it shows now and whatever kind is picked.
    pub fn count_on(&self, topic: Option<FlagTopic>, open: &OpenMatch) -> usize {
        let filter = FindingFilter {
            player: self.filter.player,
            flag: None,
            topic,
        };
        self.order_of(&filter, open).len()
    }

    /// The findings shown, the gravest first.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Selects a finding the queue shows. One it does not show changes
    /// nothing.
    pub fn select(&mut self, finding: usize) {
        if self.order.contains(&finding) {
            self.selected = Some(finding);
        }
    }

    /// Where the selected flag stands in the queue, counted from 0.
    pub fn place(&self) -> Option<usize> {
        let selected = self.selected?;
        self.order.iter().position(|shown| *shown == selected)
    }

    /// The flags a list shows: the gravest few until the user asks for
    /// the whole queue, and the whole queue too once the selected flag
    /// lies past the few, so that stepping never leaves the list.
    pub fn listed(&self, whole: bool) -> &[usize] {
        let selected_lies_past = self.place().is_some_and(|place| place >= SHORT_LIST);
        if whole || selected_lies_past {
            return &self.order;
        }
        &self.order[..SHORT_LIST.min(self.order.len())]
    }

    /// Selects the flag after or before the selected one and returns it.
    /// With none selected, the first step goes to the top of the queue.
    /// At either end the selection stays where it is.
    pub fn step(&mut self, step: Step) -> Option<usize> {
        let at = self
            .selected
            .and_then(|finding| self.order.iter().position(|shown| *shown == finding));
        let last = self.order.len().checked_sub(1)?;
        let to = match (at, step) {
            (None, Step::Next | Step::Previous) => 0,
            (Some(at), Step::Next) => (at + 1).min(last),
            (Some(at), Step::Previous) => at.saturating_sub(1),
        };
        self.selected = self.order.get(to).copied();
        self.selected
    }
}

/// A kind of flag that came back: how often, and where most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub count: usize,
    /// The place it happened most, and how often there, when twice or more.
    pub place: Option<(String, usize)>,
}

/// Places in order of how many of the findings happened there, most first,
/// then in the order the findings come.
fn places_by_count<'a>(findings: &[&'a Finding]) -> Vec<(&'a str, usize)> {
    let mut places: Vec<(&str, usize)> = Vec::new();
    for place in findings.iter().filter_map(|finding| finding_place(finding)) {
        match places.iter_mut().find(|(seen, _)| *seen == place) {
            Some((_, count)) => *count += 1,
            None => places.push((place, 1)),
        }
    }
    places.sort_by_key(|one| std::cmp::Reverse(one.1));
    places
}

/// Puts the flags of one kind together, so that a mistake made again reads
/// as one: kinds in the order of their gravest flag, and inside a kind the
/// flags at its most frequent place first. Otherwise the order stays.
fn grouped(order: Vec<usize>, findings: &[Finding]) -> Vec<usize> {
    let mut kinds: Vec<Flag> = Vec::new();
    for finding in order.iter().filter_map(|index| findings.get(*index)) {
        if !kinds.contains(&finding.flag) {
            kinds.push(finding.flag);
        }
    }
    let mut grouped = Vec::with_capacity(order.len());
    for kind in kinds {
        let of_kind: Vec<usize> = order
            .iter()
            .copied()
            .filter(|index| findings.get(*index).is_some_and(|f| f.flag == kind))
            .collect();
        let shown: Vec<&Finding> = of_kind
            .iter()
            .filter_map(|index| findings.get(*index))
            .collect();
        let rank = places_by_count(&shown);
        let place_rank = |index: &usize| {
            let place = findings.get(*index).and_then(finding_place);
            place
                .and_then(|place| rank.iter().position(|(seen, _)| *seen == place))
                .unwrap_or(rank.len())
        };
        let mut of_kind = of_kind;
        // A stable sort keeps the gravest first inside each place.
        of_kind.sort_by_key(place_rank);
        grouped.extend(of_kind);
    }
    grouped
}

/// The rounds that hold one of these findings, as the strip of rounds
/// marks them. A round with two of them is named twice.
pub fn flagged_rounds(findings: &[usize], open: &OpenMatch) -> Vec<u16> {
    findings
        .iter()
        .filter_map(|finding| Some(open.findings.get(*finding)?.round))
        .collect()
}

/// The roster slot of the user in this match, if the user played in it.
pub(crate) fn me_in(open: &OpenMatch, settings: &Settings) -> Option<PlayerSlot> {
    let me = settings.my_steam_id?;
    let player = open.players.iter().find(|player| player.steam_id == me)?;
    Some(player.slot)
}

/// The player filter after this one: everyone, then each player in roster
/// order, then everyone again.
pub fn player_after(player: Option<PlayerSlot>, open: &OpenMatch) -> Option<PlayerSlot> {
    let next = player.map_or(0, |slot| usize::from(slot.0) + 1);
    open.players.get(next).map(|player| player.slot)
}

/// The flag filter after this one: every flag, then each flag in the order
/// of the rule list, then every flag again.
pub fn flag_after(flag: Option<Flag>) -> Option<Flag> {
    let mut flags = RULES
        .iter()
        .flat_map(|rule| rule.spec().flags.iter().copied());
    match flag {
        None => flags.next(),
        Some(flag) => flags.skip_while(|listed| *listed != flag).nth(1),
    }
}

/// A flag's name, in the user's language.
pub fn flag_title(flag: Flag, words: &Words) -> String {
    words.sentence(&plain(format!("flag_{}", flag_key(flag))))
}

/// One row of the queue, in the user's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueLine {
    /// What was flagged.
    pub title: String,
    /// Whom it is about.
    pub who: String,
    /// The round and the time into it.
    pub when: String,
    /// The same, apart, for a row that sets them in columns.
    pub round: u16,
    pub clock: String,
    /// Where it happened, as the map's callout names it.
    pub place: Option<String>,
}

pub fn queue_line(finding: &Finding, open: &OpenMatch, words: &Words) -> QueueLine {
    let player = open.players.get(usize::from(finding.player.0));
    let round = open
        .rounds
        .iter()
        .find(|round| round.number == finding.round);
    let ticks_in = round.map_or(0, |round| (finding.tick.0 - round.start.0).max(0));
    // The game runs 64 ticks a second, on every server.
    let seconds = ticks_in / 64;
    let clock = format!("{}:{:02}", seconds / 60, seconds % 60);
    QueueLine {
        title: flag_title(finding.flag, words),
        who: player.map(|player| player.name.clone()).unwrap_or_default(),
        when: format!("Round {}, {clock}", finding.round),
        round: finding.round,
        clock,
        place: finding_place(finding).map(place_title),
    }
}

/// Why a flag matters, then each piece of its evidence, as sentences.
pub fn evidence_sentences(finding: &Finding, open: &OpenMatch, words: &Words) -> Vec<String> {
    let why = plain(format!("flag_{}_why", flag_key(finding.flag)));
    let evidence = finding
        .evidence
        .iter()
        .map(|evidence| evidence_message(evidence, &open.players));
    std::iter::once(why)
        .chain(evidence)
        .map(|message| words.sentence(&message))
        .collect()
}

pub(crate) fn plain(key: String) -> Message {
    Message {
        key,
        facts: std::collections::BTreeMap::new(),
    }
}
