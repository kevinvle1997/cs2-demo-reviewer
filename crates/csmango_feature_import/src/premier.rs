//! Premier and Competitive matches, pulled by themselves: a look asks the
//! Steam helper for the player's last eight matches, walks the share-code
//! chain for the ones before them when the keys are given, and downloads
//! each new demo into a folder of the app's own. The store then queues
//! those demos as found ones.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_engine::{
    ArchiveRequest, Bytes, ChainStart, ChainWalk, DownloadDriver, DriverError, Failed,
    FolderDriver, GcMatch, HistoryKeys, IndexDriver, JobRow, Language, MatchTurn, Message,
    PREMIER_CODES_PER_LOOK, PREMIER_HELPER_PACKAGE, PremierRecord, PremierSettings, Problem,
    Reason, Reply, SettingsDriver, Settled, SteamId, SteamMatchDriver, ValveDemo, found_jobs,
    gc_matches, match_code, match_turn, next_code_address, next_code_in, premier_helper_files,
    read_kept_or_set_aside, save_kept, turn_after_no_file, words_in,
};

/// Larger than any 5v5 demo packed with bzip2, which runs to a few
/// hundred megabytes for a long overtime match.
const DEMO_LIMIT: Bytes = Bytes(1024 * Bytes::MEGABYTE);
/// A 250 MB overtime demo at 35 KB/s. A line that drops or stalls is
/// tried again for the rest well inside it, so it only ends a server that
/// keeps trickling.
const DEMO_TIME: Duration = Duration::from_secs(2 * 60 * 60);
const ANSWER_LIMIT: Bytes = Bytes(Bytes::MEGABYTE);
const ANSWER_TIME: Duration = Duration::from_secs(30);
/// The package is about ten megabytes, and holds every system's build.
const PACKAGE_LIMIT: Bytes = Bytes(100 * Bytes::MEGABYTE);
const PACKAGE_TIME: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy)]
pub struct PremierDrivers<'a> {
    pub steam: &'a dyn SteamMatchDriver,
    pub download: &'a dyn DownloadDriver,
    pub folders: &'a dyn FolderDriver,
    /// `premier.json`, what the looks have done so far.
    pub record: &'a dyn SettingsDriver,
}

pub struct PremierLookRequest<'a> {
    pub settings: &'a PremierSettings,
    /// The player picked in the app, for the chain when the helper does
    /// not say which account Steam is signed in to.
    pub me: Option<SteamId>,
    pub into: &'a Path,
    pub now_s: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PremierLook {
    pub downloaded: Vec<PathBuf>,
    pub listed: usize,
    pub codes_walked: usize,
    /// Matches whose demo is not up yet, or did not download this time.
    pub waiting: usize,
    /// Matches with nothing more to do: Wingman, or no demo.
    pub settled: usize,
    /// What kept part of the look from being done, while the rest was.
    pub problem: Option<Problem>,
}

pub struct PremierLookController<'a> {
    pub drivers: PremierDrivers<'a>,
}

impl PremierLookController<'_> {
    pub fn look(&self, request: &PremierLookRequest<'_>) -> Result<Reply<PremierLook>, Failed> {
        let look = look_for_new_matches(self.drivers, request)?;
        Ok(Reply {
            sentences: look_sentences(&look),
            value: look,
        })
    }
}

/// The look itself: the last eight, the chain, then each new match's demo.
fn look_for_new_matches(
    drivers: PremierDrivers<'_>,
    request: &PremierLookRequest<'_>,
) -> Result<PremierLook, Failed> {
    if !drivers.steam.is_installed() {
        return Err(Problem::PremierHelperMissing.into());
    }
    let recent = drivers.steam.recent_matches()?;
    let mut matches = listed_matches(&recent.list)?;
    // The record is only the looks' own bookkeeping: one that does not
    // read is set aside, and the next downloads are told apart on import.
    let kept = read_kept_or_set_aside(drivers.record)?;
    let mut going = LookGoing {
        drivers,
        request,
        record: kept.value,
        look: PremierLook {
            listed: matches.len(),
            problem: kept.set_aside,
            ..PremierLook::default()
        },
    };
    let steam_id = recent.steam_id.or(request.me);
    if let (Some(keys), Some(steam_id)) = (request.settings.history_keys(), steam_id) {
        let chain = Chain { keys, steam_id };
        let further_back = going.follow_the_chain(&chain, &matches);
        matches.extend(further_back);
    }
    going.take_the_demos(&matches);
    going.record.forget_the_past(request.now_s);
    save_kept(&going.record, drivers.record)?;
    Ok(going.look)
}

fn listed_matches(list: &[u8]) -> Result<Vec<GcMatch>, Problem> {
    gc_matches(list).map_err(|_| Problem::PremierListUnreadable)
}

/// Whose chain is walked, with what.
struct Chain {
    keys: HistoryKeys,
    steam_id: SteamId,
}

/// A look under way: what it has found so far, and what it will keep.
struct LookGoing<'a> {
    drivers: PremierDrivers<'a>,
    request: &'a PremierLookRequest<'a>,
    record: PremierRecord,
    look: PremierLook,
}

impl LookGoing<'_> {
    /// Walks the chain on from where the last look stopped, and asks the
    /// game coordinator for the matches it names that the last eight do
    /// not hold.
    fn follow_the_chain(&mut self, chain: &Chain, listed: &[GcMatch]) -> Vec<GcMatch> {
        let Chain { keys, steam_id } = chain;
        let start = self.record.chain_start(keys);
        let (walked, refused) = walked_from(self.drivers.download, &start, &|known| {
            next_code_address(keys, *steam_id, known)
        });
        self.look.codes_walked = walked.len();
        self.record.walk(keys, &ChainWalk { start, walked });
        let asked = ask_for_waiting_codes(self.drivers.steam, &self.record, listed);
        self.look.problem = refused.or(asked.problem);
        asked.matches
    }

    fn take_the_demos(&mut self, matches: &[GcMatch]) {
        let mut by_id = BTreeMap::new();
        for found in matches {
            by_id.entry(found.match_id).or_insert(found);
        }
        for found in by_id.into_values() {
            if self.record.is_settled(found.match_id) {
                continue;
            }
            let turn = match match_turn(found, self.request.now_s) {
                MatchTurn::Download(demo) => self.taken(found, &demo),
                turn @ (MatchTurn::Settle(_) | MatchTurn::Later) => turn,
            };
            self.keep_turn(found, turn);
        }
    }

    fn keep_turn(&mut self, found: &GcMatch, turn: MatchTurn) {
        match turn {
            MatchTurn::Settle(Settled::Downloaded) => {
                self.record.settle(found, Settled::Downloaded)
            }
            MatchTurn::Settle(settled) => {
                self.look.settled += 1;
                self.record.settle(found, settled);
            }
            MatchTurn::Later | MatchTurn::Download(_) => self.look.waiting += 1,
        }
    }

    /// Downloads one demo and saves it whole. What it came to, as a turn:
    /// the match settled as downloaded, or one to try again.
    fn taken(&mut self, found: &GcMatch, demo: &ValveDemo) -> MatchTurn {
        let downloaded =
            self.drivers
                .download
                .plain_http_file(request(&demo.address, DEMO_LIMIT, DEMO_TIME));
        let file = self.request.into.join(&demo.file_name);
        let saved = downloaded.and_then(|contents| self.drivers.folders.put_file(&file, &contents));
        match saved {
            Ok(()) => {
                self.look.downloaded.push(file);
                MatchTurn::Settle(Settled::Downloaded)
            }
            Err(DriverError {
                reason: Reason::DownloadGone,
            }) => turn_after_no_file(found, self.request.now_s),
            Err(error) => {
                self.look.problem.get_or_insert(Problem::from(error));
                MatchTurn::Later
            }
        }
    }
}

/// Each answer names the code after the one asked about, until Steam says
/// there is none newer. A refusal ends the walk where it got to.
fn walked_from(
    download: &dyn DownloadDriver,
    start: &ChainStart,
    address_after: &dyn Fn(&str) -> String,
) -> (Vec<String>, Option<Problem>) {
    let mut walked: Vec<String> = Vec::new();
    while walked.len() < PREMIER_CODES_PER_LOOK {
        let known = walked.last().unwrap_or(&start.code);
        let answer = download
            .file(request(&address_after(known), ANSWER_LIMIT, ANSWER_TIME))
            .map_err(chain_problem)
            .and_then(|answer| next_code_in(&answer).map_err(|_| Problem::PremierListUnreadable));
        match answer {
            Ok(Some(code)) => walked.push(code),
            Ok(None) => return (walked, None),
            Err(refused) => return (walked, Some(refused)),
        }
    }
    (walked, None)
}

/// What Steam's Web API means by a refusal: a 403 is the key or the
/// authentication code, a 412 the share code.
fn chain_problem(error: DriverError) -> Problem {
    if error.reason == Reason::DownloadNotAllowed {
        return Problem::SteamKeyRefused;
    }
    if error.reason == Reason::DownloadAskRefused {
        return Problem::ShareCodeRefused;
    }
    Problem::from(error)
}

struct Asked {
    matches: Vec<GcMatch>,
    problem: Option<Problem>,
}

/// The codes walked that the last eight do not already cover: matches
/// further back, each asked of the game coordinator on its own.
fn ask_for_waiting_codes(
    steam: &dyn SteamMatchDriver,
    record: &PremierRecord,
    listed: &[GcMatch],
) -> Asked {
    let is_listed = |match_id: u64| listed.iter().any(|found| found.match_id == match_id);
    let codes: Vec<_> = record
        .waiting_codes()
        .iter()
        .filter_map(|code| match_code(code))
        .filter(|code| !record.is_settled(code.match_id) && !is_listed(code.match_id))
        .collect();
    let mut asked = Asked {
        matches: Vec::new(),
        problem: None,
    };
    for code in codes {
        let found = steam
            .one_match(code)
            .map_err(Problem::from)
            .and_then(|answer| listed_matches(&answer.list));
        match found {
            Ok(found) => asked.matches.extend(found),
            // The helper fails the same way for the rest, as when CS2 was
            // just opened: the next look asks again.
            Err(problem) => {
                asked.problem = Some(problem);
                break;
            }
        }
    }
    asked
}

fn look_sentences(look: &PremierLook) -> Vec<String> {
    let said = |key: &str, count: usize| {
        words_in(Language::English).sentence(&Message {
            key: key.to_owned(),
            facts: BTreeMap::from([("count".to_owned(), count.to_string())]),
        })
    };
    let mut sentences = Vec::new();
    if look.downloaded.is_empty() && look.waiting == 0 {
        sentences.push(said("premier_nothing_new", 0));
    }
    if !look.downloaded.is_empty() {
        sentences.push(said("premier_downloaded", look.downloaded.len()));
    }
    if look.waiting > 0 {
        sentences.push(said("premier_waiting", look.waiting));
    }
    sentences
}

/// Queues the demos a look downloaded, as demos the app found by itself:
/// they wait while CS2 runs, like those in a watched folder.
pub fn queue_downloaded_demos(
    index: &dyn IndexDriver,
    demos: Vec<PathBuf>,
) -> Result<Vec<JobRow>, Problem> {
    let known = index.jobs()?;
    let jobs = found_jobs(demos, &known);
    for job in &jobs {
        index.put_job(job)?;
    }
    Ok(jobs)
}

#[derive(Clone, Copy)]
pub struct PremierSetupDrivers<'a> {
    pub steam: &'a dyn SteamMatchDriver,
    pub download: &'a dyn DownloadDriver,
}

/// Downloads the Steam helper's package and puts this system's build of
/// it where the Steam driver runs it from.
pub fn set_up_premier(drivers: PremierSetupDrivers<'_>) -> Result<(), Failed> {
    let platform = drivers
        .steam
        .platform()
        .ok_or(Problem::PremierHelperMissing)?;
    let package = drivers
        .download
        .archive(request(PREMIER_HELPER_PACKAGE, PACKAGE_LIMIT, PACKAGE_TIME))
        .map_err(|error| Failed {
            problem: Problem::PremierSetupFailed,
            said: Failed::from(error).said,
        })?;
    let files = premier_helper_files(package, platform);
    if files.is_empty() {
        return Err(Problem::PremierSetupFailed.into());
    }
    drivers.steam.install(&files).map_err(|error| Failed {
        problem: Problem::PremierSetupFailed,
        said: Failed::from(error).said,
    })
}

fn request(url: &str, limit: Bytes, time_limit: Duration) -> ArchiveRequest<'_> {
    ArchiveRequest {
        url,
        limit,
        time_limit,
    }
}
