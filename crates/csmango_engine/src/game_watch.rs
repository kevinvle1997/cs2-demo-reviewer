//! Waiting on the game during a recording. The recorder driver looks for
//! the game every few seconds and asks here what its looks add up to.

use std::time::Duration;

/// HLAE starts the game within seconds. A minute without it is a game
/// that did not start.
pub const GAME_APPEARS_WITHIN: Duration = Duration::from_secs(60);

/// One look that misses the game can be a wrong answer, and a run that
/// believes it takes the script files away while the game still executes
/// them. This many looks in a row are believed.
const MISSES_BELIEVED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameEnded {
    Closed,
    NeverStarted,
    /// Still open at the run's limit. The driver stops it.
    TimedOut,
}

/// What a run has seen of the game so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameWatch {
    seen: bool,
    misses: u8,
}

impl GameWatch {
    /// After one more look. `None` is a look that got no answer, which
    /// says nothing either way.
    #[must_use]
    pub fn after(self, running: Option<bool>) -> Self {
        match running {
            Some(true) => Self {
                seen: true,
                misses: 0,
            },
            Some(false) => Self {
                misses: self.misses.saturating_add(u8::from(self.seen)),
                ..self
            },
            None => Self { misses: 0, ..self },
        }
    }

    /// How the wait ended, or `None` while there is more to wait for.
    #[must_use]
    pub fn ended(self, waited: Duration, limit: Duration) -> Option<GameEnded> {
        if self.misses >= MISSES_BELIEVED {
            return Some(GameEnded::Closed);
        }
        if !self.seen && waited > GAME_APPEARS_WITHIN {
            return Some(GameEnded::NeverStarted);
        }
        (waited > limit).then_some(GameEnded::TimedOut)
    }
}
