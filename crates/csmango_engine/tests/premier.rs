#[path = "premier/gc_list.rs"]
mod gc_list;

use csmango_engine::{
    ArchiveFile, ChainWalk, GcMatch, History, HistoryKeys, LookEvery, MatchCode, MatchTurn,
    PREMIER_LOOK_AFTER_GAME, PREMIER_LOOK_SOON, PremierChange, PremierRecord, PremierSettings,
    Settled, SteamId, gc_matches, match_code, match_turn, next_code_address, next_code_in,
    next_premier_look, premier_helper_files, premier_look_after_game, share_code_text,
    turn_after_no_file, valve_demo,
};
use gc_list::{GcListed, match_list};

const DAY_S: u64 = 24 * 60 * 60;
const NOW_S: u64 = 1_800_000_000;
const ADDRESS: &str = "http://replay183.valve.net/730/003748301926532481233_1906302874.dem.bz2";

/// The codes and numbers CS Demo Manager's share-code library is tested
/// against.
const KNOWN_CODES: [(&str, u64, u64, u32); 6] = [
    (
        "CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA",
        3_400_360_672_356_205_056,
        3_400_367_402_569_957_763,
        9725,
    ),
    (
        "CSGO-GADqf-jjyJ8-cSP2r-smZRo-TO2xK",
        3_230_642_215_713_767_580,
        3_230_647_599_455_273_103,
        55788,
    ),
    (
        "CSGO-bPQEz-PrYTq-u5w8E-ZbUy7-ZeQ3A",
        3_325_408_798_641_750_542,
        3_325_410_334_092_558_852,
        240,
    ),
    (
        "CSGO-wBrm6-7fkM6-AzBC5-u6GmR-iHLHA",
        3_302_232_779_302_895_618,
        3_302_241_568_953_467_250,
        3085,
    ),
    (
        "CSGO-TKDTJ-YrAXs-sDNfL-HOuKO-i84VH",
        3_402_250_361_329_680_757,
        3_402_250_801_563_828_781,
        61630,
    ),
    (
        "CSGO-p4X9o-3Mfut-tpe5y-J8K6f-mj5ZJ",
        3_402_249_502_336_221_574,
        3_402_252_092_201_501_292,
        14119,
    ),
];

#[test]
fn a_share_code_reads_as_the_match_outcome_and_token_it_names() {
    for (code, match_id, outcome_id, token) in KNOWN_CODES {
        assert_eq!(
            match_code(code),
            Some(MatchCode {
                match_id,
                outcome_id,
                token
            }),
            "{code} names its match"
        );
    }
}

#[test]
fn text_that_is_not_a_share_code_reads_as_none() {
    for text in [
        "",
        "CSGO-12345-12345-12345-12345-1234",
        "whateverCSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA",
        "CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAAx",
        "CSGO-11111-22222-33333-44444-55555",
        "CSGO-zzzzz-zzzzz-zzzzz-zzzzz-zzzzz",
    ] {
        assert_eq!(match_code(text), None, "{text:?} is no share code");
    }
}

#[test]
fn a_share_code_typed_without_dashes_or_with_spaces_is_written_the_one_way() {
    assert_eq!(
        share_code_text("  CSGOL9spZihuovcyhtEkxbqaFkBAA "),
        Some("CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA".to_owned()),
        "dashes are put back and spaces taken off"
    );
}

fn five_a_side(match_id: u64, played_s: u64) -> GcListed {
    GcListed {
        match_id,
        played_s,
        reservation_id: 1_906_302_874,
        address: Some(ADDRESS.to_owned()),
        players: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        packed: true,
    }
}

#[test]
fn the_match_list_names_each_match_its_time_players_and_demo_address() {
    let wingman = GcListed {
        players: vec![1, 2, 3, 4, 0, 0, 0, 0, 0, 0],
        packed: false,
        address: None,
        ..five_a_side(2, NOW_S - DAY_S)
    };
    let list = match_list(&[five_a_side(1, NOW_S), wingman]);
    let matches = gc_matches(&list).expect("a list as the game coordinator writes it reads");
    assert_eq!(
        matches,
        vec![
            GcMatch {
                match_id: 1,
                played_s: NOW_S,
                reservation_id: 1_906_302_874,
                demo_address: Some(ADDRESS.to_owned()),
                players: 10,
            },
            GcMatch {
                match_id: 2,
                played_s: NOW_S - DAY_S,
                reservation_id: 1_906_302_874,
                demo_address: None,
                players: 4,
            },
        ],
        "both matches read, account ids packed or not, empty seats left out"
    );
}

#[test]
fn a_list_cut_short_does_not_read() {
    let list = match_list(&[five_a_side(1, NOW_S)]);
    assert!(
        gc_matches(&list[..list.len() - 3]).is_err(),
        "a message cut mid-field is refused, not read as fewer matches"
    );
    assert_eq!(
        gc_matches(&[]),
        Ok(Vec::new()),
        "an empty list has no match"
    );
}

#[test]
fn only_valve_replay_servers_are_downloaded_from() {
    let demo = valve_demo(ADDRESS).expect("a replay server's address is taken");
    assert_eq!(
        demo.file_name, "match730_003748301926532481233_1906302874_183.dem.bz2",
        "the demo is saved under CS2's own name for it"
    );
    for refused in [
        "http://replay183.valve.net.example.com/730/1_2.dem.bz2",
        "http://example.com/730/1_2.dem.bz2",
        "http://replay183.valve.net/730/../1_2.dem.bz2",
        "http://replay183.valve.net/570/1_2.dem.bz2",
        "http://replayx.valve.net/730/1_2.dem.bz2",
        "file:///replay183.valve.net/730/1_2.dem.bz2",
    ] {
        assert_eq!(valve_demo(refused), None, "{refused} is not asked");
    }
}

fn listed(players: usize, played_s: u64, address: Option<&str>) -> GcMatch {
    GcMatch {
        match_id: 1,
        played_s,
        reservation_id: 2,
        demo_address: address.map(str::to_owned),
        players,
    }
}

#[test]
fn a_new_five_a_side_match_is_downloaded() {
    assert!(
        matches!(
            match_turn(&listed(10, NOW_S - DAY_S, Some(ADDRESS)), NOW_S),
            MatchTurn::Download(_)
        ),
        "yesterday's Premier match is downloaded"
    );
}

#[test]
fn wingman_and_matches_past_valves_month_are_settled_without_a_download() {
    assert_eq!(
        match_turn(&listed(4, NOW_S, Some(ADDRESS)), NOW_S),
        MatchTurn::Settle(Settled::Wingman),
        "Wingman is passed over"
    );
    assert_eq!(
        match_turn(&listed(10, NOW_S - 31 * DAY_S, Some(ADDRESS)), NOW_S),
        MatchTurn::Settle(Settled::NoDemo),
        "a demo older than a month is gone"
    );
}

#[test]
fn a_recent_match_with_no_demo_yet_is_asked_about_again() {
    assert_eq!(
        match_turn(&listed(10, NOW_S - 600, None), NOW_S),
        MatchTurn::Later,
        "ten minutes after the match its demo may not be up"
    );
    assert_eq!(
        match_turn(&listed(10, NOW_S - 3 * DAY_S, None), NOW_S),
        MatchTurn::Settle(Settled::NoDemo),
        "three days on, there is none"
    );
    assert_eq!(
        turn_after_no_file(&listed(10, NOW_S - 600, Some(ADDRESS)), NOW_S),
        MatchTurn::Later,
        "an address that has no file yet is tried again"
    );
}

#[test]
fn the_next_code_is_read_from_steams_answer_and_n_a_means_none_newer() {
    let answer = br#"{"result":{"nextcode":"CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA"}}"#;
    assert_eq!(
        next_code_in(answer),
        Ok(Some("CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA".to_owned())),
        "a newer match's code"
    );
    assert_eq!(
        next_code_in(br#"{"result":{"nextcode":"n/a"}}"#),
        Ok(None),
        "no newer match"
    );
    assert!(next_code_in(b"<html>").is_err(), "a page is no answer");
}

fn keys(first_code: &str) -> HistoryKeys {
    HistoryKeys {
        web_api_key: "ABCDEF0123456789ABCDEF0123456789".to_owned(),
        auth_code: "AAAA-BBBBB-CCCC".to_owned(),
        first_code: first_code.to_owned(),
    }
}

#[test]
fn nothing_typed_can_change_the_address_of_the_web_api_call() {
    let tricked = HistoryKeys {
        web_api_key: "key&steamid=1#".to_owned(),
        ..keys(KNOWN_CODES[0].0)
    };
    let address = next_code_address(&tricked, SteamId(76_561_198_000_000_000), KNOWN_CODES[0].0);
    assert_eq!(
        address,
        "https://api.steampowered.com/ICSGOPlayers_730/GetNextMatchSharingCode/v1\
         ?key=keysteamid1&steamid=76561198000000000&steamidkey=AAAA-BBBBB-CCCC\
         &knowncode=CSGO-L9spZ-ihuov-cyhtE-kxbqa-FkBAA",
        "only letters, digits and dashes are passed on"
    );
}

#[test]
fn the_chain_starts_at_the_first_code_and_goes_on_from_the_newest_walked() {
    let first = KNOWN_CODES[0].0;
    let mut record = PremierRecord::default();
    let start = record.chain_start(&keys(first));
    assert_eq!(start.code, first, "the first look starts at the code given");
    assert!(start.first_too, "and asks for that match too");
    let walked = vec![KNOWN_CODES[1].0.to_owned(), KNOWN_CODES[2].0.to_owned()];
    record.walk(&keys(first), &ChainWalk { start, walked });
    let next = record.chain_start(&keys(first));
    assert_eq!(
        next.code, KNOWN_CODES[2].0,
        "the next goes on from the newest"
    );
    assert!(!next.first_too, "and asks for no match twice");
    assert_eq!(
        record.waiting_codes(),
        &[first, KNOWN_CODES[1].0, KNOWN_CODES[2].0],
        "each code walked waits for its match"
    );
    let again = record.chain_start(&keys(KNOWN_CODES[3].0));
    assert_eq!(
        again.code, KNOWN_CODES[3].0,
        "another first code starts the chain again from it"
    );
}

#[test]
fn a_settled_match_lets_go_of_its_code_and_old_matches_are_forgotten() {
    let first = KNOWN_CODES[0].0;
    let mut record = PremierRecord::default();
    let start = record.chain_start(&keys(first));
    record.walk(
        &keys(first),
        &ChainWalk {
            start,
            walked: vec![KNOWN_CODES[1].0.to_owned()],
        },
    );
    let settled = GcMatch {
        match_id: KNOWN_CODES[0].1,
        ..listed(10, NOW_S - DAY_S, None)
    };
    let long_ago = GcMatch {
        match_id: 99,
        ..listed(10, NOW_S - 100 * DAY_S, None)
    };
    record.settle(&settled, Settled::Downloaded);
    record.settle(&long_ago, Settled::NoDemo);
    record.forget_the_past(NOW_S);
    assert_eq!(
        record.waiting_codes(),
        &[KNOWN_CODES[1].0],
        "the downloaded match's code is let go"
    );
    assert!(record.is_settled(settled.match_id), "yesterday's stays");
    assert!(
        !record.is_settled(long_ago.match_id),
        "one from three months ago is forgotten"
    );
}

#[test]
fn the_history_keys_are_there_once_all_three_are_given() {
    let mut settings = PremierSettings::default();
    settings.change(PremierChange::WebApiKey(" ABCDEF ".to_owned()));
    settings.change(PremierChange::AuthCode("AAAA-BBBBB-CCCC".to_owned()));
    assert_eq!(settings.history_keys(), None, "no share code yet");
    settings.change(PremierChange::FirstCode(
        "CSGOL9spZihuovcyhtEkxbqaFkBAA".to_owned(),
    ));
    assert_eq!(
        settings.first_code, KNOWN_CODES[0].0,
        "a share code is kept as Valve writes it"
    );
    assert_eq!(
        settings.history_keys().map(|keys| keys.web_api_key),
        Some("ABCDEF".to_owned()),
        "all three given, with spaces taken off"
    );
    settings.change(PremierChange::FirstCode("not a code".to_owned()));
    assert!(settings.first_code_unreadable(), "a wrong code is said");
    assert_eq!(settings.history_keys(), None, "and the chain waits");
}

#[test]
fn the_helpers_files_for_this_system_are_taken_from_its_package() {
    let file = |name: &str| ArchiveFile {
        name: name.to_owned(),
        contents: vec![1],
    };
    let package = vec![
        file("package/package.json"),
        file("package/dist/bin/win32-x64/boiler-writter.exe"),
        file("package/dist/bin/win32-x64/steam_api64.dll"),
        file("package/dist/bin/linux-x64/boiler-writter"),
    ];
    let names: Vec<String> = premier_helper_files(package, "win32-x64")
        .into_iter()
        .map(|file| file.name)
        .collect();
    assert_eq!(
        names,
        ["boiler-writter.exe", "steam_api64.dll"],
        "the Windows build alone, out of its folder"
    );
}

#[test]
fn a_look_comes_soon_while_a_demo_is_awaited_and_after_cs2_closes() {
    let at = 1_000_000;
    let ms = |time: std::time::Duration| u64::try_from(time.as_millis()).expect("small");
    let every = ms(LookEvery::ThreeHours.interval().expect("a clock"));
    assert_eq!(
        next_premier_look(at, false, LookEvery::ThreeHours),
        at + every,
        "every three hours by default"
    );
    assert_eq!(
        next_premier_look(at, true, LookEvery::ThreeHours),
        at + ms(PREMIER_LOOK_SOON),
        "a demo on its way is looked for soon"
    );
    assert_eq!(
        next_premier_look(at, false, LookEvery::WhenGameCloses),
        u64::MAX,
        "only CS2 closing brings a look"
    );
    assert_eq!(
        premier_look_after_game(at, u64::MAX),
        at + ms(PREMIER_LOOK_AFTER_GAME),
        "which it still does"
    );
    let due = at + every;
    assert_eq!(
        premier_look_after_game(at, due),
        at + ms(PREMIER_LOOK_AFTER_GAME),
        "a match just played is looked for soon"
    );
    assert_eq!(
        premier_look_after_game(at, at),
        at,
        "a look due sooner stays as soon"
    );
}

#[test]
fn a_key_or_code_that_is_not_shaped_like_one_is_said_before_steam_is_asked() {
    let mut settings = PremierSettings::default();
    assert!(
        !settings.web_api_key_unreadable() && !settings.auth_code_unreadable(),
        "empty boxes are not wrong, only not filled in"
    );
    settings.change(PremierChange::WebApiKey(
        "0123456789ABCDEF0123456789abcdef".to_owned(),
    ));
    settings.change(PremierChange::AuthCode("AB12-CD34E-FG56".to_owned()));
    assert!(
        !settings.web_api_key_unreadable(),
        "32 hex digits are a key"
    );
    assert!(
        !settings.auth_code_unreadable(),
        "4-5-4 letters and digits are a code"
    );
    settings.change(PremierChange::WebApiKey("my steam password".to_owned()));
    settings.change(PremierChange::AuthCode("AB12-CD34-FG56".to_owned()));
    assert!(settings.web_api_key_unreadable(), "words are not a key");
    assert!(
        settings.auth_code_unreadable(),
        "a group too short is not a code"
    );
}

#[test]
fn only_the_last_eight_leave_the_keys_unused() {
    let mut settings = PremierSettings::default();
    settings.change(PremierChange::WebApiKey(
        "0123456789abcdef0123456789abcdef".to_owned(),
    ));
    settings.change(PremierChange::AuthCode("AAAA-BBBBB-CCCC".to_owned()));
    settings.change(PremierChange::FirstCode(
        "CSGOL9spZihuovcyhtEkxbqaFkBAA".to_owned(),
    ));
    assert!(
        settings.history_keys().is_some(),
        "everything walks the chain"
    );
    settings.change(PremierChange::History(History::LastEight));
    assert_eq!(settings.history_keys(), None, "the last 8 need no chain");
}
