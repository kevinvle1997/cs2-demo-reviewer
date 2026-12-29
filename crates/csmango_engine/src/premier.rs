//! Premier and Competitive demos, pulled from Valve by themselves. The
//! Steam helper asks the game coordinator, through the Steam client already
//! running on the PC, for the player's last eight matches. With a Steam Web
//! API key and the game authentication code, the share-code chain names the
//! matches before those as well. Each match's demo is downloaded from
//! Valve's replay servers and imported like a found demo.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::driver::ArchiveFile;
use crate::game_coordinator::GcMatch;
use crate::kept::Kept;
use crate::problem::UserFile;
use crate::share_code::{match_code, share_code_text};
use crate::types::SteamId;

/// Valve keeps a matchmaking demo for about a month.
const DEMO_KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A demo is uploaded some minutes after the match ends, and on a busy day
/// later. A match this recent with no demo yet is looked at again.
const DEMO_UP_WITHIN: Duration = Duration::from_secs(24 * 60 * 60);
/// What is known of a match is kept well past its demo's month, so that
/// the last eight listed after a long break are not looked at again.
const SETTLED_KEPT: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// Codes walked whose match was not settled are kept to ask again, up to
/// this many: a month of play for most.
const WAITING_CODES_KEPT: usize = 60;
/// Wingman has two a side, and the app reads five-a-side matches.
const MOST_PLAYERS_IN_WINGMAN: usize = 4;

/// The first look waits until the app has opened its window and listed
/// the library.
pub const PREMIER_FIRST_LOOK: Duration = Duration::from_secs(60);
/// A match that has no demo yet usually has one within the hour.
pub const PREMIER_LOOK_SOON: Duration = Duration::from_secs(20 * 60);
/// After CS2 closes: long enough for the last match's demo to be uploaded.
pub const PREMIER_LOOK_AFTER_GAME: Duration = Duration::from_secs(5 * 60);
/// Most share codes walked in one look. Each is one call to Steam's Web
/// API, and a first look from an old code can have a month of them.
pub const PREMIER_CODES_PER_LOOK: usize = 60;

pub const NEXT_CODE_ADDRESS: &str =
    "https://api.steampowered.com/ICSGOPlayers_730/GetNextMatchSharingCode/v1";
/// Steam's Web API says "no newer match" with this in place of a code.
const NO_NEWER_CODE: &str = "n/a";

/// The Steam helper, boiler-writter by AkiVer (MIT), as its own npm
/// package: the same build CS Demo Manager runs, with Valve's
/// `steam_api` library beside it. The version is pinned, so a new one is
/// taken on purpose.
pub const PREMIER_HELPER_PACKAGE: &str =
    "https://registry.npmjs.org/@akiver/boiler-writter/-/boiler-writter-1.7.0.tgz";
const PREMIER_HELPER_IN_PACKAGE: &str = "package/dist/bin/";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PremierSettings {
    pub on: bool,
    /// From steamcommunity.com/dev/apikey. Empty when not given.
    pub web_api_key: String,
    /// The game authentication code from Steam's help site.
    pub auth_code: String,
    /// A share code of one of the player's own matches, where the chain
    /// starts.
    pub first_code: String,
    pub look_every: LookEvery,
    /// The first look waits for CS2 to close, or the clock, instead of
    /// coming a minute after the app opens.
    pub no_look_at_start: bool,
    pub history: History,
}

/// How often the matches are looked for, besides after CS2 closes. Each
/// look shows the player in CS2 to Steam friends for a few seconds, so not
/// often by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookEvery {
    Hour,
    #[default]
    ThreeHours,
    SixHours,
    /// Only after CS2 closes, and soon again for a demo still on its way.
    WhenGameCloses,
}

impl LookEvery {
    pub fn interval(self) -> Option<Duration> {
        let hours = |hours: u64| Some(Duration::from_secs(hours * 60 * 60));
        match self {
            Self::Hour => hours(1),
            Self::ThreeHours => hours(3),
            Self::SixHours => hours(6),
            Self::WhenGameCloses => None,
        }
    }
}

/// How far back the matches are downloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum History {
    /// Only the last 8 Steam lists, so no key or share code is used.
    LastEight,
    #[default]
    Everything,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PremierChange {
    On(bool),
    LookEvery(LookEvery),
    LookAtStart(bool),
    History(History),
    WebApiKey(String),
    AuthCode(String),
    FirstCode(String),
}

impl PremierChange {
    pub fn is_typed(&self) -> bool {
        match self {
            Self::On(_) | Self::LookEvery(_) | Self::LookAtStart(_) | Self::History(_) => false,
            Self::WebApiKey(_) | Self::AuthCode(_) | Self::FirstCode(_) => true,
        }
    }
}

/// What the share-code chain needs: all three, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryKeys {
    pub web_api_key: String,
    pub auth_code: String,
    pub first_code: String,
}

impl PremierSettings {
    pub fn change(&mut self, change: PremierChange) {
        match change {
            PremierChange::On(on) => self.on = on,
            PremierChange::LookEvery(every) => self.look_every = every,
            PremierChange::LookAtStart(at_start) => self.no_look_at_start = !at_start,
            PremierChange::History(history) => self.history = history,
            PremierChange::WebApiKey(key) => self.web_api_key = key.trim().to_owned(),
            PremierChange::AuthCode(code) => self.auth_code = code.trim().to_owned(),
            PremierChange::FirstCode(code) => {
                self.first_code = share_code_text(&code).unwrap_or_else(|| code.trim().to_owned());
            }
        }
    }

    /// The keys for matches before the last eight, once all three are
    /// given and the share code reads as one.
    pub fn history_keys(&self) -> Option<HistoryKeys> {
        if self.history == History::LastEight {
            return None;
        }
        let given = !self.web_api_key.is_empty() && !self.auth_code.is_empty();
        let first_code = share_code_text(&self.first_code)?;
        given.then(|| HistoryKeys {
            web_api_key: self.web_api_key.clone(),
            auth_code: self.auth_code.clone(),
            first_code,
        })
    }

    /// Whether the share code box holds something that is not a code.
    pub fn first_code_unreadable(&self) -> bool {
        !self.first_code.is_empty() && match_code(&self.first_code).is_none()
    }

    /// Whether the key box holds something that is not a Steam Web API
    /// key, which is 32 hex digits.
    pub fn web_api_key_unreadable(&self) -> bool {
        let key = &self.web_api_key;
        let is_key = key.len() == WEB_API_KEY_DIGITS && key.chars().all(|c| c.is_ascii_hexdigit());
        !key.is_empty() && !is_key
    }

    /// Whether the code box holds something that is not a game
    /// authentication code, which Steam writes as AAAA-AAAAA-AAAA.
    pub fn auth_code_unreadable(&self) -> bool {
        !self.auth_code.is_empty() && !is_grouped(&self.auth_code, &AUTH_CODE_GROUPS)
    }
}

/// Steam's Web API keys are 128 bits written in hex.
const WEB_API_KEY_DIGITS: usize = 32;
/// The lengths of the dash-parted groups of a game authentication code.
const AUTH_CODE_GROUPS: [usize; 3] = [4, 5, 4];

/// Whether text is letters and digits in dash-parted groups of these
/// lengths.
pub(crate) fn is_grouped(text: &str, lengths: &[usize]) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == lengths.len()
        && groups.iter().zip(lengths).all(|(group, length)| {
            group.len() == *length && group.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// What a match came to, once nothing more is to be done for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Settled {
    Downloaded,
    Wingman,
    /// Valve has no demo for it, or no longer.
    NoDemo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettledMatch {
    pub played_s: u64,
    pub settled: Settled,
}

/// What the looks have done so far, kept in `premier.json` beside the
/// settings, so that a demo is downloaded once and the chain goes on from
/// where it stopped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PremierRecord {
    /// The share code the chain was started from, as the settings had it.
    started_from: Option<String>,
    /// The newest code walked to.
    known_code: Option<String>,
    /// Codes walked to whose match was not settled yet.
    waiting_codes: Vec<String>,
    /// By the game coordinator's match id.
    settled: BTreeMap<u64, SettledMatch>,
}

/// How far a look walked the chain: from `start` to the codes after it,
/// oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainWalk {
    pub start: ChainStart,
    pub walked: Vec<String>,
}

/// Where a look walks the chain from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainStart {
    pub code: String,
    /// The first code names a match of the player's too, and no look has
    /// asked for it yet.
    pub first_too: bool,
}

impl Kept for PremierRecord {
    const FILE: UserFile = UserFile::PremierRecord;
}

impl PremierRecord {
    pub fn chain_start(&self, keys: &HistoryKeys) -> ChainStart {
        let same_start = self.started_from.as_deref() == Some(keys.first_code.as_str());
        match (&self.known_code, same_start) {
            (Some(known), true) => ChainStart {
                code: known.clone(),
                first_too: false,
            },
            (Some(_) | None, _) => ChainStart {
                code: keys.first_code.clone(),
                first_too: true,
            },
        }
    }

    /// Codes walked whose match is still to be settled.
    pub fn waiting_codes(&self) -> &[String] {
        &self.waiting_codes
    }

    pub fn is_settled(&self, match_id: u64) -> bool {
        self.settled.contains_key(&match_id)
    }

    pub fn settled(&self) -> &BTreeMap<u64, SettledMatch> {
        &self.settled
    }

    /// Starting again from another first code forgets the codes walked
    /// from the old one; the matches settled stay settled.
    pub fn walk(&mut self, keys: &HistoryKeys, walk: &ChainWalk) {
        if self.started_from.as_deref() != Some(keys.first_code.as_str()) {
            self.started_from = Some(keys.first_code.clone());
            self.waiting_codes.clear();
        }
        let start = &walk.start;
        let first = start.first_too.then(|| start.code.clone());
        for code in first.into_iter().chain(walk.walked.iter().cloned()) {
            if !self.waiting_codes.contains(&code) {
                self.waiting_codes.push(code);
            }
        }
        let newest = walk.walked.last().unwrap_or(&start.code);
        self.known_code = Some(newest.clone());
    }

    pub fn settle(&mut self, found: &GcMatch, settled: Settled) {
        self.settled.insert(
            found.match_id,
            SettledMatch {
                played_s: found.played_s,
                settled,
            },
        );
    }

    /// Drops what no later look needs: codes whose match is settled, and
    /// matches settled long ago.
    pub fn forget_the_past(&mut self, now_s: u64) {
        let settled = &self.settled;
        self.waiting_codes.retain(|code| {
            match_code(code).is_none_or(|code| !settled.contains_key(&code.match_id))
        });
        let excess = self.waiting_codes.len().saturating_sub(WAITING_CODES_KEPT);
        self.waiting_codes.drain(..excess);
        let oldest_kept = now_s.saturating_sub(SETTLED_KEPT.as_secs());
        self.settled
            .retain(|_, found| found.played_s >= oldest_kept);
    }
}

/// What to do with a match the game coordinator listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchTurn {
    Download(ValveDemo),
    Settle(Settled),
    /// Its demo may yet be uploaded: the next look asks again.
    Later,
}

/// A demo on Valve's replay servers, and the name it is saved under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValveDemo {
    pub address: String,
    pub file_name: String,
}

pub fn match_turn(found: &GcMatch, now_s: u64) -> MatchTurn {
    let age = now_s.saturating_sub(found.played_s);
    let is_wingman = (1..=MOST_PLAYERS_IN_WINGMAN).contains(&found.players);
    if is_wingman {
        return MatchTurn::Settle(Settled::Wingman);
    }
    if age > DEMO_KEPT.as_secs() {
        return MatchTurn::Settle(Settled::NoDemo);
    }
    let Some(address) = &found.demo_address else {
        return not_up_yet(age);
    };
    match valve_demo(address) {
        Some(demo) => MatchTurn::Download(demo),
        None => MatchTurn::Settle(Settled::NoDemo),
    }
}

/// What a download that found no file means: a recent match's demo may
/// still be on its way.
pub fn turn_after_no_file(found: &GcMatch, now_s: u64) -> MatchTurn {
    not_up_yet(now_s.saturating_sub(found.played_s))
}

fn not_up_yet(age_s: u64) -> MatchTurn {
    if age_s <= DEMO_UP_WITHIN.as_secs() {
        return MatchTurn::Later;
    }
    MatchTurn::Settle(Settled::NoDemo)
}

/// An address the app downloads from: Valve's replay servers alone, as
/// `http://replay<n>.valve.net/730/<match>_<reservation>.dem.bz2`. They
/// serve plain http, so the address itself is held to that shape and no
/// other host is ever asked.
pub fn valve_demo(address: &str) -> Option<ValveDemo> {
    let after_scheme = address
        .strip_prefix("http://")
        .or_else(|| address.strip_prefix("https://"))?;
    let (host, path) = after_scheme.split_once('/')?;
    let server = host.strip_prefix("replay")?.strip_suffix(".valve.net")?;
    let file_name = path.strip_prefix("730/")?;
    let numbers = file_name.strip_suffix(".dem.bz2")?;
    let (match_part, reservation) = numbers.split_once('_')?;
    let all_digits = [server, match_part, reservation]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    all_digits.then(|| ValveDemo {
        address: address.to_owned(),
        file_name: format!("match730_{numbers}_{server}.dem.bz2"),
    })
}

/// The Web API call for the code after `known`. Every part is held to
/// letters, digits and dashes, so nothing typed can change the address.
pub fn next_code_address(keys: &HistoryKeys, steam_id: SteamId, known: &str) -> String {
    format!(
        "{NEXT_CODE_ADDRESS}?key={}&steamid={}&steamidkey={}&knowncode={}",
        address_safe(&keys.web_api_key),
        steam_id.0,
        address_safe(&keys.auth_code),
        address_safe(known),
    )
}

fn address_safe(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-')
        .collect()
}

#[derive(Deserialize)]
struct NextCodeAnswer {
    result: NextCodeResult,
}

#[derive(Deserialize)]
struct NextCodeResult {
    nextcode: String,
}

/// The answer's code, `None` when there is no newer match, or `Err` when
/// the answer is not one Steam gives.
pub fn next_code_in(answer: &[u8]) -> Result<Option<String>, NextCodeUnreadable> {
    let answer: NextCodeAnswer = serde_json::from_slice(answer).map_err(|_| NextCodeUnreadable)?;
    let code = answer.result.nextcode;
    if code == NO_NEWER_CODE {
        return Ok(None);
    }
    share_code_text(&code).map(Some).ok_or(NextCodeUnreadable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextCodeUnreadable;

/// The helper's files for this PC's system, from the package: `platform`
/// is the package's folder name, such as `win32-x64`.
pub fn premier_helper_files(package: Vec<ArchiveFile>, platform: &str) -> Vec<ArchiveFile> {
    let folder = format!("{PREMIER_HELPER_IN_PACKAGE}{platform}/");
    package
        .into_iter()
        .filter_map(|file| {
            let name = file.name.strip_prefix(&folder)?.to_owned();
            let is_file_in_folder = !name.is_empty() && !name.contains('/');
            is_file_in_folder.then_some(ArchiveFile {
                name,
                contents: file.contents,
            })
        })
        .collect()
}

/// When the next look is due, in milliseconds since 1970.
/// When to look next; `u64::MAX` when only CS2 closing brings a look.
pub fn next_premier_look(looked_ms: u64, waiting_for_demos: bool, every: LookEvery) -> u64 {
    let after = if waiting_for_demos {
        Some(PREMIER_LOOK_SOON)
    } else {
        every.interval()
    };
    after.map_or(u64::MAX, |after| looked_ms.saturating_add(millis_of(after)))
}

/// CS2 just closed: the match played is looked for soon, if no look was
/// due sooner.
pub fn premier_look_after_game(closed_ms: u64, due_ms: u64) -> u64 {
    due_ms.min(closed_ms + millis_of(PREMIER_LOOK_AFTER_GAME))
}

fn millis_of(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}
