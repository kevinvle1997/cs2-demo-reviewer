//! FACEIT's replies are replayed from `tests/faceit`, which says how they
//! were made.

use std::cell::RefCell;

use csmango_engine::{
    ApiRequest, ArchiveFile, ArchiveRequest, DownloadDriver, DriverError, FaceitAsk, FaceitChange,
    FaceitLookEvery, FaceitMatch, FaceitMatchId, FaceitResult, FaceitSettings, GameBuild, ListDays,
    MatchId, MatchRow, PlayerLine, Problem, Reason, Score, SteamId, Team, UnixMillis,
    faceit_matches, faceit_not_imported,
};

const PLAYER: &str = include_str!("faceit/player.json");
const HISTORY: &str = include_str!("faceit/history.json");
const ME: SteamId = SteamId(76_561_198_000_000_001);
const MY_PLAYER_ID: &str = "5ea07280-2399-4c7e-88ab-f2f7db0c449f";
const KEY: &str = "0c4b1e9e-3f2a-4d7b-9a61-6f0e2d8c1b55";

/// Answers as FACEIT did, by the address asked, and keeps what was asked.
struct Faceit {
    player: Result<String, Reason>,
    history: Result<String, Reason>,
    asked: RefCell<Vec<(String, String)>>,
}

impl Faceit {
    fn as_recorded() -> Self {
        Self {
            player: Ok(PLAYER.to_owned()),
            history: Ok(HISTORY.to_owned()),
            asked: RefCell::new(Vec::new()),
        }
    }

    fn player_answers(reason: Reason) -> Self {
        Self {
            player: Err(reason),
            ..Self::as_recorded()
        }
    }
}

impl DownloadDriver for Faceit {
    fn archive(&self, _request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        unreachable!("a FACEIT look downloads no archive")
    }

    fn file(&self, _request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        unreachable!("a FACEIT look downloads no file")
    }

    fn plain_http_file(&self, _request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        unreachable!("a FACEIT look downloads no file")
    }

    fn api_text(&self, request: ApiRequest<'_>) -> Result<String, DriverError> {
        self.asked
            .borrow_mut()
            .push((request.url.to_owned(), request.bearer.to_owned()));
        let answer = if request.url.contains("/history") {
            &self.history
        } else {
            &self.player
        };
        answer.clone().map_err(|reason| DriverError { reason })
    }
}

fn ask() -> FaceitAsk<'static> {
    FaceitAsk {
        api_key: KEY,
        me: ME,
    }
}

fn steam_ids(first: u64, count: u64) -> Vec<SteamId> {
    (first..first + count)
        .map(|last| SteamId(76_561_198_000_000_000 + last))
        .collect()
}

fn faceit(id: &str, started: u64, players: Vec<SteamId>) -> FaceitMatch {
    FaceitMatch {
        match_id: FaceitMatchId(id.to_owned()),
        started: UnixMillis(started),
        finished: UnixMillis(started + 1),
        competition: "5v5 RANKED".to_owned(),
        result: FaceitResult::Won,
        opponents: "team_rival".to_owned(),
        players,
    }
}

fn stored(id: u8, added: u64, players: &[SteamId]) -> MatchRow {
    let line = |steam_id: &SteamId| PlayerLine {
        steam_id: *steam_id,
        team: Team::A,
        kills: 0,
        deaths: 0,
        damage: 0,
        rounds: 24,
        flags: 0,
    };
    MatchRow {
        match_id: MatchId([id; 32]),
        map: "de_mirage".to_owned(),
        game_build: GameBuild(1),
        rounds: 24,
        score: Score::default(),
        players: u8::try_from(players.len()).expect("a match has few players"),
        kills: 0,
        lines: players.iter().map(line).collect(),
        manifest_digest: "m".to_owned(),
        analysis: "a".to_owned(),
        added: UnixMillis(added),
        played: None,
        file_name: None,
    }
}

#[test]
fn the_finished_matches_are_listed_newest_first_with_who_won() {
    let matches = faceit_matches(ask(), &Faceit::as_recorded()).expect("FACEIT answered");
    let ids: Vec<&str> = matches
        .iter()
        .map(|faceit| faceit.match_id.0.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "1-2b1f0e2c-7a4d-4c63-9d3e-0f5a6b7c8d02",
            "1-2b1f0e2c-7a4d-4c63-9d3e-0f5a6b7c8d01",
            "1-2b1f0e2c-7a4d-4c63-9d3e-0f5a6b7c8d04",
        ],
        "the cancelled match is left out, and the newest comes first"
    );
    let results: Vec<FaceitResult> = matches.iter().map(|faceit| faceit.result).collect();
    assert_eq!(
        results,
        [FaceitResult::Won, FaceitResult::Lost, FaceitResult::Won],
        "a match is won when the winner is the user's own faction, on either side"
    );
    let newest = &matches[0];
    assert_eq!(
        newest.opponents, "team_rival",
        "the other team is named, not the user's"
    );
    assert_eq!(newest.players.len(), 10, "every player's Steam ID is kept");
    assert_eq!(
        newest.finished,
        UnixMillis(1_766_792_700_000),
        "FACEIT's seconds become milliseconds"
    );
    assert_eq!(
        newest.room_url(),
        "https://www.faceit.com/en/cs2/room/1-2b1f0e2c-7a4d-4c63-9d3e-0f5a6b7c8d02",
        "Get demo opens the match room"
    );
    assert_eq!(
        matches[2].competition, "Hub Scrims",
        "the queue or event is named as FACEIT names it"
    );
}

#[test]
fn the_player_is_found_by_steam_account_and_the_key_goes_with_every_ask() {
    let faceit = Faceit::as_recorded();
    faceit_matches(ask(), &faceit).expect("FACEIT answered");
    let asked = faceit.asked.borrow();
    let urls: Vec<&str> = asked.iter().map(|(url, _)| url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://open.faceit.com/data/v4/players?game=cs2&game_player_id=76561198000000001"
                .to_owned(),
            format!(
                "https://open.faceit.com/data/v4/players/{MY_PLAYER_ID}/history?game=cs2&limit=100"
            ),
        ],
        "the Steam account finds the player, and the player's id their matches"
    );
    assert!(
        asked.iter().all(|(_, key)| key == KEY),
        "the user's key goes with both asks"
    );
}

#[test]
fn each_refusal_says_what_the_user_can_do_about_it() {
    let cases = [
        (Reason::DownloadNotAllowed, Problem::FaceitKeyRefused),
        (Reason::DownloadGone, Problem::FaceitPlayerNotFound),
        (
            Reason::DownloadFailed("the server answered 429".to_owned()),
            Problem::FaceitNotReached,
        ),
    ];
    for (reason, problem) in cases {
        let said = format!("{reason:?}");
        let failed =
            faceit_matches(ask(), &Faceit::player_answers(reason)).expect_err("the look fails");
        assert_eq!(failed.problem, problem, "{said} is said as {problem:?}");
    }
}

#[test]
fn an_answer_that_is_not_faceit_s_is_said_as_unread() {
    let faceit = Faceit {
        history: Ok("<html>Just a moment...</html>".to_owned()),
        ..Faceit::as_recorded()
    };
    let failed = faceit_matches(ask(), &faceit).expect_err("the look fails");
    assert_eq!(
        failed.problem,
        Problem::FaceitAnswerUnread,
        "a page that is not the API's answer is not read as no matches"
    );
}

#[test]
fn a_key_that_could_not_be_one_is_refused_without_asking_faceit() {
    let faceit = Faceit::as_recorded();
    let ask = FaceitAsk {
        api_key: "key\r\nX-Other: header",
        me: ME,
    };
    let failed = faceit_matches(ask, &faceit).expect_err("the key is refused");
    assert_eq!(
        failed.problem,
        Problem::FaceitKeyRefused,
        "the key is refused"
    );
    assert!(
        faceit.asked.borrow().is_empty(),
        "nothing goes to FACEIT with it"
    );
}

#[test]
fn a_match_is_imported_once_a_stored_demo_holds_most_of_its_players() {
    let players = steam_ids(1, 10);
    let matches = [faceit("1-new", 1_000, players.clone())];
    let nine_of_ten = stored(1, 2_000, &players[1..]);
    assert!(
        faceit_not_imported(&matches, &[nine_of_ten]).is_empty(),
        "a demo missing one player who left is still that match"
    );
    let seven_of_ten = stored(1, 2_000, &[&players[3..], &steam_ids(50, 3)].concat());
    assert_eq!(
        faceit_not_imported(&matches, &[seven_of_ten]).len(),
        1,
        "a match with seven of the same players is another match"
    );
}

#[test]
fn a_demo_stored_before_a_match_started_is_not_that_match() {
    let players = steam_ids(1, 10);
    let matches = [faceit("1-rematch", 5_000, players.clone())];
    let earlier = stored(1, 4_000, &players);
    assert_eq!(
        faceit_not_imported(&matches, &[earlier]).len(),
        1,
        "the same ten players met again after the first demo was stored"
    );
}

#[test]
fn one_stored_demo_stands_for_one_faceit_match() {
    let players = steam_ids(1, 10);
    let matches = [
        faceit("1-second", 3_000, players.clone()),
        faceit("1-first", 1_000, players.clone()),
    ];
    let new = faceit_not_imported(&matches, &[stored(1, 9_000, &players)]);
    let ids: Vec<&str> = new
        .iter()
        .map(|faceit| faceit.match_id.0.as_str())
        .collect();
    assert_eq!(
        ids,
        ["1-first"],
        "of two matches with the same players and one demo, the newer is taken as imported"
    );
}

#[test]
fn a_faceit_key_that_is_not_shaped_like_one_is_said() {
    let mut settings = FaceitSettings::default();
    assert!(!settings.key_unreadable(), "no key is not a wrong key");
    settings.set_key(KEY);
    assert!(!settings.key_unreadable(), "a UUID is shaped like a key");
    settings.set_key("0c4b1e9e3f2a4d7b9a616f0e2d8c1b55");
    assert!(
        settings.key_unreadable(),
        "a key without its dashes is said"
    );
    settings.set_key("zc4b1e9e-3f2a-4d7b-9a61-6f0e2d8c1b55");
    assert!(settings.key_unreadable(), "a letter past F is said");
}

#[test]
fn a_match_is_listed_while_it_is_within_the_days_asked_for() {
    let day = 24 * 60 * 60 * 1000;
    let now = UnixMillis(100 * day);
    let ago = |days: u64| UnixMillis(now.0 - days * day);
    assert!(
        ListDays::Week.lists(ago(6), now),
        "six days ago is this week"
    );
    assert!(!ListDays::Week.lists(ago(8), now), "eight days ago is not");
    assert!(
        ListDays::Month.lists(ago(29), now),
        "a month reaches 29 days"
    );
    let mut settings = FaceitSettings::default();
    settings.change(FaceitChange::ListDays(ListDays::TwoWeeks));
    settings.change(FaceitChange::LookEvery(FaceitLookEvery::WhenAsked));
    assert_eq!(settings.list_days, ListDays::TwoWeeks, "the days are kept");
    assert_eq!(
        settings.look_every.interval(),
        None,
        "only asked looks come when the user asks"
    );
}

#[test]
fn the_stored_demo_with_the_most_of_a_match_s_players_stands_for_it() {
    let players = steam_ids(1, 10);
    let matches = [
        faceit("1-first", 1_000, players.clone()),
        faceit("1-second", 3_000, players.clone()),
    ];
    let all_ten = stored(1, 9_000, &players);
    let nine_before_the_second = stored(2, 2_000, &players[1..]);
    let new = faceit_not_imported(&matches, &[all_ten, nine_before_the_second]);
    let ids: Vec<&str> = new
        .iter()
        .map(|faceit| faceit.match_id.0.as_str())
        .collect();
    assert_eq!(
        ids,
        ["1-second"],
        "the first match takes the demo with all ten, and the other was stored before the second began"
    );
}

/// The match-up runs on the store thread each time the list of matches
/// changes, as after every import. The worst case: 5,000 stored matches,
/// each added after every FACEIT match started (a library imported whole
/// at install), none of them one of those, and the user in every one.
const MATCH_UP_BUDGET: std::time::Duration = std::time::Duration::from_millis(50);
/// The best of several: one slow run on a busy PC is the PC, not the code.
const MATCH_UP_RUNS: usize = 5;

#[test]
#[ignore = "a timing check over 5,000 stored matches: held to its budget only in release"]
fn a_hundred_faceit_matches_are_matched_up_with_five_thousand_stored_inside_the_budget() {
    let faceit: Vec<FaceitMatch> = (0..100_u64)
        .map(|at| FaceitMatch {
            players: std::iter::once(ME)
                .chain((0..9).map(|player| SteamId(1_000_000 + at * 10 + player)))
                .collect(),
            ..faceit(&format!("1-{at}"), at, Vec::new())
        })
        .collect();
    let rows: Vec<MatchRow> = (0..5_000_u64)
        .map(|at| {
            let players: Vec<SteamId> = std::iter::once(ME)
                .chain((0..9).map(|player| SteamId(9_000_000 + at * 10 + player)))
                .collect();
            stored(u8::try_from(at % 250).expect("small"), 1_000, &players)
        })
        .collect();
    let mut fastest = std::time::Duration::MAX;
    for _ in 0..MATCH_UP_RUNS {
        let started = std::time::Instant::now();
        let new = faceit_not_imported(&faceit, &rows);
        fastest = fastest.min(started.elapsed());
        assert_eq!(new.len(), 100, "no stored match is a FACEIT one");
    }
    if cfg!(debug_assertions) {
        return;
    }
    assert!(
        fastest < MATCH_UP_BUDGET,
        "matched up in {fastest:?} at best"
    );
}
