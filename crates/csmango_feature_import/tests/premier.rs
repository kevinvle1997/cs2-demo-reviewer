// The engine's doubles and its match-list writer, shared by path: a test
// helper is not something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;
#[path = "../../csmango_engine/tests/premier/gc_list.rs"]
mod gc_list;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::store::{MemoryFile, MemoryIndex};
use csmango_engine::{
    ApiRequest, ArchiveFile, ArchiveRequest, DownloadDriver, DriverError, FolderDriver, GcAnswer,
    IndexDriver, JobOrigin, JobState, MatchCode, NEXT_CODE_ADDRESS, PREMIER_HELPER_PACKAGE,
    PremierSettings, Problem, Reason, SteamId, SteamMatchDriver, match_code,
};
use csmango_feature_import::{
    PremierDrivers, PremierLook, PremierLookController, PremierLookRequest, PremierSetupDrivers,
    queue_downloaded_demos, set_up_premier,
};
use gc_list::{GcListed, match_list};

const DAY_S: u64 = 24 * 60 * 60;
const NOW_S: u64 = 1_800_000_000;
const ME: SteamId = SteamId(76_561_198_000_000_001);
const FIRST_CODE: &str = "CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA";
const NEXT_CODE: &str = "CSGO-GADqf-jjyJ8-cSP2r-smZRo-TO2xK";
const NEWEST_CODE: &str = "CSGO-bPQEz-PrYTq-u5w8E-ZbUy7-ZeQ3A";

fn address(match_id: u64) -> String {
    format!("http://replay183.valve.net/730/{match_id:021}_1906302874.dem.bz2")
}

fn played(match_id: u64, days_ago: u64, players: usize) -> GcListed {
    let mut seats: Vec<u32> = (1..=10).collect();
    seats.truncate(players);
    GcListed {
        match_id,
        played_s: NOW_S - days_ago * DAY_S,
        reservation_id: 1_906_302_874,
        address: Some(address(match_id)),
        players: seats,
        packed: true,
    }
}

/// The Steam helper as it answers on a PC with Steam open: the last
/// eight, and one match for each code it knows.
#[derive(Default)]
struct Steam {
    installed: bool,
    recent: Vec<u8>,
    by_code: BTreeMap<u64, Vec<u8>>,
    asked: RefCell<Vec<MatchCode>>,
    installed_files: RefCell<Vec<String>>,
}

impl SteamMatchDriver for Steam {
    fn platform(&self) -> Option<&'static str> {
        Some("win32-x64")
    }

    fn is_installed(&self) -> bool {
        self.installed
    }

    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError> {
        let names = files.iter().map(|file| file.name.clone());
        self.installed_files.borrow_mut().extend(names);
        Ok(())
    }

    fn recent_matches(&self) -> Result<GcAnswer, DriverError> {
        Ok(GcAnswer {
            steam_id: Some(ME),
            list: self.recent.clone(),
        })
    }

    fn one_match(&self, code: MatchCode) -> Result<GcAnswer, DriverError> {
        self.asked.borrow_mut().push(code);
        Ok(GcAnswer {
            steam_id: Some(ME),
            list: self
                .by_code
                .get(&code.match_id)
                .cloned()
                .unwrap_or_default(),
        })
    }
}

/// Valve's servers: each address answers with its file or a reason.
#[derive(Default)]
struct Web {
    answers: BTreeMap<String, Result<Vec<u8>, Reason>>,
    asked: RefCell<Vec<String>>,
}

impl Web {
    fn answer(&self, url: &str) -> Result<Vec<u8>, DriverError> {
        self.asked.borrow_mut().push(url.to_owned());
        let key = url.split_once('?').map_or(url, |(base, query)| {
            let known = query.rsplit("knowncode=").next().unwrap_or("");
            if base == NEXT_CODE_ADDRESS {
                known
            } else {
                url
            }
        });
        self.answers
            .get(key)
            .cloned()
            .unwrap_or(Err(Reason::DownloadGone))
            .map_err(|reason| DriverError { reason })
    }

    fn next_code(mut self, known: &str, next: Result<&str, Reason>) -> Self {
        let body = next.map(|code| format!(r#"{{"result":{{"nextcode":"{code}"}}}}"#).into_bytes());
        self.answers.insert(known.to_owned(), body);
        self
    }

    fn demo(mut self, match_id: u64) -> Self {
        let demo = format!("demo of {match_id}").into_bytes();
        self.answers.insert(address(match_id), Ok(demo));
        self
    }
}

impl DownloadDriver for Web {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        self.answer(request.url)?;
        let file = |name: &str| ArchiveFile {
            name: name.to_owned(),
            contents: vec![1],
        };
        Ok(vec![
            file("package/dist/bin/win32-x64/boiler-writter.exe"),
            file("package/dist/bin/win32-x64/steam_api64.dll"),
            file("package/dist/bin/linux-x64/boiler-writter"),
        ])
    }

    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        assert!(
            request.url.starts_with("https://"),
            "the Web API is asked over https"
        );
        self.answer(request.url)
    }

    fn plain_http_file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        self.answer(request.url)
    }

    fn api_text(&self, _request: ApiRequest<'_>) -> Result<String, DriverError> {
        unreachable!("a Premier look sends no key in a header")
    }
}

#[derive(Default)]
struct Disk(RefCell<BTreeMap<PathBuf, Vec<u8>>>);

impl FolderDriver for Disk {
    fn files_in(&self, _folder: &Path) -> Result<Vec<csmango_engine::FileSeen>, DriverError> {
        Ok(Vec::new())
    }

    fn game_replays(&self) -> Option<PathBuf> {
        None
    }

    fn put_file(&self, file: &Path, contents: &[u8]) -> Result<(), DriverError> {
        self.0
            .borrow_mut()
            .insert(file.to_owned(), contents.to_vec());
        Ok(())
    }

    fn remove_file(&self, file: &Path) -> Result<(), DriverError> {
        self.0.borrow_mut().remove(file);
        Ok(())
    }
}

struct Pc {
    steam: Steam,
    web: Web,
    disk: Disk,
    record: MemoryFile,
}

impl Pc {
    fn with(steam: Steam, web: Web) -> Self {
        Self {
            steam,
            web,
            disk: Disk::default(),
            record: MemoryFile::default(),
        }
    }

    fn look(&self, settings: &PremierSettings) -> Result<PremierLook, Problem> {
        let controller = PremierLookController {
            drivers: PremierDrivers {
                steam: &self.steam,
                download: &self.web,
                folders: &self.disk,
                record: &self.record,
            },
        };
        let request = PremierLookRequest {
            settings,
            me: None,
            into: Path::new("downloads"),
            now_s: NOW_S,
        };
        controller
            .look(&request)
            .map(|reply| reply.value)
            .map_err(Problem::from)
    }

    fn files(&self) -> Vec<PathBuf> {
        self.disk.0.borrow().keys().cloned().collect()
    }
}

fn installed(recent: &[GcListed]) -> Steam {
    Steam {
        installed: true,
        recent: match_list(recent),
        ..Steam::default()
    }
}

fn saved_as(match_id: u64) -> PathBuf {
    Path::new("downloads").join(format!("match730_{match_id:021}_1906302874_183.dem.bz2"))
}

#[test]
fn the_last_eight_are_downloaded_once_and_wingman_is_passed_over() {
    let steam = installed(&[played(1, 1, 10), played(2, 2, 4), played(3, 3, 10)]);
    let pc = Pc::with(steam, Web::default().demo(1).demo(3));
    let first = pc.look(&PremierSettings::default()).expect("the look runs");
    assert_eq!(
        first.downloaded,
        [saved_as(1), saved_as(3)],
        "both five-a-side demos are downloaded"
    );
    assert_eq!(first.settled, 1, "the Wingman match is settled unasked");
    assert_eq!(pc.files(), [saved_as(1), saved_as(3)], "and saved whole");
    let again = pc.look(&PremierSettings::default()).expect("the look runs");
    assert!(
        again.downloaded.is_empty() && again.waiting == 0,
        "the next look downloads nothing it took before: {again:?}"
    );
}

#[test]
fn a_demo_not_up_yet_is_left_for_the_next_look() {
    let steam = installed(&[played(1, 0, 10)]);
    let pc = Pc::with(steam, Web::default());
    let look = pc.look(&PremierSettings::default()).expect("the look runs");
    assert_eq!(look.waiting, 1, "the match played just now waits");
    assert!(pc.files().is_empty(), "with nothing saved");
}

fn with_keys() -> PremierSettings {
    PremierSettings {
        on: true,
        web_api_key: "ABCDEF0123456789ABCDEF0123456789".to_owned(),
        auth_code: "AAAA-BBBBB-CCCC".to_owned(),
        first_code: FIRST_CODE.to_owned(),
        ..PremierSettings::default()
    }
}

fn id_of(code: &str) -> u64 {
    match_code(code).expect("a known code").match_id
}

/// A PC whose chain runs from the first code through one more to the
/// newest, which is the only one of the three in the last eight.
fn chain_pc(first: u64, next: u64, newest: u64) -> Pc {
    let mut steam = installed(&[played(newest, 1, 10)]);
    steam
        .by_code
        .insert(first, match_list(&[played(first, 9, 10)]));
    steam
        .by_code
        .insert(next, match_list(&[played(next, 8, 10)]));
    let web = Web::default()
        .next_code(FIRST_CODE, Ok(NEXT_CODE))
        .next_code(NEXT_CODE, Ok(NEWEST_CODE))
        .next_code(NEWEST_CODE, Ok("n/a"))
        .demo(first)
        .demo(next)
        .demo(newest);
    Pc::with(steam, web)
}

fn chain_asks(pc: &Pc) -> usize {
    let asked = pc.web.asked.borrow();
    let chain = asked
        .iter()
        .filter(|url| url.starts_with(NEXT_CODE_ADDRESS));
    chain.count()
}

#[test]
fn the_chain_finds_matches_before_the_last_eight_and_goes_on_from_the_newest() {
    let (first, next, newest) = (id_of(FIRST_CODE), id_of(NEXT_CODE), id_of(NEWEST_CODE));
    let pc = chain_pc(first, next, newest);
    let look = pc.look(&with_keys()).expect("the look runs");
    assert_eq!(look.codes_walked, 2, "two codes after the first one");
    let mut all = vec![saved_as(first), saved_as(next), saved_as(newest)];
    all.sort();
    assert_eq!(
        pc.files(),
        all,
        "the first match, the one after and the newest are all downloaded"
    );
    let asked: Vec<u64> = pc
        .steam
        .asked
        .borrow()
        .iter()
        .map(|code| code.match_id)
        .collect();
    assert_eq!(
        asked,
        [first, next],
        "the helper is asked only for matches the last eight do not hold"
    );
    pc.web.asked.borrow_mut().clear();
    pc.look(&with_keys()).expect("the look runs");
    assert_eq!(
        chain_asks(&pc),
        1,
        "the next look asks once, from the newest code"
    );
}

#[test]
fn a_refused_key_is_said_and_the_last_eight_are_still_taken() {
    let steam = installed(&[played(5, 1, 10)]);
    let web = Web::default()
        .next_code(FIRST_CODE, Err(Reason::DownloadNotAllowed))
        .demo(5);
    let pc = Pc::with(steam, web);
    let look = pc.look(&with_keys()).expect("the look runs");
    assert_eq!(
        look.problem,
        Some(Problem::SteamKeyRefused),
        "a 403 names the key"
    );
    assert_eq!(look.downloaded, [saved_as(5)], "the recent demo is taken");
}

#[test]
fn a_share_code_that_is_not_the_players_is_said() {
    let steam = installed(&[]);
    let web = Web::default().next_code(FIRST_CODE, Err(Reason::DownloadAskRefused));
    let pc = Pc::with(steam, web);
    let look = pc.look(&with_keys()).expect("the look runs");
    assert_eq!(
        look.problem,
        Some(Problem::ShareCodeRefused),
        "a 412 names the code"
    );
}

#[test]
fn no_look_runs_before_the_helper_is_set_up() {
    let steam = Steam::default();
    let pc = Pc::with(steam, Web::default());
    assert_eq!(
        pc.look(&PremierSettings::default()),
        Err(Problem::PremierHelperMissing),
        "the user is sent to Settings"
    );
}

#[test]
fn setting_up_puts_this_systems_helper_in_place() {
    let steam = Steam::default();
    let web = Web {
        answers: BTreeMap::from([(PREMIER_HELPER_PACKAGE.to_owned(), Ok(Vec::new()))]),
        ..Web::default()
    };
    let drivers = PremierSetupDrivers {
        steam: &steam,
        download: &web,
    };
    set_up_premier(drivers).expect("the package downloads");
    assert_eq!(
        *steam.installed_files.borrow(),
        ["boiler-writter.exe", "steam_api64.dll"],
        "the Windows build alone"
    );
}

#[test]
fn a_downloaded_demo_is_queued_as_one_the_app_found() {
    let index = MemoryIndex::default();
    let jobs = queue_downloaded_demos(&index, vec![saved_as(1)]).expect("the index is written");
    assert_eq!(jobs.len(), 1, "one job");
    assert_eq!(jobs[0].origin, JobOrigin::Found, "it waits while CS2 runs");
    assert_eq!(jobs[0].state, JobState::Queued, "and is queued");
    assert_eq!(
        index.jobs().expect("the index reads"),
        jobs,
        "the index holds it"
    );
}
