//! The table of screens: what the app keeps about each one. A new screen
//! is one variant, one row here, a key that leads to it in the table of
//! keys, and the arms the compiler then asks for.

use crate::keys::Scope;
use crate::style::Ic;

// A test reads every variant, which is how it knows that no screen is
// left out of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(strum::VariantArray))]
pub(crate) enum Screen {
    Home,
    Matches,
    Activity,
    Review,
    Deaths,
    Peeks,
    Scoreboard,
    Notes,
    Focus,
    Settings,
}

/// The entries of the rail that open a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rail {
    Home,
    Matches,
    Focus,
    Activity,
    Settings,
}

impl Rail {
    pub(crate) fn opens(self) -> Screen {
        match self {
            Self::Home => Screen::Home,
            Self::Matches => Screen::Matches,
            Self::Focus => Screen::Focus,
            Self::Activity => Screen::Activity,
            Self::Settings => Screen::Settings,
        }
    }
}

pub(crate) struct ScreenRow {
    pub(crate) screen: Screen,
    /// Its name on a log line.
    pub(crate) log_name: &'static str,
    /// The entry of the rail that is lit while it shows.
    pub(crate) rail: Rail,
    /// Its line under "This match" in the panel, for a screen of the open
    /// match. The lines stand in the order of the rows.
    pub(crate) in_panel: Option<PanelLine>,
    /// Where its keys come from, the scope most its own last.
    pub(crate) scopes: &'static [Scope],
}

pub(crate) struct PanelLine {
    pub(crate) label: &'static str,
    pub(crate) icon: Ic,
}

const fn in_panel(label: &'static str, icon: Ic) -> Option<PanelLine> {
    Some(PanelLine { label, icon })
}

const WINDOW_KEYS: &[Scope] = &[Scope::Anywhere, Scope::Window];
const LIST_KEYS: &[Scope] = &[Scope::Anywhere, Scope::Window, Scope::List];

pub(crate) const SCREENS: [ScreenRow; 10] = [
    ScreenRow {
        screen: Screen::Home,
        log_name: "home",
        rail: Rail::Home,
        in_panel: None,
        scopes: LIST_KEYS,
    },
    ScreenRow {
        screen: Screen::Matches,
        log_name: "matches",
        rail: Rail::Matches,
        in_panel: None,
        scopes: LIST_KEYS,
    },
    ScreenRow {
        screen: Screen::Review,
        log_name: "review",
        rail: Rail::Matches,
        in_panel: in_panel("Review", Ic::Inbox),
        scopes: &[
            Scope::Anywhere,
            Scope::Window,
            Scope::List,
            Scope::Match,
            Scope::Review,
        ],
    },
    ScreenRow {
        screen: Screen::Deaths,
        log_name: "deaths",
        rail: Rail::Matches,
        in_panel: in_panel("Deaths & clips", Ic::Video),
        scopes: &[
            Scope::Anywhere,
            Scope::Window,
            Scope::List,
            Scope::Match,
            Scope::Deaths,
        ],
    },
    ScreenRow {
        screen: Screen::Peeks,
        log_name: "peeks",
        rail: Rail::Matches,
        in_panel: in_panel("Peeks", Ic::Crosshair),
        scopes: &[
            Scope::Anywhere,
            Scope::Window,
            Scope::List,
            Scope::Match,
            Scope::Peeks,
        ],
    },
    ScreenRow {
        screen: Screen::Scoreboard,
        log_name: "scoreboard",
        rail: Rail::Matches,
        in_panel: in_panel("Scoreboard", Ic::Table),
        scopes: WINDOW_KEYS,
    },
    ScreenRow {
        screen: Screen::Notes,
        log_name: "notes",
        rail: Rail::Matches,
        in_panel: in_panel("Notes", Ic::NotebookPen),
        scopes: &[Scope::Anywhere, Scope::Window, Scope::Match],
    },
    ScreenRow {
        screen: Screen::Focus,
        log_name: "focus",
        rail: Rail::Focus,
        in_panel: None,
        scopes: WINDOW_KEYS,
    },
    ScreenRow {
        screen: Screen::Activity,
        log_name: "activity",
        rail: Rail::Activity,
        in_panel: None,
        scopes: WINDOW_KEYS,
    },
    ScreenRow {
        screen: Screen::Settings,
        log_name: "settings",
        rail: Rail::Settings,
        in_panel: None,
        scopes: WINDOW_KEYS,
    },
];

impl Screen {
    pub(crate) fn row(self) -> &'static ScreenRow {
        SCREENS
            .iter()
            .find(|row| row.screen == self)
            .expect("every screen has its row, which a test holds")
    }
}

#[cfg(test)]
mod tests {
    use strum::VariantArray as _;

    use super::{Rail, SCREENS, Screen};

    #[test]
    fn every_screen_has_one_row_and_a_name_of_its_own() {
        for screen in Screen::VARIANTS {
            let rows = SCREENS.iter().filter(|row| row.screen == *screen).count();
            assert_eq!(rows, 1, "the table of screens has one row for {screen:?}");
        }
        for row in &SCREENS {
            let named = SCREENS
                .iter()
                .filter(|other| other.log_name == row.log_name)
                .count();
            assert_eq!(
                named, 1,
                "two screens are named {} in the log",
                row.log_name
            );
        }
    }

    #[test]
    fn the_screen_a_rail_entry_opens_is_lit_under_that_entry() {
        for rail in [
            Rail::Home,
            Rail::Matches,
            Rail::Focus,
            Rail::Activity,
            Rail::Settings,
        ] {
            assert_eq!(
                rail.opens().row().rail,
                rail,
                "the entry {rail:?} opens a screen that lights another entry"
            );
        }
    }
}
