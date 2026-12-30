//! The user's recent FACEIT matches, from FACEIT's Data API, so the app can
//! list the ones whose demo is not in the library yet. The demo file itself
//! sits behind FACEIT's Downloads API, which takes no new apps, so the user
//! fetches it from the match room and a watched folder imports it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::constants::{
    FACEIT_ANSWER_LIMIT, FACEIT_API, FACEIT_HISTORY_LIMIT, FACEIT_ROOM, FACEIT_TIME_LIMIT,
    SAME_MATCH_PLAYER_PERCENT,
};
use crate::driver::{ApiRequest, DownloadDriver, DriverError, Failed, Reason};
use crate::index::MatchRow;
use crate::log::UnixMillis;
use crate::problem::Problem;
use crate::types::SteamId;

const GAME: &str = "cs2";
const FINISHED: &str = "finished";
const MILLIS_A_SECOND: u64 = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceitSettings {
    pub api_key: Option<String>,
    pub look_every: FaceitLookEvery,
    pub list_days: ListDays,
}

/// How often FACEIT is asked for new matches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceitLookEvery {
    /// FACEIT's demo is ready a few minutes after a match ends, so a look
    /// this often lists a match about as soon as it can be fetched, at six
    /// asks an hour, far inside what FACEIT allows a free key.
    #[default]
    TenMinutes,
    Hour,
    /// Only when the key changes or Check now is pressed.
    WhenAsked,
}

impl FaceitLookEvery {
    pub fn interval(self) -> Option<Duration> {
        match self {
            Self::TenMinutes => Some(Duration::from_secs(10 * 60)),
            Self::Hour => Some(Duration::from_secs(60 * 60)),
            Self::WhenAsked => None,
        }
    }
}

/// How far back the list of matches not yet imported reaches. FACEIT is
/// asked for a month, the most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListDays {
    Week,
    TwoWeeks,
    #[default]
    Month,
}

impl ListDays {
    pub fn days(self) -> u64 {
        match self {
            Self::Week => 7,
            Self::TwoWeeks => 14,
            Self::Month => 30,
        }
    }

    /// Whether a match that started then is still listed now.
    pub fn lists(self, started: UnixMillis, now: UnixMillis) -> bool {
        let reach = self.days() * 24 * 60 * 60 * 1000;
        now.0.saturating_sub(started.0) <= reach
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceitChange {
    LookEvery(FaceitLookEvery),
    ListDays(ListDays),
}

impl FaceitSettings {
    /// Keeps a key as typed, less the spaces around it; an empty one is no key.
    pub fn change(&mut self, change: FaceitChange) {
        match change {
            FaceitChange::LookEvery(every) => self.look_every = every,
            FaceitChange::ListDays(days) => self.list_days = days,
        }
    }

    pub fn set_key(&mut self, typed: &str) {
        let key = typed.trim();
        self.api_key = (!key.is_empty()).then(|| key.to_owned());
    }

    /// Whether the key kept is not shaped like a FACEIT key, which is a
    /// UUID: hex digits grouped 8-4-4-4-12.
    pub fn key_unreadable(&self) -> bool {
        self.api_key.as_deref().is_some_and(|key| {
            let hex = key.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
            !(hex && crate::premier::is_grouped(key, &FACEIT_KEY_GROUPS))
        })
    }
}

/// The lengths of the dash-parted groups of a UUID.
const FACEIT_KEY_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceitMatchId(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceitResult {
    Won,
    Lost,
    /// FACEIT names no winner, as for a match it ended early.
    NotKnown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FaceitMatch {
    pub match_id: FaceitMatchId,
    pub started: UnixMillis,
    pub finished: UnixMillis,
    /// Such as "5v5 RANKED", as FACEIT names its queue or event.
    pub competition: String,
    pub result: FaceitResult,
    /// The other team's name on FACEIT, such as "team_Shroud".
    pub opponents: String,
    pub players: Vec<SteamId>,
}

impl FaceitMatch {
    /// The match room, where Watch Demo fetches the demo.
    pub fn room_url(&self) -> String {
        format!("{FACEIT_ROOM}{}", self.match_id.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FaceitAsk<'a> {
    pub api_key: &'a str,
    pub me: SteamId,
}

/// The user's finished FACEIT matches of the last month, newest first.
pub fn faceit_matches(
    ask: FaceitAsk<'_>,
    download: &dyn DownloadDriver,
) -> Result<Vec<FaceitMatch>, Failed> {
    if !is_plain_id(ask.api_key) {
        return Err(Problem::FaceitKeyRefused.into());
    }
    let player = faceit_player(ask, download)?;
    let history_url =
        format!("{FACEIT_API}/players/{player}/history?game={GAME}&limit={FACEIT_HISTORY_LIMIT}");
    let history = answer(&history_url, ask.api_key, download)?;
    let read: HistoryAnswer = serde_json::from_str(&history).map_err(unread)?;
    let mut matches: Vec<FaceitMatch> = read
        .items
        .into_iter()
        .filter_map(|item| faceit_match(item, &player, ask.me))
        .collect();
    matches.sort_by_key(|one| Reverse(one.finished));
    Ok(matches)
}

/// The matches with no stored demo yet, in the order given. Each stored
/// match stands for one FACEIT match at most, and only for one that had
/// started by the time the demo arrived.
pub fn faceit_not_imported(matches: &[FaceitMatch], rows: &[MatchRow]) -> Vec<FaceitMatch> {
    let mut library = Library::of(rows);
    matches
        .iter()
        .filter(|faceit| !library.claims(faceit))
        .cloned()
        .collect()
}

/// The stored matches as the FACEIT ones are matched up with them, found
/// by player: a FACEIT match looks only at the rows its players are in,
/// not at every row of a library of thousands.
struct Library<'a> {
    rows: &'a [MatchRow],
    /// Each player's rows, by place in `rows`, each place once.
    places_of: HashMap<SteamId, Vec<usize>>,
    /// Rows that already stand for a FACEIT match.
    claimed: Vec<bool>,
    /// How many players each row shares with the FACEIT match being
    /// matched up, back to 0 after it.
    shared: Vec<usize>,
    /// The rows `shared` counted for that match.
    counted: Vec<usize>,
}

impl<'a> Library<'a> {
    fn of(rows: &'a [MatchRow]) -> Self {
        let mut places_of: HashMap<SteamId, Vec<usize>> = HashMap::new();
        for (place, row) in rows.iter().enumerate() {
            for line in &row.lines {
                let places = places_of.entry(line.steam_id).or_default();
                if places.last() != Some(&place) {
                    places.push(place);
                }
            }
        }
        Self {
            rows,
            places_of,
            claimed: vec![false; rows.len()],
            shared: vec![0; rows.len()],
            counted: Vec::new(),
        }
    }

    /// Whether a stored match stands for this one, which it then claims.
    fn claims(&mut self, faceit: &FaceitMatch) -> bool {
        let Some(place) = self.stored_as(faceit) else {
            return false;
        };
        self.claimed[place] = true;
        true
    }

    /// The unclaimed row stored after the match started that holds the
    /// most of its players, enough of them; the last such row on a tie.
    fn stored_as(&mut self, faceit: &FaceitMatch) -> Option<usize> {
        let players: HashSet<SteamId> = faceit.players.iter().copied().collect();
        let needed = (players.len() * SAME_MATCH_PLAYER_PERCENT)
            .div_ceil(100)
            .max(1);
        self.count_shared(&players);
        let mut best: Option<(usize, usize)> = None;
        for place in self.counted.drain(..) {
            let shared = std::mem::take(&mut self.shared[place]);
            let fits = shared >= needed
                && !self.claimed[place]
                && self.rows[place].added >= faceit.started;
            let beats = best.is_none_or(|best| (shared, place) > best);
            if fits && beats {
                best = Some((shared, place));
            }
        }
        best.map(|(_, place)| place)
    }

    fn count_shared(&mut self, players: &HashSet<SteamId>) {
        for player in players {
            for &place in self.places_of.get(player).into_iter().flatten() {
                if self.shared[place] == 0 {
                    self.counted.push(place);
                }
                self.shared[place] += 1;
            }
        }
    }
}

/// The user's FACEIT player id, found from their Steam account.
fn faceit_player(ask: FaceitAsk<'_>, download: &dyn DownloadDriver) -> Result<String, Failed> {
    let url = format!(
        "{FACEIT_API}/players?game={GAME}&game_player_id={}",
        ask.me.0
    );
    let player = answer(&url, ask.api_key, download)?;
    let read: PlayerAnswer = serde_json::from_str(&player).map_err(unread)?;
    if !is_plain_id(&read.player_id) {
        return Err(Failed::said(
            Problem::FaceitAnswerUnread,
            "the player id is not a plain id".to_owned(),
        ));
    }
    Ok(read.player_id)
}

fn answer(url: &str, api_key: &str, download: &dyn DownloadDriver) -> Result<String, Failed> {
    let request = ApiRequest {
        url,
        bearer: api_key,
        limit: FACEIT_ANSWER_LIMIT,
        time_limit: FACEIT_TIME_LIMIT,
    };
    download.api_text(request).map_err(not_answered)
}

/// FACEIT answers 404 for a Steam account no player uses, and for a player
/// id it does not know.
#[expect(
    clippy::too_many_lines,
    reason = "every reason is named, so a new one is a compile error here"
)]
fn not_answered(error: DriverError) -> Failed {
    match error.reason {
        Reason::DownloadNotAllowed => Problem::FaceitKeyRefused.into(),
        Reason::DownloadGone => Problem::FaceitPlayerNotFound.into(),
        Reason::DownloadFailed(said) => Failed::said(Problem::FaceitNotReached, said),
        Reason::DownloadAskRefused => Failed::said(
            Problem::FaceitNotReached,
            "the server answered 412".to_owned(),
        ),
        other @ (Reason::NotADemo
        | Reason::DemoTruncated { .. }
        | Reason::DataFolderMissing
        | Reason::DiskNotFound
        | Reason::LibraryWriteFailed(_)
        | Reason::LibraryReadFailed(_)
        | Reason::LibraryFull(_)
        | Reason::LibraryNotAllowed(_)
        | Reason::LibraryNotAFolder(_)
        | Reason::StoredDemoMissing(_)
        | Reason::IndexDamaged(_)
        | Reason::UpdaterMissing
        | Reason::FileNotOpened(_)
        | Reason::StoredMatchDamaged(_)
        | Reason::IndexFailed(_)
        | Reason::IndexIsNewer
        | Reason::WorkerNotStarted(_)
        | Reason::SettingsFailed(_)
        | Reason::AlreadyRunning
        | Reason::ClipsNeedWindows
        | Reason::GameNotFound
        | Reason::RecorderNotFound
        | Reason::SteamNotRunning
        | Reason::SteamSignedOut
        | Reason::GameCoordinatorBusy
        | Reason::SteamHelperMissing
        | Reason::SteamHelperFailed(_)
        | Reason::RecorderFailed(_)
        | Reason::RecorderTimedOut
        | Reason::PackedDemoBroken(_)
        | Reason::UpdaterNotStarted(_)
        | Reason::Unclaimed(_)) => Failed::from(DriverError { reason: other }),
    }
}

fn unread(error: serde_json::Error) -> Failed {
    Failed::said(Problem::FaceitAnswerUnread, error.to_string())
}

/// Ids and keys go into an address or a header, so only the letters a
/// FACEIT id is made of are let through.
fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
}

fn faceit_match(item: HistoryItem, player: &str, me: SteamId) -> Option<FaceitMatch> {
    let is_finished = item.status.eq_ignore_ascii_case(FINISHED);
    if !is_finished || !is_plain_id(&item.match_id) {
        return None;
    }
    let mine = item
        .teams
        .iter()
        .find(|(_, team)| team.has(player, me))
        .map(|(faction, _)| faction.as_str());
    let winner = item
        .results
        .as_ref()
        .and_then(|results| results.winner.as_deref());
    let players = item
        .teams
        .values()
        .flat_map(|team| &team.players)
        .filter_map(HistoryPlayer::steam_id)
        .collect();
    Some(FaceitMatch {
        result: result_for(mine, winner),
        opponents: opponents_of(&item.teams, mine),
        match_id: FaceitMatchId(item.match_id),
        started: from_seconds(item.started_at),
        finished: from_seconds(item.finished_at.or(item.started_at)),
        competition: item.competition_name.unwrap_or_default(),
        players,
    })
}

fn result_for(mine: Option<&str>, winner: Option<&str>) -> FaceitResult {
    let (Some(mine), Some(winner)) = (mine, winner) else {
        return FaceitResult::NotKnown;
    };
    if mine == winner {
        FaceitResult::Won
    } else {
        FaceitResult::Lost
    }
}

/// The team that is not the user's. With the user in neither, the first.
fn opponents_of(teams: &BTreeMap<String, HistoryTeam>, mine: Option<&str>) -> String {
    teams
        .iter()
        .find(|(faction, _)| Some(faction.as_str()) != mine)
        .map(|(_, team)| team.nickname.clone())
        .unwrap_or_default()
}

fn from_seconds(seconds: Option<u64>) -> UnixMillis {
    UnixMillis(seconds.unwrap_or(0).saturating_mul(MILLIS_A_SECOND))
}

#[derive(Deserialize)]
struct PlayerAnswer {
    player_id: String,
}

#[derive(Deserialize)]
struct HistoryAnswer {
    #[serde(default)]
    items: Vec<HistoryItem>,
}

#[derive(Deserialize)]
struct HistoryItem {
    match_id: String,
    #[serde(default)]
    status: String,
    started_at: Option<u64>,
    finished_at: Option<u64>,
    competition_name: Option<String>,
    results: Option<HistoryResults>,
    /// By faction, "faction1" and "faction2".
    #[serde(default)]
    teams: BTreeMap<String, HistoryTeam>,
}

#[derive(Deserialize)]
struct HistoryResults {
    winner: Option<String>,
}

#[derive(Deserialize)]
struct HistoryTeam {
    #[serde(default)]
    nickname: String,
    #[serde(default)]
    players: Vec<HistoryPlayer>,
}

impl HistoryTeam {
    fn has(&self, player: &str, me: SteamId) -> bool {
        self.players
            .iter()
            .any(|one| one.player_id == player || one.steam_id() == Some(me))
    }
}

#[derive(Deserialize)]
struct HistoryPlayer {
    #[serde(default)]
    player_id: String,
    /// The Steam ID, as text.
    game_player_id: Option<String>,
}

impl HistoryPlayer {
    fn steam_id(&self) -> Option<SteamId> {
        let id = self.game_player_id.as_deref()?.parse().ok()?;
        Some(SteamId(id))
    }
}
