//! The list of matches as the user narrows it: words typed, a map, a
//! result, only matches with flags, and a column to sort by.

use std::cmp::Ordering;

use crate::index::MatchRow;
use crate::maps::map_title;
use crate::match_line::PlayerLine;
use crate::my_record::MatchEnd;
use crate::types::{SteamId, Team};

/// A column of the list of matches the user can sort by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchColumn {
    /// When the match was added: the list's own order.
    #[default]
    Added,
    Map,
    /// By rounds won less rounds lost.
    Result,
    /// By kills less deaths.
    KillsDeaths,
    Adr,
    Flags,
}

/// Which way a column is sorted. Each column starts on what is most
/// often wanted: the newest, the biggest number, A before Z.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOrder {
    #[default]
    Descending,
    Ascending,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchQuery {
    /// Words the map's name must hold, in any case.
    pub text: String,
    /// The map in the game's own name, `de_mirage`.
    pub map: Option<String>,
    /// Only matches that ended this way for the user.
    pub end: Option<MatchEnd>,
    /// Only matches where the user has flags.
    pub flagged_only: bool,
    pub column: MatchColumn,
    pub order: SortOrder,
}

impl MatchQuery {
    /// Whether the user narrowed the list at all; the sort does not count.
    pub fn narrows(&self) -> bool {
        !self.text.trim().is_empty()
            || self.map.is_some()
            || self.end.is_some()
            || self.flagged_only
    }

    /// The query sorted by a column: the same column again turns its
    /// order. The list's own order, newest first, never turns: it is the
    /// way back from any other.
    pub fn sorted_by(self, column: MatchColumn) -> Self {
        let again = self.column == column && column != MatchColumn::Added;
        let order = match (again, self.order) {
            (true, SortOrder::Descending) => SortOrder::Ascending,
            (true, SortOrder::Ascending) | (false, _) => first_order(column),
        };
        Self {
            column,
            order,
            ..self
        }
    }
}

fn first_order(column: MatchColumn) -> SortOrder {
    match column {
        MatchColumn::Map => SortOrder::Ascending,
        MatchColumn::Added
        | MatchColumn::Result
        | MatchColumn::KillsDeaths
        | MatchColumn::Adr
        | MatchColumn::Flags => SortOrder::Descending,
    }
}

/// The places in `matches` of the rows the query keeps, in its order.
/// Rows tie on the newest first. A match the user did not play is kept
/// only while nothing about the user is asked, and sorts last on the
/// user's own columns.
pub fn matches_shown(matches: &[MatchRow], query: &MatchQuery, me: Option<SteamId>) -> Vec<usize> {
    let words = query.text.trim().to_lowercase();
    let mut shown: Vec<usize> = matches
        .iter()
        .enumerate()
        .filter(|(_, row)| kept(row, query, Asked { me, words: &words }))
        .map(|(place, _)| place)
        .collect();
    let sorting = Sorting {
        column: query.column,
        order: query.order,
        me,
    };
    shown.sort_by(|a, b| {
        let (a, b) = (&matches[*a], &matches[*b]);
        let by_column = sorting.compare(a, b);
        by_column.then_with(|| b.added.cmp(&a.added))
    });
    shown
}

#[derive(Clone, Copy)]
struct Asked<'a> {
    me: Option<SteamId>,
    words: &'a str,
}

fn kept(row: &MatchRow, query: &MatchQuery, asked: Asked<'_>) -> bool {
    let named = asked.words.is_empty()
        || map_title(&row.map).to_lowercase().contains(asked.words)
        || row.map.to_lowercase().contains(asked.words);
    let on_map = query.map.as_ref().is_none_or(|map| *map == row.map);
    let line = row.line_of(asked.me);
    let ended = query
        .end
        .is_none_or(|end| line.is_some_and(|line| row.end_for(line.team) == end));
    let flagged = !query.flagged_only || line.is_some_and(|line| line.flags > 0);
    named && on_map && ended && flagged
}

#[derive(Clone, Copy)]
struct Sorting {
    column: MatchColumn,
    order: SortOrder,
    me: Option<SteamId>,
}

impl Sorting {
    fn compare(self, a: &MatchRow, b: &MatchRow) -> Ordering {
        if self.column == MatchColumn::Map {
            let by_name = map_title(&a.map).cmp(&map_title(&b.map));
            return in_order(by_name, self.order);
        }
        let (a_key, b_key) = (key(a, self.column, self.me), key(b, self.column, self.me));
        match (a_key, b_key) {
            (Some(a_key), Some(b_key)) => in_order(a_key.total_cmp(&b_key), self.order),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }
}

fn in_order(ordering: Ordering, order: SortOrder) -> Ordering {
    match order {
        SortOrder::Ascending => ordering,
        SortOrder::Descending => ordering.reverse(),
    }
}

/// What a row sorts on, `None` for a column of the user's own when the
/// user did not play.
fn key(row: &MatchRow, column: MatchColumn, me: Option<SteamId>) -> Option<f64> {
    let line = row.line_of(me);
    let of_line = |value: fn(&MatchRow, &PlayerLine) -> f64| line.map(|line| value(row, line));
    match column {
        // Milliseconds since 1970 fit an f64 exactly for the next 280,000 years.
        MatchColumn::Added | MatchColumn::Map => Some(row.added.0 as f64),
        MatchColumn::Result => of_line(|row, line| margin(row, line.team)),
        MatchColumn::KillsDeaths => {
            of_line(|_, line| f64::from(line.kills) - f64::from(line.deaths))
        }
        MatchColumn::Adr => of_line(|_, line| f64::from(line.adr())),
        MatchColumn::Flags => of_line(|_, line| f64::from(line.flags)),
    }
}

fn margin(row: &MatchRow, team: Team) -> f64 {
    let (a, b) = (f64::from(row.score.team_a), f64::from(row.score.team_b));
    match team {
        Team::A => a - b,
        Team::B => b - a,
    }
}

/// Every map the list holds, by its shown name, for the filter.
pub fn maps_in(matches: &[MatchRow]) -> Vec<String> {
    let mut maps: Vec<String> = matches.iter().map(|row| row.map.clone()).collect();
    maps.sort_by_cached_key(|map| (map_title(map), map.clone()));
    maps.dedup();
    maps
}
