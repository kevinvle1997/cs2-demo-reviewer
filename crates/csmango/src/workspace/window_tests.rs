//! The app's own window, opened with no screen on a store that is a
//! double. A test presses keys and clicks in it, says what the store would
//! say, and reads what the window asked for.

use csmango_engine::{
    ClipChange, ClipLength, Flag, FlagMark, Focus, FocusPlan, FocusProgress, FocusSuggestion,
    GameBuild, Habit, Habits, Judgment, Judgments, Language, MatchAsk, MatchId, MatchRow, Moment,
    NoteChange, Notes, OpenMatch, PlayerLine, Score, Settings, SettingsChange, Side, SteamId, Team,
    ThemeChoice, Tick, UNTUNED, UnixMillis, Verdict, WatchChange, focus_progress, recurring_habits,
    suggest_focus, words_in,
};
use csmango_feature_replay::OpenMatchController;
use csmango_feature_review::{judge, judge_request};
use gpui_kit::base::Root;
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    App, AppContext as _, Entity, MouseButton, Role, TestAppContext, Window, WindowHandle, px, size,
};

use super::{SCREENS, Screen, SettingsPart, Workspace};
use crate::Launch;
use crate::engine_doubles::store::{MemoryStore, drivers_of, import, match_id};
use crate::machine_reading::MachineReading;
use crate::store_thread::{
    ActivityShown, OpenedMatch, RetunedFindings, StoreDouble, StoreEvent, StoreRequest, UserData,
    store_double,
};

struct Opened {
    window: WindowHandle<Root>,
    workspace: Entity<Workspace>,
    store: StoreDouble,
}

impl Opened {
    /// Says what the store would, and lets the window hear it.
    fn tell(&self, event: StoreEvent, cx: &mut TestAppContext) {
        let heard = self.store.tell.unbounded_send(event);
        assert!(heard.is_ok(), "the window listens to its store");
        cx.run_until_parked();
    }

    /// Works in the window, after a frame that shows what changed outside
    /// it. What follows a key through a subscription has arrived when this
    /// returns.
    fn in_window<T>(
        &self,
        cx: &mut TestAppContext,
        work: impl FnOnce(&mut Window, &mut App) -> T,
    ) -> T {
        let done = cx.update_window(self.window.into(), |_, window, cx| {
            window.render_frame(cx);
            work(window, cx)
        });
        cx.run_until_parked();
        done.expect("the window is open")
    }

    /// Draws as the app draws: with no refresh, so a cached view is drawn
    /// again only if it was told. The Kit's `render_frame`, `click` and
    /// `press` refresh first, which draws every cached view anew.
    fn draw(&self, cx: &mut TestAppContext) {
        let drawn = cx.update_window(self.window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
        });
        drawn.expect("the window is open");
    }

    fn screen(&self, cx: &mut TestAppContext) -> Screen {
        cx.update(|cx| self.workspace.read(cx).screen)
    }

    fn press(&self, key: &str, cx: &mut TestAppContext) {
        self.in_window(cx, |window, cx| window.press(key, cx));
    }
}

/// The app's window as `main` opens it, but for the store and the reading
/// of this PC.
fn open_the_window(cx: &mut TestAppContext) -> Opened {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::style::install_themes(cx);
        crate::keys::bind_keys(cx);
    });
    let launch = Launch {
        check_and_quit: false,
        demos: Vec::new(),
        screen_pixels: false,
    };
    let (store, told, double) = store_double();
    let mut made = None;
    let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let workspace = cx.new(|cx| {
            let machine = cx.new(|_| MachineReading::Reading);
            Workspace::with(&launch, machine, || (store, told), window, cx)
        });
        made = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    cx.run_until_parked();
    Opened {
        window,
        workspace: made.expect("the window ran its builder"),
        store: double,
    }
}

/// The hand-written match of the engine's tests, with its one flag as many
/// times over as asked, under an id of its own.
fn a_match(flags: usize, id: u8) -> StoreEvent {
    StoreEvent::Opened(Box::new(an_opened_match(flags, id)))
}

fn an_opened_match(flags: usize, id: u8) -> OpenedMatch {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let controller = OpenMatchController {
        store: drivers_of(&store),
    };
    let ask = MatchAsk {
        match_id: match_id(&store),
        tuning: &UNTUNED,
    };
    let mut opened = controller.open(ask).expect("the match is stored").value;
    let flag = opened.open.findings[0].clone();
    opened.open.findings = vec![flag; flags];
    opened.open.match_id = MatchId([id; 32]);
    OpenedMatch {
        opened,
        radar_png: None,
    }
}

/// The player all the flags of that match are of.
fn the_flagged_player(of: &OpenedMatch) -> Option<SteamId> {
    let open = &of.opened.open;
    let flagged = open.findings.first()?.player;
    let player = open.players.iter().find(|player| player.slot == flagged)?;
    Some(player.steam_id)
}

/// Eight matches, from which on the Matches page has its search box.
fn eight_matches() -> StoreEvent {
    let row = |id: u8| MatchRow {
        match_id: MatchId([id; 32]),
        map: "de_mirage".to_owned(),
        game_build: GameBuild(1),
        rounds: 2,
        score: Score::default(),
        players: 4,
        kills: 2,
        lines: Vec::new(),
        manifest_digest: "a".to_owned(),
        analysis: "a".to_owned(),
        added: UnixMillis(u64::from(id)),
        played: None,
        file_name: None,
    };
    StoreEvent::Matches {
        matches: (10..18).map(row).collect(),
        art: Vec::new(),
    }
}

/// The text boxes a click can reach, top to bottom, then the boxes for a
/// key, which hide what they hold. A box of a long page drawn past the
/// window's edge waits for the page to be scrolled.
fn boxes_in_sight(window: &Window) -> Vec<ElementSnapshot> {
    let bottom = window.viewport_size().height;
    let mut boxes = window.find_all_by_role(Role::TextInput);
    boxes.extend(window.find_all_by_role(Role::PasswordInput));
    boxes
        .into_iter()
        .filter(|text_box| {
            let middle = text_box.bounds().center().y;
            middle > px(0.) && middle < bottom
        })
        .collect()
}

fn text_boxes(window: &mut Window, _: &mut App) -> usize {
    boxes_in_sight(window).len()
}

/// Clicks in the middle of one of the text boxes on screen.
fn click_text_box(which: usize) -> impl FnOnce(&mut Window, &mut App) {
    move |window, cx| {
        let boxes = boxes_in_sight(window);
        let middle = boxes[which].bounds().center();
        window.pointer_down(middle, MouseButton::Left, cx);
        window.pointer_up(middle, MouseButton::Left, cx);
    }
}

fn text_in_box(which: usize) -> impl FnOnce(&mut Window, &mut App) -> Option<String> {
    move |window, _| {
        let boxes = boxes_in_sight(window);
        boxes.get(which)?.value().map(str::to_owned)
    }
}

#[gpui_kit::test]
fn a_digit_is_a_shortcut_until_it_is_typed_into_a_text_box(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    assert!(app.screen(cx) == Screen::Home, "the app opens on Home");
    app.press("ctrl-,", cx);
    assert!(
        app.screen(cx) == Screen::Settings,
        "Ctrl and comma open Settings"
    );
    app.press("8", cx);
    assert!(
        app.screen(cx) == Screen::Activity,
        "8 goes to Activity when nothing is typed into"
    );

    app.press("ctrl-,", cx);
    app.in_window(cx, click_text_box(0));
    app.press("8", cx);
    assert!(
        app.screen(cx) == Screen::Settings,
        "a digit typed into the search box left Settings"
    );
    assert_eq!(
        app.in_window(cx, text_in_box(0)).as_deref(),
        Some("8"),
        "the digit is in the box"
    );
}

/// Types a digit, a letter and Space into each text box of a screen, and
/// returns how many boxes it has.
fn type_into_every_box_of(screen: Screen, app: &Opened, cx: &mut TestAppContext) -> usize {
    let name = screen.row().log_name;
    let go = |app: &Opened, cx: &mut TestAppContext| {
        cx.update(|cx| {
            app.workspace
                .update(cx, |workspace, cx| workspace.show_screen(screen, cx));
        });
    };
    go(app, cx);
    let boxes = app.in_window(cx, text_boxes);
    // Last box first: what is typed into Find a setting, the first box,
    // hides the sections, and the boxes in them, that do not match it.
    for which in (0..boxes).rev() {
        go(app, cx);
        let was = app.in_window(cx, text_in_box(which)).unwrap_or_default();
        app.in_window(cx, click_text_box(which));
        for key in ["8", "r", "space"] {
            app.press(key, cx);
        }
        assert!(
            app.screen(cx) == screen,
            "typing into text box {which} of {name} ran a shortcut that left the screen"
        );
        // A box for a key shows none of what it holds.
        if let Some(typed) = app.in_window(cx, text_in_box(which)) {
            holds_what_was_typed(&was, &typed, &format!("text box {which} of {name}"));
        }
    }
    boxes
}

/// A box that starts empty takes all three keys as text. The only boxes
/// that start with text are the clip lengths, which take the digit and
/// swallow the letter and Space.
fn holds_what_was_typed(was: &str, typed: &str, which: &str) {
    if was.is_empty() {
        assert_eq!(typed, "8r ", "{which} holds what was typed");
        return;
    }
    let digit_only = typed.contains('8') && typed.chars().all(|key| key.is_ascii_digit());
    assert!(
        digit_only && typed.len() == was.len() + 1,
        "{which}, a box for seconds, took the digit and nothing else: {was:?} became {typed:?}"
    );
}

#[gpui_kit::test]
fn typing_into_any_text_box_runs_no_shortcut(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(eight_matches(), cx);
    app.tell(a_match(7, 1), cx);
    app.press("n", cx);
    let _asked_so_far = app.store.asked();
    let boxes: Vec<(&str, usize)> = SCREENS
        .iter()
        .map(|row| (row.log_name, type_into_every_box_of(row.screen, &app, cx)))
        .filter(|(_, boxes)| *boxes > 0)
        .collect();
    // Only the boxes drawn on the first screenful count: on Settings that
    // is Find a setting, with the Library rows now above the key boxes.
    assert_eq!(
        boxes,
        [("matches", 1), ("notes", 1), ("focus", 2), ("settings", 1)],
        "the screens with text boxes, and how many each has"
    );
    assert_eq!(
        verdicts_asked(&app),
        0,
        "an R typed into a text box judged a flag"
    );
}

#[gpui_kit::test]
fn esc_leaves_a_text_box_and_the_screen_keys_work_again(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(a_match(1, 1), cx);
    app.press("6", cx);
    app.in_window(cx, click_text_box(0));
    app.press("7", cx);
    assert!(app.screen(cx) == Screen::Notes, "7 is typed into the note");
    app.press("escape", cx);
    app.press("7", cx);
    assert!(
        app.screen(cx) == Screen::Focus,
        "after Esc left the note box, 7 goes to Focus"
    );
    app.press("6", cx);
    assert_eq!(
        app.in_window(cx, text_in_box(0)).as_deref(),
        Some("7"),
        "only the 7 typed before Esc is in the box"
    );
}

#[gpui_kit::test]
fn j_and_k_step_through_homes_newest_matches_and_enter_opens_the_one_reached(
    cx: &mut TestAppContext,
) {
    let app = open_the_window(cx);
    app.tell(eight_matches(), cx);
    assert!(app.screen(cx) == Screen::Home, "the app opens on Home");
    for key in ["j", "down", "j", "k"] {
        app.press(key, cx);
    }
    let _asked_so_far = app.store.asked();
    app.press("enter", cx);
    let second = cx.update(|cx| {
        let workspace = app.workspace.read(cx);
        let library = workspace.library().expect("the window shows the library");
        library.list.read(cx).matches()[1].match_id
    });
    let opened: Vec<MatchId> = app
        .store
        .asked()
        .into_iter()
        .filter_map(|ask| {
            let StoreRequest::OpenMatch(match_id) = ask else {
                return None;
            };
            Some(match_id)
        })
        .collect();
    assert_eq!(
        opened,
        [second],
        "three rows down and one up, Enter opens the second newest match"
    );
}

#[gpui_kit::test]
fn a_second_match_replaces_the_first_in_the_cached_flag_list(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    // Seven flags: the list shows five and offers the rest.
    app.tell(a_match(7, 1), cx);
    app.draw(cx);
    assert!(
        app.screen(cx) == Screen::Review,
        "an opened match shows its flags"
    );
    assert!(
        offers_more(&app, cx),
        "the first match's list offers the rest of its flags"
    );

    // A match with no flag has nothing more to offer.
    app.tell(a_match(0, 2), cx);
    assert!(
        !offers_more(&app, cx),
        "the Flags list still shows the first match"
    );
}

/// Whether the list of flags, drawn as the app draws it, offers more than
/// it shows. It does from six flags on.
fn offers_more(app: &Opened, cx: &mut TestAppContext) -> bool {
    app.draw(cx);
    let offers = cx.update_window(app.window.into(), |_, window, _| {
        window.try_find("list-all").is_some()
    });
    offers.expect("the window is open")
}

/// The clip plans the window asked for since this was last read: each
/// one's match, and how many flags it was asked with.
fn plans_asked(app: &Opened) -> Vec<(MatchId, usize)> {
    let mut plans = Vec::new();
    for ask in app.store.asked() {
        if let StoreRequest::PlanClips(plan) = ask {
            plans.push((plan.match_id, plan.findings.len()));
        }
    }
    plans
}

#[gpui_kit::test]
fn the_lists_of_a_match_hear_it_open_and_its_flags_change(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    let flagged = an_opened_match(7, 1);
    // Clips are planned for the user, and the flags listed are the
    // user's: the window is told that the flagged player is who it is.
    let settings = Settings {
        my_steam_id: the_flagged_player(&flagged),
        ..Settings::default()
    };
    app.tell(StoreEvent::Settings(Box::new(settings)), cx);
    let opened = flagged.opened.open.match_id;
    app.tell(StoreEvent::Opened(Box::new(flagged)), cx);
    assert_eq!(
        plans_asked(&app),
        [(opened, 7)],
        "the Deaths list asks for the clips of the match that opened"
    );
    assert!(offers_more(&app, cx), "seven flags are more than are shown");

    let retuned = RetunedFindings {
        match_id: opened,
        findings: Vec::new(),
        metrics: Vec::new(),
    };
    app.tell(StoreEvent::RetunedFindings(Box::new(retuned)), cx);
    assert_eq!(
        plans_asked(&app),
        [(opened, 0)],
        "the Deaths list asks again once the flags were made anew"
    );
    assert!(
        !offers_more(&app, cx),
        "the Flags list still shows the flags from before the limits changed"
    );
}

#[gpui_kit::test]
fn a_look_chosen_in_settings_is_asked_of_the_store(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.press("ctrl-,", cx);
    // The cards are further down the page than the window is tall.
    cx.update(|cx| {
        app.workspace.update(cx, |workspace, cx| {
            workspace.settings.go_to(SettingsPart::Appearance);
            cx.notify();
        });
    });
    app.in_window(cx, |_, _| {});
    let night = ("theme-card", ThemeChoice::Night as usize);
    app.in_window(cx, |window, cx| window.click(night, cx));
    let mut themes = Vec::new();
    for ask in app.store.asked() {
        if let StoreRequest::ChangeSettings(SettingsChange::Theme(theme)) = ask {
            themes.push(theme);
        }
    }
    assert_eq!(
        themes,
        [ThemeChoice::Night],
        "a theme that is only shown, and never asked of the store, is gone at the next start"
    );
}

fn is_playing(app: &Opened, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| {
        let library = app.workspace.read(cx).library();
        let replay = library.map(|library| library.replay.read(cx).shared_replay());
        replay.is_some_and(|replay| {
            let replay = replay.borrow();
            replay
                .as_ref()
                .is_some_and(|replay| replay.playback().playing)
        })
    })
}

#[gpui_kit::test]
fn space_and_enter_are_the_replays_after_a_button_was_clicked(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(a_match(7, 1), cx);
    app.press("n", cx);
    assert!(is_playing(&app, cx), "N plays the flag it selects");
    assert!(offers_more(&app, cx), "the flags are shown as a list");

    // One at a time, the list is not drawn. A second press of the button
    // would bring it back.
    app.in_window(cx, |window, cx| window.click("toggle-one-at-a-time", cx));
    assert!(!offers_more(&app, cx), "the click shows one flag at a time");

    app.press("space", cx);
    assert!(!is_playing(&app, cx), "Space pauses, as before the click");
    app.press("enter", cx);
    assert!(is_playing(&app, cx), "Enter plays the selected flag again");
    assert!(
        !offers_more(&app, cx),
        "Space or Enter pressed the button that was clicked last"
    );
}

#[gpui_kit::test]
fn leaving_settings_asks_the_store_to_catch_up(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.press("ctrl-,", cx);
    app.press("8", cx);
    let asked = app.store.asked();
    let count = |wanted: fn(&StoreRequest) -> bool| asked.iter().filter(|ask| wanted(ask)).count();
    assert_eq!(
        count(|ask| matches!(ask, StoreRequest::MeasureClips)),
        1,
        "opening Settings measures the clips anew"
    );
    assert_eq!(
        count(|ask| matches!(ask, StoreRequest::CatchUpNow)),
        1,
        "leaving Settings lets the stored matches catch up"
    );
}

fn verdicts_asked(app: &Opened) -> usize {
    let asked = app.store.asked();
    let verdicts = asked
        .iter()
        .filter(|ask| matches!(ask, StoreRequest::Judge(_)));
    verdicts.count()
}

/// Does what the store would with the verdicts asked since the last look,
/// tells the window, and says what each asked for.
fn judge_as_the_store(
    app: &Opened,
    judgments: &mut Judgments,
    cx: &mut TestAppContext,
) -> Vec<Option<Verdict>> {
    let mut said = Vec::new();
    for ask in app.store.asked() {
        if let StoreRequest::Judge(request) = ask {
            csmango_feature_review::judge(judgments, &request);
            said.push(request.verdict);
        }
    }
    app.tell(StoreEvent::Judgments(judgments.clone()), cx);
    said
}

#[gpui_kit::test]
fn undo_gives_back_the_verdict_a_change_replaced(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(a_match(7, 1), cx);
    let mut judgments = Judgments::default();
    app.press("n", cx);
    app.press("r", cx);
    judge_as_the_store(&app, &mut judgments, cx);
    app.press("w", cx);
    judge_as_the_store(&app, &mut judgments, cx);
    app.press("ctrl-z", cx);
    assert_eq!(
        judge_as_the_store(&app, &mut judgments, cx),
        [Some(Verdict::Right)],
        "undo after My mistake then Not on me goes back to My mistake"
    );
    assert_eq!(judgments.judged.len(), 1, "the flag still holds a verdict");
}

#[gpui_kit::test]
fn a_verdict_cleared_by_its_button_can_be_undone(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(a_match(7, 1), cx);
    let mut judgments = Judgments::default();
    app.press("n", cx);
    app.in_window(cx, |window, cx| window.click("judge-right", cx));
    judge_as_the_store(&app, &mut judgments, cx);
    app.in_window(cx, |window, cx| window.click("judge-right", cx));
    assert_eq!(
        judge_as_the_store(&app, &mut judgments, cx),
        [None],
        "a second click on a lit verdict clears it"
    );
    app.press("ctrl-z", cx);
    assert_eq!(
        judge_as_the_store(&app, &mut judgments, cx),
        [Some(Verdict::Right)],
        "undo gives the cleared verdict back"
    );
}

#[gpui_kit::test]
fn no_app_key_runs_while_a_menu_is_open(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(a_match(7, 1), cx);
    app.press("n", cx);
    app.press("r", cx);
    assert_eq!(verdicts_asked(&app), 1, "N selects a flag and R judges it");

    app.in_window(cx, |window, cx| window.click("filter-player", cx));
    let menus = app.in_window(cx, |window, _| window.find_all_by_role(Role::Menu).len());
    assert_eq!(menus, 1, "the menu of whose flags to show is open");
    app.press("r", cx);
    app.press("8", cx);
    assert_eq!(
        verdicts_asked(&app),
        0,
        "a letter typed over an open menu gave a verdict"
    );
    assert!(
        app.screen(cx) == Screen::Review,
        "a digit typed over an open menu left Review"
    );
}

#[gpui_kit::test]
fn removing_a_note_does_not_play_it(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    let opened = an_opened_match(1, 1);
    let open = &opened.opened.open;
    let noted = Moment {
        match_id: open.match_id,
        round: open.rounds[0].number,
        tick: open.rounds[0].start,
        note: "too wide".to_owned(),
    };
    let notes = Notes {
        moments: vec![noted],
    };
    app.tell(StoreEvent::Opened(Box::new(opened)), cx);
    app.tell(StoreEvent::UserData(UserData::Notes(notes)), cx);
    app.press("6", cx);
    assert!(app.screen(cx) == Screen::Notes, "6 goes to Notes");
    let _asked_so_far = app.store.asked();

    // The button lies on its row, and a click on the row plays the note.
    app.in_window(cx, |window, cx| window.click("remove-note", cx));
    let mut removed = 0;
    for ask in app.store.asked() {
        if let StoreRequest::Note(NoteChange::Remove(_)) = ask {
            removed += 1;
        }
    }
    assert_eq!(removed, 1, "the store is asked to remove the note");
    assert!(
        !is_playing(&app, cx),
        "the click that removed the note went on to its row and played it"
    );
}

fn go_to_settings(part: SettingsPart, app: &Opened, cx: &mut TestAppContext) {
    cx.update(|cx| {
        app.workspace
            .update(cx, |workspace, cx| workspace.show_settings(Some(part), cx));
    });
    app.draw(cx);
}

/// The FACEIT keys asked of the store, in order.
fn faceit_keys_asked(app: &Opened) -> Vec<String> {
    let asked = app.store.asked();
    let keys = asked.iter().filter_map(|ask| {
        let StoreRequest::ChangeSettings(SettingsChange::FaceitKey(key)) = ask else {
            return None;
        };
        Some(key.clone())
    });
    keys.collect()
}

#[gpui_kit::test]
fn a_faceit_key_is_kept_once_typed_and_not_with_every_letter(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    go_to_settings(SettingsPart::Faceit, &app, cx);
    let _asked_so_far = app.store.asked();
    // The key's box is the one that hides what it holds, listed last.
    let key_box = app.in_window(cx, text_boxes) - 1;
    assert_eq!(
        app.in_window(cx, text_in_box(key_box)),
        None,
        "the key's box hides the key"
    );
    app.in_window(cx, click_text_box(key_box));
    for key in ["a", "b", "1", "-", "2"] {
        app.press(key, cx);
    }
    assert!(
        faceit_keys_asked(&app).is_empty(),
        "FACEIT is not asked with a key half typed"
    );
    app.press("enter", cx);
    assert_eq!(
        faceit_keys_asked(&app),
        ["ab1-2"],
        "Enter keeps the key as typed"
    );
    assert!(
        app.screen(cx) == Screen::Settings,
        "the digits typed into the key ran no shortcut"
    );
}

#[gpui_kit::test]
fn edit_puts_a_note_in_the_box_and_enter_writes_it_over(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    let opened = an_opened_match(1, 1);
    let open = &opened.opened.open;
    let noted = Moment {
        match_id: open.match_id,
        round: open.rounds[0].number,
        tick: open.rounds[0].start,
        note: "too wide".to_owned(),
    };
    let notes = Notes {
        moments: vec![noted],
    };
    app.tell(StoreEvent::Opened(Box::new(opened)), cx);
    app.tell(StoreEvent::UserData(UserData::Notes(notes)), cx);
    app.press("6", cx);
    app.in_window(cx, |window, cx| window.click("edit-note", cx));
    assert_eq!(
        app.in_window(cx, text_in_box(0)).as_deref(),
        Some("too wide"),
        "Edit puts the note in the box"
    );
    let _asked_so_far = app.store.asked();
    for key in ["end", "!", "enter"] {
        app.press(key, cx);
    }
    let rewritten: Vec<String> = app
        .store
        .asked()
        .into_iter()
        .filter_map(|ask| {
            let StoreRequest::Note(NoteChange::Rewrite { was, note }) = ask else {
                return None;
            };
            (was.note == "too wide").then_some(note)
        })
        .collect();
    assert_eq!(rewritten, ["too wide!"], "Enter writes the note over");
}

/// The clip lengths asked of the store, in milliseconds, in order.
fn clip_lengths_asked(app: &Opened) -> Vec<(ClipLength, u32)> {
    let asked = app.store.asked();
    let lengths =
        asked.iter().filter_map(|ask| {
            let StoreRequest::ChangeSettings(SettingsChange::Clips(ClipChange::Length(
                length,
                millis,
            ))) = ask
            else {
                return None;
            };
            Some((*length, *millis))
        });
    lengths.collect()
}

#[gpui_kit::test]
fn one_escape_closes_the_palette_even_with_something_typed(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    let boxes_before = app.in_window(cx, text_boxes);
    app.press("ctrl-k", cx);
    assert_eq!(
        app.in_window(cx, text_boxes),
        boxes_before + 1,
        "the palette opens with its search box"
    );
    for key in ["1", "3", "escape"] {
        app.press(key, cx);
    }
    app.draw(cx);
    assert_eq!(
        app.in_window(cx, text_boxes),
        boxes_before,
        "one Escape closes the palette, as the sheet of keys says"
    );
}

#[gpui_kit::test]
fn a_decimal_comma_typed_into_a_clip_length_is_a_point_and_letters_are_not_taken(
    cx: &mut TestAppContext,
) {
    let app = open_the_window(cx);
    go_to_settings(SettingsPart::Clips, &app, cx);
    let _asked_so_far = app.store.asked();
    app.in_window(cx, click_text_box(1));
    for key in ["end", "backspace", "1", ",", "5", "e"] {
        app.press(key, cx);
    }
    assert_eq!(
        clip_lengths_asked(&app),
        [
            (ClipLength::BeforeFight, 1_000),
            (ClipLength::BeforeFight, 1_500),
        ],
        "1,5 is a second and a half, and the e after it is not taken"
    );
    assert_eq!(
        app.in_window(cx, text_in_box(1)).as_deref(),
        Some("1,5"),
        "the box keeps the comma it was typed with"
    );
}

#[gpui_kit::test]
fn seconds_typed_into_a_clip_length_are_kept_and_too_many_are_cut_to_the_most(
    cx: &mut TestAppContext,
) {
    let app = open_the_window(cx);
    go_to_settings(SettingsPart::Clips, &app, cx);
    // Find a setting, then Before the fight, then After the death.
    assert_eq!(
        app.in_window(cx, text_boxes),
        3,
        "Settings scrolled to Clips shows three boxes"
    );
    let _asked_so_far = app.store.asked();
    app.in_window(cx, click_text_box(1));
    for key in ["end", "backspace", "5", ".", "5"] {
        app.press(key, cx);
    }
    app.in_window(cx, click_text_box(2));
    for key in ["end", "backspace", "4", "0"] {
        app.press(key, cx);
    }
    assert_eq!(
        clip_lengths_asked(&app),
        [
            (ClipLength::BeforeFight, 5_000),
            (ClipLength::BeforeFight, 5_500),
            (ClipLength::AfterDeath, 4_000),
            (ClipLength::AfterDeath, ClipLength::AfterDeath.most_millis()),
        ],
        "each length is kept once it reads as seconds; 40 after the death is cut to 10"
    );
    app.in_window(cx, click_text_box(0));
    app.draw(cx);
    assert_eq!(
        app.in_window(cx, text_in_box(2)).as_deref(),
        Some("10"),
        "once left, the box says what is kept"
    );
}

fn folders_counted(app: &Opened, cx: &mut TestAppContext) -> usize {
    cx.update(|cx| {
        let library = app
            .workspace
            .read(cx)
            .library()
            .expect("the library is open");
        library.folders.read(cx).watched_count(cx)
    })
}

#[gpui_kit::test]
fn settings_counts_the_folders_activity_watches(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(StoreEvent::Settings(Box::default()), cx);
    let no_game = ActivityShown {
        game_replays: None,
        ..ActivityShown::default()
    };
    app.tell(StoreEvent::Activity(Box::new(no_game)), cx);
    assert_eq!(
        folders_counted(&app, cx),
        0,
        "the CS2 switch is on, but with no CS2 found no folder is watched"
    );
    let found = ActivityShown {
        game_replays: Some("replays".into()),
        ..ActivityShown::default()
    };
    app.tell(StoreEvent::Activity(Box::new(found)), cx);
    assert_eq!(
        folders_counted(&app, cx),
        1,
        "CS2's replays folder is watched once CS2 is found"
    );
}

/// Changes a setting as a switch on the Settings page does.
fn change_settings(app: &Opened, change: SettingsChange, cx: &mut TestAppContext) {
    cx.update(|cx| {
        app.workspace.update(cx, |workspace, cx| {
            let library = workspace.library().expect("the library is open");
            let store = library.store.clone();
            library
                .user
                .update(cx, |user, cx| user.change_settings(change, &store, cx));
        });
    });
}

#[gpui_kit::test]
fn with_settings_that_do_not_read_a_change_is_asked_but_not_shown(cx: &mut TestAppContext) {
    let app = open_the_window(cx);
    app.tell(StoreEvent::UserData(UserData::SettingsNotRead), cx);
    let game_replays = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let library = app
                .workspace
                .read(cx)
                .library()
                .expect("the library is open");
            library.user.read(cx).settings().watch.game_replays
        })
    };
    let before = game_replays(cx);
    change_settings(
        &app,
        SettingsChange::Watch(WatchChange::GameReplays(!before)),
        cx,
    );
    assert_eq!(
        game_replays(cx),
        before,
        "a switch does not move for a change that will not be kept"
    );
    let asked = app
        .store
        .asked()
        .into_iter()
        .any(|ask| matches!(ask, StoreRequest::ChangeSettings(_)));
    assert!(
        asked,
        "the store is still asked, and says why it is not kept"
    );
    app.press("ctrl-,", cx);
    let banner = app.in_window(cx, |window, _| {
        !window.find_all("start-settings-over").is_empty()
    });
    assert!(
        banner,
        "Settings offers to start over while the file does not read"
    );
}

/// What Home and Focus show of the user's flags across the library.
#[derive(Debug, PartialEq)]
struct Reading {
    habits: Vec<Habit>,
    suggestion: Option<FocusSuggestion>,
    progress: Option<FocusProgress>,
}

/// The reading Home and Focus draw from, once it is checked against one
/// worked out afresh from the same matches, marks and user state. Reading
/// it keeps it, so a later change that is not heard leaves it stale.
fn reading_checked(app: &Opened, cx: &mut TestAppContext) -> Reading {
    app.draw(cx);
    cx.update(|cx| {
        let workspace = app.workspace.read(cx);
        let library = workspace.library().expect("the window shows the library");
        let list = library.list.read(cx);
        let kept = Reading {
            habits: list.my_habits(cx).to_vec(),
            suggestion: list.focus_suggestion(cx).cloned(),
            progress: list.focus_progress(cx).cloned(),
        };
        let flags = list.my_flags(cx);
        let focus = library.user.read(cx).habits().current();
        let afresh = Reading {
            habits: flags.as_ref().map(recurring_habits).unwrap_or_default(),
            suggestion: flags
                .as_ref()
                .and_then(|flags| suggest_focus(flags, &words_in(Language::English))),
            progress: flags
                .as_ref()
                .zip(focus)
                .and_then(|(flags, focus)| focus_progress(flags, focus)),
        };
        assert_eq!(kept, afresh, "what is drawn is what the flags say now");
        kept
    })
}

const ME: SteamId = SteamId(7);

/// The user's matches, a day apart, oldest first.
fn my_matches(count: u8) -> StoreEvent {
    let row = |id: u8| MatchRow {
        match_id: MatchId([id; 32]),
        map: "de_mirage".to_owned(),
        game_build: GameBuild(1),
        rounds: 20,
        score: Score::default(),
        players: 10,
        kills: 100,
        lines: vec![PlayerLine {
            steam_id: ME,
            team: Team::A,
            kills: 10,
            deaths: 10,
            damage: 1_600,
            rounds: 20,
            flags: 2,
        }],
        manifest_digest: "a".to_owned(),
        analysis: "a".to_owned(),
        added: UnixMillis(u64::from(id) * DAY_MILLIS),
        played: None,
        file_name: None,
    };
    StoreEvent::Matches {
        matches: (1..=count).map(row).collect(),
        art: Vec::new(),
    }
}

const DAY_MILLIS: u64 = 86_400_000;

/// Two of the user's flags at one spot in each of the matches.
fn my_marks(matches: u8, place: &str) -> Vec<FlagMark> {
    let mark = |id: u8, round: u16| FlagMark {
        match_id: MatchId([id; 32]),
        steam_id: ME,
        flag: Flag::UntradedDeathIsolated,
        round,
        event: 0,
        tick: Tick(i32::from(round) * 1_000),
        side: Side::T,
        place: place.to_owned(),
    };
    (1..=matches)
        .flat_map(|id| [mark(id, 1), mark(id, 2)])
        .collect()
}

/// A "Not on me" on each of the marks.
fn not_on_me(marks: &[FlagMark]) -> Judgments {
    let judged = marks.iter().map(|mark| Judgment {
        match_id: mark.match_id,
        flag: mark.flag,
        player: mark.steam_id,
        round: mark.round,
        event: mark.event,
        tick: Some(mark.tick),
        verdict: Verdict::Wrong,
        evidence: Vec::new(),
        reason: None,
    });
    Judgments::from(judged.collect::<Vec<_>>())
}

/// The window with four of the user's matches and two flags at A in each,
/// and the reading it first shows.
fn my_flags_shown(cx: &mut TestAppContext) -> (Opened, Vec<FlagMark>, Reading) {
    let app = open_the_window(cx);
    let settings = Settings {
        my_steam_id: Some(ME),
        ..Settings::default()
    };
    app.tell(StoreEvent::Settings(Box::new(settings)), cx);
    app.tell(my_matches(4), cx);
    let at_a = my_marks(4, "BombsiteA");
    app.tell(StoreEvent::Marks(at_a.clone()), cx);
    let first = reading_checked(&app, cx);
    assert_eq!(first.habits.len(), 1, "eight flags at A in four matches");
    assert!(first.suggestion.is_some(), "and a focus to suggest");
    (app, at_a, first)
}

fn watching_the_flag() -> Habits {
    let watching = Focus {
        plan: FocusPlan {
            flag: Some(Flag::UntradedDeathIsolated),
            ..FocusPlan::default()
        },
        started: UnixMillis(2 * DAY_MILLIS + 1),
        ended: None,
    };
    Habits {
        focuses: vec![watching],
    }
}

#[gpui_kit::test]
fn home_and_focus_read_the_users_flags_anew_after_each_change_of_the_user(cx: &mut TestAppContext) {
    let (app, at_a, _) = my_flags_shown(cx);
    app.tell(
        StoreEvent::UserData(UserData::Habits(watching_the_flag())),
        cx,
    );
    let focused = reading_checked(&app, cx);
    assert!(
        focused.progress.is_some(),
        "a focus started has its progress"
    );

    app.tell(StoreEvent::Judgments(not_on_me(&at_a)), cx);
    let set_aside = reading_checked(&app, cx);
    assert!(
        set_aside.habits.is_empty(),
        "flags marked not on me make no habit"
    );
    assert_ne!(set_aside, focused, "the verdicts were heard");

    app.tell(StoreEvent::Judgments(Judgments::default()), cx);
    assert_eq!(
        reading_checked(&app, cx),
        focused,
        "verdicts taken back count the flags again"
    );

    let nobody = Settings {
        my_steam_id: None,
        ..Settings::default()
    };
    app.tell(StoreEvent::Settings(Box::new(nobody)), cx);
    assert_eq!(
        reading_checked(&app, cx),
        Reading {
            habits: Vec::new(),
            suggestion: None,
            progress: None,
        },
        "with nobody to read the flags of, there is no reading"
    );
}

#[gpui_kit::test]
fn home_and_focus_read_the_users_flags_anew_after_each_change_of_the_library(
    cx: &mut TestAppContext,
) {
    let (app, at_a, first) = my_flags_shown(cx);
    let mut more = at_a;
    more.extend(my_marks(4, "Apartments"));
    app.tell(StoreEvent::Marks(more), cx);
    let two_spots = reading_checked(&app, cx);
    assert_eq!(two_spots.habits.len(), 2, "new marks make a second habit");

    app.tell(my_matches(1), cx);
    let one_match = reading_checked(&app, cx);
    assert!(
        one_match.habits.is_empty(),
        "with one match left, nothing recurs"
    );

    app.tell(my_matches(4), cx);
    assert_eq!(reading_checked(&app, cx), two_spots, "the matches are back");
    assert_ne!(two_spots, first, "and so are both spots");
}

/// The flags the sidebar's bar counts as judged, of those on show, as the
/// app draws it.
fn judged_shown(app: &Opened, cx: &mut TestAppContext) -> Option<(usize, usize)> {
    app.draw(cx);
    cx.update(|cx| {
        let workspace = app.workspace.read(cx);
        let library = workspace.library().expect("the window shows the library");
        library.review.read(cx).judged_count()
    })
}

/// The match's flags made anew three times over, a thousand ticks later,
/// as a change of limits could make them.
fn retuned_later(open: &OpenMatch) -> OpenMatch {
    let mut moved = open.findings[0].clone();
    moved.tick = Tick(moved.tick.0 + 1_000);
    let mut retuned = open.clone();
    retuned.findings = vec![moved; 3];
    retuned
}

/// The window with a match of seven copies of one flag, and a verdict on
/// it heard.
fn one_flag_judged(cx: &mut TestAppContext) -> (Opened, OpenMatch, Judgments) {
    let app = open_the_window(cx);
    let flagged = an_opened_match(7, 1);
    let open = flagged.opened.open.clone();
    app.tell(StoreEvent::Opened(Box::new(flagged)), cx);
    assert_eq!(judged_shown(&app, cx), Some((0, 7)), "nothing judged yet");
    let mut judgments = Judgments::default();
    let right = judge_request(&open, 0, Some(Verdict::Right)).expect("the match has a flag");
    judge(&mut judgments, &right);
    app.tell(StoreEvent::Judgments(judgments.clone()), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((7, 7)),
        "the seven copies of the flag share one name, so one verdict judges them all"
    );
    (app, open, judgments)
}

#[gpui_kit::test]
fn the_verdicts_shown_follow_the_judgments_and_the_match(cx: &mut TestAppContext) {
    let (app, _, _) = one_flag_judged(cx);
    app.tell(a_match(7, 2), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((0, 7)),
        "the same flags in another match hold no verdict"
    );
    app.tell(a_match(7, 1), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((7, 7)),
        "the first match opened again holds its verdict"
    );
    app.tell(StoreEvent::Judgments(Judgments::default()), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((0, 7)),
        "a verdict taken back is no longer counted"
    );
}

#[gpui_kit::test]
fn the_verdicts_shown_follow_flags_made_anew(cx: &mut TestAppContext) {
    let (app, open, mut judgments) = one_flag_judged(cx);
    let retuned = retuned_later(&open);
    let findings = RetunedFindings {
        match_id: open.match_id,
        findings: retuned.findings.clone(),
        metrics: Vec::new(),
    };
    app.tell(StoreEvent::RetunedFindings(Box::new(findings)), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((0, 3)),
        "flags made anew at another moment are not the flag judged"
    );
    let wrong = judge_request(&retuned, 0, Some(Verdict::Wrong)).expect("a flag");
    judge(&mut judgments, &wrong);
    app.tell(StoreEvent::Judgments(judgments), cx);
    assert_eq!(
        judged_shown(&app, cx),
        Some((3, 3)),
        "a verdict on the new flags is counted"
    );
}
