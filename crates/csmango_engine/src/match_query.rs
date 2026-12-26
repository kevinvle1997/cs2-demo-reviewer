use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::index::MatchRow;
use crate::maps::map_title;
use crate::match_line::PlayerLine;
use crate::my_record::MatchEnd;
use crate::types::{SteamId, Team};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchColumn {
    #[default]
    Added,
    Map,
    Result,
    KillsDeaths,
    Adr,
    Flags,
}

impl MatchColumn {
    /// Whether the column is read from the user's own line in a match,
    /// which no row has before the user is known.
    pub fn is_of_my_line(self) -> bool {
        match self {
            Self::Result | Self::KillsDeaths | Self::Adr | Self::Flags => true,
            Self::Added | Self::Map => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOrder {
    #[default]
    Descending,
    Ascending,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchQuery {
    pub text: String,
    pub map: Option<String>,
    pub end: Option<MatchEnd>,
    pub flagged_only: bool,
    pub column: MatchColumn,
    pub order: SortOrder,
}

impl MatchQuery {
    pub fn narrows(&self) -> bool {
        !self.text.trim().is_empty()
            || self.map.is_some()
            || self.end.is_some()
            || self.flagged_only
    }

    /// The query as it can be asked with no player known as the user: its
    /// filters and sort by the user's own line are let go, since every row
    /// would fail them or tie. The list says why they cannot be used.
    pub fn without_my_line(self) -> Self {
        let sorted_by_mine = self.column.is_of_my_line();
        Self {
            end: None,
            flagged_only: false,
            column: if sorted_by_mine {
                MatchColumn::Added
            } else {
                self.column
            },
            order: if sorted_by_mine {
                SortOrder::default()
            } else {
                self.order
            },
            ..self
        }
    }

    /// The query in use for a user who may not be known yet.
    pub fn for_me(&self, me: Option<SteamId>) -> Self {
        match me {
            Some(_) => self.clone(),
            None => self.clone().without_my_line(),
        }
    }

    pub fn sorted_by(self, column: MatchColumn) -> Self {
        let again = self.column == column && column != MatchColumn::Added;
        let order = if again {
            reversed(self.order)
        } else {
            first_order(column)
        };
        Self {
            column,
            order,
            ..self
        }
    }
}

fn reversed(order: SortOrder) -> SortOrder {
    match order {
        SortOrder::Ascending => SortOrder::Descending,
        SortOrder::Descending => SortOrder::Ascending,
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

pub fn matches_shown(matches: &[MatchRow], query: &MatchQuery, me: Option<SteamId>) -> Vec<usize> {
    let query = &query.for_me(me);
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
        by_column.then_with(|| b.listed_at().cmp(&a.listed_at()))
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

fn key(row: &MatchRow, column: MatchColumn, me: Option<SteamId>) -> Option<f64> {
    let line = row.line_of(me);
    let of_line = |value: fn(&MatchRow, &PlayerLine) -> f64| line.map(|line| value(row, line));
    match column {
        // Milliseconds since 1970 fit an f64 exactly for the next 280,000 years.
        MatchColumn::Added | MatchColumn::Map => Some(row.listed_at().0 as f64),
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

pub fn maps_in(matches: &[MatchRow]) -> Vec<String> {
    // A library has thousands of matches on a dozen maps: find the
    // dozen first, so that only they are copied and sorted.
    let distinct: BTreeSet<&str> = matches.iter().map(|row| row.map.as_str()).collect();
    let mut maps: Vec<String> = distinct.into_iter().map(str::to_owned).collect();
    maps.sort_by_cached_key(|map| (map_title(map), map.clone()));
    maps
}
