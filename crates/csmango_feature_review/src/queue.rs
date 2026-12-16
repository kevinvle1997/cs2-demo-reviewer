use csmango_engine::{
    Finding, FindingFilter, Message, OpenMatch, PlayerSlot, Settings, Words, evidence_message,
    flag_key, queue_order,
};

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
    /// The findings the filter shows, the gravest first.
    order: Vec<usize>,
    selected: Option<usize>,
}

impl ReviewQueue {
    /// The queue as it opens: on the user's own flags when the user is in
    /// this match, and on everyone's when not.
    pub fn new(open: &OpenMatch, settings: &Settings) -> Self {
        let filter = FindingFilter {
            player: me_in(open, settings),
            flag: None,
        };
        Self {
            filter,
            order: queue_order(&open.findings, &filter),
            selected: None,
        }
    }

    pub fn filter(&self) -> FindingFilter {
        self.filter
    }

    /// Shows what another filter shows. The selected flag stays selected
    /// if it is still shown.
    pub fn set_filter(&mut self, filter: FindingFilter, open: &OpenMatch) {
        self.filter = filter;
        self.order = queue_order(&open.findings, &filter);
        self.selected = self.selected.filter(|finding| self.order.contains(finding));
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

/// The roster slot of the user in this match, if the user played in it.
pub(crate) fn me_in(open: &OpenMatch, settings: &Settings) -> Option<PlayerSlot> {
    let me = settings.my_steam_id?;
    let player = open.players.iter().find(|player| player.steam_id == me)?;
    Some(player.slot)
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
    QueueLine {
        title: words.sentence(&plain(format!("flag_{}", flag_key(finding.flag)))),
        who: player.map(|player| player.name.clone()).unwrap_or_default(),
        when: format!(
            "Round {}, {}:{:02}",
            finding.round,
            seconds / 60,
            seconds % 60
        ),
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

fn plain(key: String) -> Message {
    Message {
        key,
        facts: std::collections::BTreeMap::new(),
    }
}
