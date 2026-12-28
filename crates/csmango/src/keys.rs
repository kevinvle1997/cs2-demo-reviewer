use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use csmango_engine::{FindingFilter, FlagTopic, ListStep, MatchId, PlaybackCommand, Verdict};
use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke};

use crate::style::{FontChoice, ThemeChoice};
use crate::workspace::{Screen, SettingsPart};

/// Far enough to get past a quiet stretch, near enough to land before the
/// fight that came next.
const SKIP_SECONDS: i32 = 5;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum AppCommand {
    Go(Screen),
    Settings(SettingsPart),
    Sidebar,
    Palette,
    KeySheet,
    Close,
    AddDemos,
    Look(ThemeChoice),
    Fonts(FontChoice),
    OpenMatch(MatchId),
    Row(ListStep),
    OpenRow,
    Playback(PlaybackCommand),
    Players,
    Loop,
    Zoom,
    Bookmark,
    Review(ReviewCommand),
    Clips(ClipsCommand),
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ReviewCommand {
    Judge(Verdict),
    ShowAll,
    OneAtATime,
    NextTopic,
    Topic(Option<FlagTopic>),
    Filter(FindingFilter),
    ThisIsMe,
    Undo,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ClipsCommand {
    Record,
    WatchInGame,
    FullScreen,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = csmango, no_json)]
pub(crate) struct Run(pub(crate) AppCommand);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Anywhere,
    Window,
    Match,
    List,
    Review,
    Deaths,
    Peeks,
    Sheet,
}

pub(crate) const SHEET_SCOPES: [Scope; 7] = [
    Scope::Anywhere,
    Scope::Window,
    Scope::List,
    Scope::Match,
    Scope::Review,
    Scope::Deaths,
    Scope::Peeks,
];

pub(crate) fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Anywhere => "Anywhere",
        Scope::Window => "Screens",
        Scope::Match => "Replay",
        Scope::List => "Lists",
        Scope::Review => "Review",
        Scope::Deaths => "Deaths",
        Scope::Peeks => "Peeks",
        Scope::Sheet => "Keys",
    }
}

pub(crate) mod context {
    pub(crate) const WINDOW: &str = "CsMango";
    pub(crate) const MATCH: &str = "CsMangoMatch";
    pub(crate) const LIST: &str = "CsMangoList";
    pub(crate) const REVIEW: &str = "CsMangoReview";
    pub(crate) const DEATHS: &str = "CsMangoDeaths";
    pub(crate) const PEEKS: &str = "CsMangoPeeks";
    /// The palette is typed into, so no key without Ctrl may work there.
    pub(crate) const PALETTE: &str = "CsMangoPalette";
    pub(crate) const SHEET: &str = "CsMangoSheet";
}

pub(crate) fn scope_context(scope: Scope) -> Option<&'static str> {
    match scope {
        Scope::Anywhere => None,
        Scope::Window => Some(context::WINDOW),
        Scope::Match => Some(context::MATCH),
        Scope::List => Some(context::LIST),
        Scope::Review => Some(context::REVIEW),
        Scope::Deaths => Some(context::DEATHS),
        Scope::Peeks => Some(context::PEEKS),
        Scope::Sheet => Some(context::SHEET),
    }
}

pub(crate) fn scopes_on(screen: Screen) -> &'static [Scope] {
    screen.row().scopes
}

pub(crate) struct Shortcut {
    pub(crate) keys: &'static [&'static str],
    pub(crate) does: &'static str,
    pub(crate) scope: Scope,
    pub(crate) run: AppCommand,
}

const fn on(
    scope: Scope,
    keys: &'static [&'static str],
    does: &'static str,
    run: AppCommand,
) -> Shortcut {
    Shortcut {
        keys,
        does,
        scope,
        run,
    }
}

const fn playback(
    keys: &'static [&'static str],
    does: &'static str,
    command: PlaybackCommand,
) -> Shortcut {
    on(Scope::Match, keys, does, AppCommand::Playback(command))
}

pub(crate) const SHORTCUTS: [Shortcut; 46] = [
    on(
        Scope::Anywhere,
        &["ctrl-k", "ctrl-p"],
        "Search",
        AppCommand::Palette,
    ),
    on(
        Scope::Anywhere,
        &["ctrl-b"],
        "Toggle panel",
        AppCommand::Sidebar,
    ),
    on(
        Scope::Anywhere,
        &["ctrl-o"],
        "Add demos",
        AppCommand::AddDemos,
    ),
    on(
        Scope::Window,
        &["0"],
        "Go to Home",
        AppCommand::Go(Screen::Home),
    ),
    on(
        Scope::Window,
        &["1"],
        "Go to Matches",
        AppCommand::Go(Screen::Matches),
    ),
    on(
        Scope::Window,
        &["2"],
        "Go to Review",
        AppCommand::Go(Screen::Review),
    ),
    on(
        Scope::Window,
        &["3"],
        "Go to Deaths & clips",
        AppCommand::Go(Screen::Deaths),
    ),
    on(
        Scope::Window,
        &["4"],
        "Go to Scoreboard",
        AppCommand::Go(Screen::Scoreboard),
    ),
    on(
        Scope::Window,
        &["5", "ctrl-,"],
        "Go to Settings",
        AppCommand::Go(Screen::Settings),
    ),
    on(
        Scope::Window,
        &["6"],
        "Go to Notes",
        AppCommand::Go(Screen::Notes),
    ),
    on(
        Scope::Window,
        &["7"],
        "Go to Focus",
        AppCommand::Go(Screen::Focus),
    ),
    on(
        Scope::Window,
        &["8"],
        "Go to Activity",
        AppCommand::Go(Screen::Activity),
    ),
    on(
        Scope::Window,
        &["9"],
        "Go to Peeks",
        AppCommand::Go(Screen::Peeks),
    ),
    on(Scope::Window, &["?"], "All keys", AppCommand::KeySheet),
    on(Scope::Window, &["escape"], "Close", AppCommand::Close),
    on(
        Scope::List,
        &["j", "down"],
        "Next row",
        AppCommand::Row(ListStep::Next),
    ),
    on(
        Scope::List,
        &["k", "up"],
        "Previous row",
        AppCommand::Row(ListStep::Previous),
    ),
    on(
        Scope::List,
        &["enter"],
        "Open or replay",
        AppCommand::OpenRow,
    ),
    playback(&["space"], "Play or pause", PlaybackCommand::TogglePlaying),
    playback(
        &["left"],
        "Back 5 seconds",
        PlaybackCommand::Skip(-SKIP_SECONDS),
    ),
    playback(
        &["right"],
        "Forward 5 seconds",
        PlaybackCommand::Skip(SKIP_SECONDS),
    ),
    playback(&[","], "Back one tick", PlaybackCommand::Step(-1)),
    playback(&["."], "Forward one tick", PlaybackCommand::Step(1)),
    playback(
        &["[", "shift-left"],
        "Previous round",
        PlaybackCommand::PreviousRound,
    ),
    playback(
        &["]", "shift-right"],
        "Next round",
        PlaybackCommand::NextRound,
    ),
    playback(&["home"], "Round start", PlaybackCommand::Scrub(0.0)),
    playback(&["-"], "Slower", PlaybackCommand::Slower),
    playback(&["="], "Faster", PlaybackCommand::Faster),
    on(
        Scope::Match,
        &["tab"],
        "Toggle players",
        AppCommand::Players,
    ),
    on(Scope::Match, &["b"], "Bookmark", AppCommand::Bookmark),
    on(Scope::Match, &["l"], "Loop flag", AppCommand::Loop),
    on(Scope::Match, &["z"], "Zoom to flag", AppCommand::Zoom),
    on(
        Scope::Review,
        &["n"],
        "Next flag",
        AppCommand::Row(ListStep::Next),
    ),
    on(
        Scope::Review,
        &["p"],
        "Previous flag",
        AppCommand::Row(ListStep::Previous),
    ),
    on(
        Scope::Review,
        &["r"],
        "My mistake",
        AppCommand::Review(ReviewCommand::Judge(Verdict::Right)),
    ),
    on(
        Scope::Review,
        &["w"],
        "Not on me",
        AppCommand::Review(ReviewCommand::Judge(Verdict::Wrong)),
    ),
    on(
        Scope::Review,
        &["ctrl-z"],
        "Undo verdict",
        AppCommand::Review(ReviewCommand::Undo),
    ),
    on(
        Scope::Review,
        &["a"],
        "All flags",
        AppCommand::Review(ReviewCommand::ShowAll),
    ),
    on(
        Scope::Review,
        &["f"],
        "One at a time or list",
        AppCommand::Review(ReviewCommand::OneAtATime),
    ),
    on(
        Scope::Review,
        &["t"],
        "Next topic",
        AppCommand::Review(ReviewCommand::NextTopic),
    ),
    on(
        Scope::Deaths,
        &["n"],
        "Next death",
        AppCommand::Row(ListStep::Next),
    ),
    on(
        Scope::Deaths,
        &["f"],
        "Toggle full screen",
        AppCommand::Clips(ClipsCommand::FullScreen),
    ),
    on(
        Scope::Deaths,
        &["p"],
        "Previous death",
        AppCommand::Row(ListStep::Previous),
    ),
    on(
        Scope::Peeks,
        &["n"],
        "Next peek",
        AppCommand::Row(ListStep::Next),
    ),
    on(
        Scope::Peeks,
        &["p"],
        "Previous peek",
        AppCommand::Row(ListStep::Previous),
    ),
    on(
        Scope::Sheet,
        &["escape", "?"],
        "Close keys",
        AppCommand::Close,
    ),
];

thread_local! {
    /// The shortcuts the user moved to other keys, as Settings last said:
    /// keys are bound on the window's thread alone.
    static MOVED: RefCell<BTreeMap<String, String>> = RefCell::default();
}

/// What Settings calls a shortcut when it keeps the key it was moved to.
/// The words, not the key: a key it is moved to is no longer its own.
pub(crate) fn shortcut_name(shortcut: &Shortcut) -> String {
    format!("{}: {}", scope_name(shortcut.scope), shortcut.does)
}

pub(crate) fn shortcut_named(name: &str) -> Option<&'static Shortcut> {
    SHORTCUTS
        .iter()
        .find(|shortcut| shortcut_name(shortcut) == name)
}

/// The keys a shortcut answers to now, as GPUI spells them: the one it was
/// moved to, or its own.
pub(crate) fn keys_now(shortcut: &Shortcut) -> Vec<String> {
    let moved = MOVED.with_borrow(|moved| moved.get(&shortcut_name(shortcut)).cloned());
    match moved {
        Some(keys) => vec![keys],
        None => shortcut.keys.iter().map(|&keys| keys.to_owned()).collect(),
    }
}

/// A key as GPUI spells it in a binding: "ctrl-shift-k".
pub(crate) fn spelled(keystroke: &Keystroke) -> String {
    let held = keystroke.modifiers;
    let parts = [
        (held.control, "ctrl-"),
        (held.alt, "alt-"),
        (held.shift, "shift-"),
        (held.platform, "cmd-"),
    ];
    let mut keys: String = parts
        .iter()
        .filter(|(down, _)| *down)
        .map(|(_, part)| *part)
        .collect();
    keys.push_str(&keystroke.key);
    keys
}

/// The shortcut that already answers to a key wherever this one does.
pub(crate) fn clash(shortcut: &Shortcut, keys: &str) -> Option<&'static Shortcut> {
    let sheet: &[Scope] = &[Scope::Anywhere, Scope::Sheet];
    let screens = crate::workspace::SCREENS.iter().map(|row| row.screen);
    let places: Vec<&[Scope]> = screens.map(scopes_on).chain([sheet]).collect();
    let together = |other: &Shortcut| {
        places
            .iter()
            .any(|place| place.contains(&shortcut.scope) && place.contains(&other.scope))
    };
    let name = shortcut_name(shortcut);
    let taken = |other: &&Shortcut| {
        shortcut_name(other) != name
            && together(other)
            && keys_now(other).iter().any(|own| own == keys)
    };
    SHORTCUTS.iter().find(taken)
}

/// Binds the keys again when Settings moved one; GPUI Kit's own stay.
pub(crate) fn follow_moved_keys(moved: &BTreeMap<String, String>, cx: &mut App) {
    if MOVED.with_borrow(|now| now == moved) {
        return;
    }
    MOVED.set(moved.clone());
    let kept: Vec<KeyBinding> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|binding| binding.action().as_any().downcast_ref::<Run>().is_none())
        .cloned()
        .collect();
    cx.clear_key_bindings();
    cx.bind_keys(kept);
    bind_keys(cx);
}

/// The key a scope binds to a command, as it is shown.
pub(crate) fn key_in(scope: Scope, run: AppCommand) -> Option<String> {
    let bound = |shortcut: &&Shortcut| shortcut.scope == scope && shortcut.run == run;
    let keys = keys_now(SHORTCUTS.iter().find(bound)?);
    Some(key_label(keys.first()?))
}

/// The key that runs a command on a screen: the screen's own key before
/// one it shares with other screens.
pub(crate) fn key_on(screen: Screen, run: AppCommand) -> Option<String> {
    let scopes = scopes_on(screen).iter().rev();
    scopes.into_iter().find_map(|scope| key_in(*scope, run))
}

/// What a control does and the key that does the same, as a tooltip says
/// it: "Play (Space)".
pub(crate) fn with_key(does: &str, key: Option<String>) -> String {
    match key {
        Some(key) => format!("{does} ({key})"),
        None => does.to_owned(),
    }
}

/// A key with Ctrl in it, which no text box takes as text.
pub(crate) fn works_anywhere(run: AppCommand) -> bool {
    let anywhere = |shortcut: &Shortcut| shortcut.scope == Scope::Anywhere && shortcut.run == run;
    SHORTCUTS.iter().any(anywhere)
}

pub(crate) fn bind_keys(cx: &mut App) {
    let moved = |shortcut: &Shortcut| {
        MOVED.with_borrow(|moved| moved.get(&shortcut_name(shortcut)).cloned())
    };
    let bindings: Vec<KeyBinding> = SHORTCUTS
        .iter()
        .flat_map(|shortcut| match moved(shortcut) {
            Some(keys) => moved_binding(&keys, shortcut, cx).into_iter().collect(),
            None => {
                let context = scope_context(shortcut.scope);
                let own = |keys: &&'static str| KeyBinding::new(keys, Run(shortcut.run), context);
                shortcut.keys.iter().map(own).collect::<Vec<_>>()
            }
        })
        .collect();
    cx.bind_keys(bindings);
}

/// A moved key, read the way the OS spells it. One that no longer reads,
/// from a settings file edited by hand, binds nothing.
fn moved_binding(keys: &str, shortcut: &Shortcut, cx: &App) -> Option<KeyBinding> {
    let context = scope_context(shortcut.scope)
        .map(|context| KeyBindingContextPredicate::parse(context).map(Rc::new))
        .transpose()
        .ok()?;
    let run = Box::new(Run(shortcut.run));
    KeyBinding::load(keys, run, context, false, None, cx).ok()
}

pub(crate) fn key_label(keys: &str) -> String {
    if keys == "-" {
        return keys.to_owned();
    }
    let parts: Vec<String> = keys.split('-').map(part_label).collect();
    parts.join(" ")
}

fn part_label(part: &str) -> String {
    match part {
        "ctrl" => "Ctrl".to_owned(),
        "shift" => "Shift".to_owned(),
        "space" => "Space".to_owned(),
        "enter" => "Enter".to_owned(),
        "escape" => "Esc".to_owned(),
        "tab" => "Tab".to_owned(),
        "home" => "Home".to_owned(),
        "left" => "\u{2190}".to_owned(),
        "right" => "\u{2192}".to_owned(),
        "up" => "\u{2191}".to_owned(),
        "down" => "\u{2193}".to_owned(),
        // A bare mark in a key cap is too small to see.
        "," => "Comma".to_owned(),
        "." => "Period".to_owned(),
        key => key.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use gpui_kit::Keystroke;

    use csmango_engine::ListStep;

    use super::{AppCommand, SHEET_SCOPES, SHORTCUTS, Scope, key_in, key_on, scopes_on, with_key};
    use crate::workspace::{SCREENS, Screen};

    fn screens() -> impl Iterator<Item = Screen> {
        SCREENS.iter().map(|row| row.screen)
    }

    fn keys_in(scopes: &[Scope]) -> Vec<&'static str> {
        let live = SHORTCUTS
            .iter()
            .filter(|shortcut| scopes.contains(&shortcut.scope));
        live.flat_map(|shortcut| shortcut.keys.iter().copied())
            .collect()
    }

    #[test]
    fn no_key_does_two_things_on_one_screen() {
        let sheet: &[Scope] = &[Scope::Anywhere, Scope::Sheet];
        let places = screens().map(scopes_on).chain([sheet]);
        for scopes in places {
            let mut seen = HashSet::new();
            for key in keys_in(scopes) {
                assert!(
                    seen.insert(key),
                    "the key {key} is bound twice where its scopes are live together"
                );
            }
        }
    }

    #[test]
    fn every_key_is_one_gpui_reads() {
        for key in SHORTCUTS.iter().flat_map(|shortcut| shortcut.keys) {
            assert!(
                Keystroke::parse(key).is_ok(),
                "the key {key} is not spelled the way GPUI spells keys"
            );
        }
    }

    #[test]
    fn every_key_is_on_the_sheet_and_says_what_it_does() {
        for shortcut in &SHORTCUTS {
            let is_listed =
                shortcut.scope == Scope::Sheet || SHEET_SCOPES.contains(&shortcut.scope);
            assert!(
                is_listed,
                "the sheet of keys leaves out the scope of \"{}\"",
                shortcut.does
            );
            assert!(
                !shortcut.does.is_empty() && !shortcut.keys.is_empty(),
                "a row of the table has no key or no words"
            );
        }
    }

    #[test]
    fn every_screen_has_the_keys_that_lead_to_the_others() {
        for screen in screens() {
            let scopes = scopes_on(screen);
            assert!(
                scopes.contains(&Scope::Anywhere) && scopes.contains(&Scope::Window),
                "{screen:?} is left without the keys that lead away from it"
            );
        }
    }

    #[test]
    fn every_shortcut_has_a_name_of_its_own() {
        let mut seen = HashSet::new();
        for shortcut in &SHORTCUTS {
            let name = super::shortcut_name(shortcut);
            assert!(seen.insert(name.clone()), "two shortcuts are named {name}");
        }
    }

    #[test]
    fn a_key_moved_onto_another_shortcut_on_the_same_screen_clashes() {
        let home = SHORTCUTS
            .iter()
            .find(|shortcut| shortcut.run == AppCommand::Go(Screen::Home))
            .expect("a key goes Home");
        let clash = super::clash(home, "1").map(|other| other.does);
        assert_eq!(clash, Some("Go to Matches"), "1 already goes to Matches");
        assert!(super::clash(home, "f9").is_none(), "F9 is free");
        assert!(super::clash(home, "0").is_none(), "its own key is no clash");
    }

    #[test]
    fn a_key_moved_in_settings_is_the_one_bound_and_shown() {
        let home = SHORTCUTS
            .iter()
            .find(|shortcut| shortcut.run == AppCommand::Go(Screen::Home))
            .expect("a key goes Home");
        let moved = [(super::shortcut_name(home), "f9".to_owned())].into();
        super::MOVED.set(moved);
        assert_eq!(super::keys_now(home), ["f9"], "Home moved to F9");
        assert_eq!(
            key_in(Scope::Window, AppCommand::Go(Screen::Home)).as_deref(),
            Some("F9"),
            "and F9 is shown as its key"
        );
        super::MOVED.set(BTreeMap::new());
        assert_eq!(super::keys_now(home), ["0"], "back to its own 0");
    }

    #[test]
    fn a_key_leads_to_every_screen() {
        for screen in screens() {
            assert!(
                key_in(Scope::Window, AppCommand::Go(screen)).is_some(),
                "no key goes to {screen:?}: it wants a row in the table of keys"
            );
        }
    }

    #[test]
    fn a_screen_names_its_own_key_before_one_it_shares() {
        let next = AppCommand::Row(ListStep::Next);
        let on = |screen| key_on(screen, next);
        assert_eq!(on(Screen::Review).as_deref(), Some("N"), "Review has N");
        assert_eq!(on(Screen::Deaths).as_deref(), Some("N"), "Deaths has N");
        assert_eq!(
            on(Screen::Peeks).as_deref(),
            Some("N"),
            "Peeks steps as Review and Deaths do"
        );
        assert_eq!(on(Screen::Notes), None, "nothing steps through the notes");
        assert_eq!(with_key("Next", on(Screen::Review)), "Next (N)");
        assert_eq!(with_key("Next", on(Screen::Notes)), "Next");
    }
}
