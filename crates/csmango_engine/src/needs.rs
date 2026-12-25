use std::time::Duration;

/// What the PC is doing, as far as work that starts by itself asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PcNow {
    pub game_running: bool,
    pub steam_running: bool,
    /// How long since the last key press or mouse move. `None` where the
    /// system does not say, which never counts as idle.
    pub idle: Option<Duration>,
    /// A game, a film or a presentation fills the screen: someone may be
    /// watching with no hand on the keyboard or the mouse.
    pub full_screen: bool,
}

/// One thing the PC must be doing before a kind of work starts by itself.
/// Asked before a run, so a need that is not met spends none of the tries
/// that a failed run does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    GameClosed,
    SteamOpen,
    Idle(Duration),
    NothingFullScreen,
}

pub const FOUND_IMPORT_NEEDS: [Need; 1] = [Need::GameClosed];

pub fn recording_needs(idle_needed: Duration) -> [Need; 4] {
    [
        Need::GameClosed,
        Need::SteamOpen,
        Need::Idle(idle_needed),
        Need::NothingFullScreen,
    ]
}

/// The first of the needs that the PC does not meet now.
pub fn unmet_need(needs: &[Need], pc: &PcNow) -> Option<Need> {
    needs.iter().copied().find(|need| !is_met(*need, pc))
}

fn is_met(need: Need, pc: &PcNow) -> bool {
    match need {
        Need::GameClosed => !pc.game_running,
        Need::SteamOpen => pc.steam_running,
        Need::Idle(needed) => pc.idle.is_some_and(|idle| idle >= needed),
        Need::NothingFullScreen => !pc.full_screen,
    }
}
