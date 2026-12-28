use csmango_engine::{
    Finding, FindingFilter, Flag, FlagTopic, ListStep, Message, OpenMatch, PlayerSlot,
    ReviewSettings, Settings, Words, clock_text, finding_place, flag_title, mistake_flags,
    place_after, place_title, queue_order,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewQueue {
    filter: FindingFilter,
    order: Vec<usize>,
    selected: Option<usize>,
    set_aside: Vec<usize>,
    shows_set_aside: bool,
    review: ReviewSettings,
}

impl ReviewQueue {
    pub fn new(open: &OpenMatch, settings: &Settings) -> Self {
        let filter = FindingFilter {
            player: me_in(open, settings),
            ..FindingFilter::default()
        };
        let review = settings.review.clone();
        Self {
            filter,
            order: queue_order(&open.findings, &filter, &review),
            selected: None,
            set_aside: Vec::new(),
            shows_set_aside: review.show_set_aside,
            review,
        }
    }

    /// Lays the queue out again after the review settings changed.
    pub fn set_review(&mut self, review: &ReviewSettings, open: &OpenMatch) {
        if *review == self.review {
            return;
        }
        if review.show_set_aside != self.review.show_set_aside {
            self.shows_set_aside = review.show_set_aside;
        }
        self.review = review.clone();
        self.set_filter(self.filter, open);
    }

    fn order_of(&self, filter: &FindingFilter, open: &OpenMatch) -> Vec<usize> {
        let mut order = queue_order(&open.findings, filter, &self.review);
        if !self.shows_set_aside {
            order.retain(|finding| !self.set_aside.contains(finding));
        }
        grouped(order, &open.findings)
    }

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

    pub fn toggle_set_aside(&mut self, open: &OpenMatch) {
        self.shows_set_aside = !self.shows_set_aside;
        self.set_filter(self.filter, open);
    }

    pub fn shows_set_aside(&self) -> bool {
        self.shows_set_aside
    }

    pub fn set_aside_count(&self, open: &OpenMatch) -> usize {
        let shown = queue_order(&open.findings, &self.filter, &self.review);
        shown
            .iter()
            .filter(|finding| self.set_aside.contains(finding))
            .count()
    }

    pub fn filter(&self) -> FindingFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: FindingFilter, open: &OpenMatch) {
        self.filter = filter;
        self.order = self.order_of(&filter, open);
        self.selected = self.selected.filter(|finding| self.order.contains(finding));
    }

    pub fn findings_changed(&mut self, open: &OpenMatch) {
        self.set_filter(self.filter, open);
        self.selected = None;
    }

    pub fn count_on(&self, topic: Option<FlagTopic>, open: &OpenMatch) -> usize {
        let filter = FindingFilter {
            player: self.filter.player,
            flag: None,
            topic,
        };
        self.order_of(&filter, open).len()
    }

    pub fn order(&self) -> &[usize] {
        &self.order
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, finding: usize) {
        if self.order.contains(&finding) {
            self.selected = Some(finding);
        }
    }

    pub fn place(&self) -> Option<usize> {
        let selected = self.selected?;
        self.order.iter().position(|shown| *shown == selected)
    }

    /// The flags a list shows: a session's few until the user asks for
    /// the whole queue, and the whole queue too once the selected flag
    /// lies past the few, so that stepping never leaves the list.
    pub fn listed(&self, whole: bool) -> &[usize] {
        let Some(few) = self.review.session.flags() else {
            return &self.order;
        };
        let selected_lies_past = self.place().is_some_and(|place| place >= few);
        if whole || selected_lies_past {
            return &self.order;
        }
        &self.order[..few.min(self.order.len())]
    }

    pub fn step(&mut self, step: ListStep) -> Option<usize> {
        let at = self
            .selected
            .and_then(|finding| self.order.iter().position(|shown| *shown == finding));
        let to = place_after(at, step, self.order.len())?;
        self.selected = self.order.get(to).copied();
        self.selected
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub count: usize,
    pub place: Option<(String, usize)>,
}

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

pub fn flagged_rounds(findings: &[usize], open: &OpenMatch) -> Vec<u16> {
    findings
        .iter()
        .filter_map(|finding| Some(open.findings.get(*finding)?.round))
        .collect()
}

pub(crate) fn me_in(open: &OpenMatch, settings: &Settings) -> Option<PlayerSlot> {
    let me = settings.my_steam_id?;
    let player = open.players.iter().find(|player| player.steam_id == me)?;
    Some(player.slot)
}

pub fn player_after(player: Option<PlayerSlot>, open: &OpenMatch) -> Option<PlayerSlot> {
    let next = player.map_or(0, |slot| usize::from(slot.0) + 1);
    open.players.get(next).map(|player| player.slot)
}

pub fn flag_after(flag: Option<Flag>) -> Option<Flag> {
    let mut flags = mistake_flags();
    match flag {
        None => flags.next(),
        Some(flag) => flags.skip_while(|listed| *listed != flag).nth(1),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueLine {
    pub title: String,
    pub who: String,
    pub when: String,
    pub round: u16,
    pub clock: String,
    pub place: Option<String>,
}

pub fn queue_line(finding: &Finding, open: &OpenMatch, words: &Words) -> QueueLine {
    let player = open.players.get(usize::from(finding.player.0));
    let round = open
        .rounds
        .iter()
        .find(|round| round.number == finding.round);
    let clock = round.map_or_else(|| clock_text(0), |round| round.clock_at(finding.tick));
    QueueLine {
        title: flag_title(finding.flag, words),
        who: player.map(|player| player.name.clone()).unwrap_or_default(),
        when: format!("Round {}, {clock}", finding.round),
        round: finding.round,
        clock,
        place: finding_place(finding).map(place_title),
    }
}

pub(crate) fn plain(key: String) -> Message {
    Message {
        key,
        facts: std::collections::BTreeMap::new(),
    }
}
