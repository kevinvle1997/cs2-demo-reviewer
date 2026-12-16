// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    DriverError, FindingFilter, Flag, Language, OpenMatch, PlayerSlot, Problem, Reason, Settings,
    SettingsDriver, SteamId, open_match, words_in,
};
use csmango_feature_review::{
    ReviewQueue, SetMeController, Step, evidence_sentences, flag_after, kept_settings,
    player_after, queue_line,
};

/// The hand-written demo, stored and opened: its one finding is the CT in
/// slot 2 dying untraded beside a teammate in round 1.
fn opened() -> OpenMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    open_match(match_id(&store), drivers_of(&store), &mut Vec::new()).expect("the match is stored")
}

fn i_am(steam_id: u64) -> Settings {
    Settings {
        my_steam_id: Some(SteamId(steam_id)),
    }
}

#[test]
fn the_queue_opens_on_my_own_flags_when_i_played_and_on_everyones_when_i_did_not() {
    let open = opened();
    let mine = ReviewQueue::new(&open, &i_am(3));
    assert_eq!(
        (mine.filter().player, mine.order()),
        (Some(PlayerSlot(2)), &[0][..]),
        "Steam ID 3 is slot 2, whose flag is shown"
    );
    let someone_elses = ReviewQueue::new(&open, &i_am(1));
    assert!(
        someone_elses.order().is_empty(),
        "the player in slot 0 has no flag in this match"
    );
    let a_stranger = ReviewQueue::new(&open, &i_am(99));
    assert_eq!(
        (a_stranger.filter().player, a_stranger.order().len()),
        (None, 1),
        "someone who did not play sees every player's flags"
    );
    let first_run = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(
        first_run.filter(),
        FindingFilter::default(),
        "and so does a first run"
    );
}

#[test]
fn stepping_selects_the_first_flag_then_stops_at_the_ends_and_a_filter_keeps_what_it_shows() {
    let open = opened();
    let mut queue = ReviewQueue::new(&open, &Settings::default());
    assert_eq!(queue.selected(), None, "nothing is selected at first");
    assert_eq!(
        queue.step(Step::Next),
        Some(0),
        "the first step selects the top"
    );
    assert_eq!(
        queue.step(Step::Next),
        Some(0),
        "the last flag stays selected"
    );
    assert_eq!(queue.step(Step::Previous), Some(0), "and so does the first");
    let team_flashes_only = FindingFilter {
        player: None,
        flag: Some(Flag::TeamFlash),
    };
    queue.set_filter(team_flashes_only, &open);
    assert_eq!(
        (queue.order().len(), queue.selected()),
        (0, None),
        "a flag the filter hides is no longer selected"
    );
    assert_eq!(queue.step(Step::Next), None, "an empty queue has no step");
    queue.select(0);
    assert_eq!(queue.selected(), None, "a hidden flag cannot be selected");
}

#[test]
fn a_queue_line_and_its_evidence_are_sentences_with_nothing_left_to_fill() {
    let open = opened();
    let words = words_in(Language::English);
    let finding = open.findings.first().expect("the demo has a finding");
    let line = queue_line(finding, &open, &words);
    assert_eq!(
        (line.title.as_str(), line.who.as_str(), line.when.as_str()),
        ("Died untraded, teammate close", "player 3", "Round 1, 0:00"),
        "what, who and when"
    );
    let sentences = evidence_sentences(finding, &open, &words);
    assert_eq!(
        sentences.len(),
        5,
        "why it matters, then four pieces of evidence"
    );
    assert!(
        sentences.contains(&"Killed by player 2.".to_owned())
            && sentences.contains(
                &"The nearest teammate was 1 units away. Past 750 units counts as isolated."
                    .to_owned()
            ),
        "names and numbers are filled in: {sentences:?}"
    );
    assert!(
        sentences.iter().all(|sentence| !sentence.contains('{')),
        "no placeholder is left: {sentences:?}"
    );
}

/// A settings file kept in memory, or one that cannot be written.
#[derive(Default)]
struct KeptSettings {
    text: RefCell<Option<String>>,
    read_only: bool,
}

impl SettingsDriver for KeptSettings {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.text.borrow().clone())
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        if self.read_only {
            return Err(DriverError {
                reason: Reason::SettingsFailed("the disk is read-only".to_owned()),
            });
        }
        *self.text.borrow_mut() = Some(settings.to_owned());
        Ok(())
    }
}

#[test]
fn saying_who_i_am_is_kept_for_the_next_run_and_can_be_taken_back() {
    let kept = KeptSettings::default();
    let controller = SetMeController { settings: &kept };
    let reply = controller
        .set(Some(SteamId(3)))
        .expect("the settings are kept");
    assert_eq!(reply.value, i_am(3), "the reply holds the new settings");
    assert_eq!(kept_settings(&kept), Ok(i_am(3)), "the next run reads them");
    controller.set(None).expect("the settings are kept");
    assert_eq!(
        kept_settings(&kept),
        Ok(Settings::default()),
        "being nobody is kept too"
    );
}

#[test]
fn settings_that_cannot_be_written_are_a_problem_the_user_is_told() {
    let kept = KeptSettings {
        read_only: true,
        ..KeptSettings::default()
    };
    let controller = SetMeController { settings: &kept };
    assert_eq!(
        controller.set(Some(SteamId(3))).map(|reply| reply.value),
        Err(Problem::SettingsNotKept),
        "the write failed"
    );
}

#[test]
fn the_filters_step_through_every_player_and_every_flag_and_back_to_all() {
    let open = opened();
    let mut player = None;
    let mut players_seen = Vec::new();
    loop {
        player = player_after(player, &open);
        match player {
            Some(slot) => players_seen.push(slot.0),
            None => break,
        }
    }
    assert_eq!(
        players_seen,
        [0, 1, 2, 3],
        "each player once, then everyone"
    );
    let mut flag = None;
    let mut flags_seen = 0;
    loop {
        flag = flag_after(flag);
        if flag.is_none() {
            break;
        }
        flags_seen += 1;
    }
    assert_eq!(flags_seen, 7, "each flag once, then every flag");
}
