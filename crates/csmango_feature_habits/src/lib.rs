//! The habits feature: one focus at a time, with the cue that reminds
//! the user of it, and the focuses they had before (HB1).

use std::collections::BTreeMap;

use csmango_engine::{
    Flag, Focus, HabitChangeAt, Habits, Message, OpenMatch, PlayerSlot, Problem, Reply,
    SettingsDriver, Words, day_name, flag_key, read_habits, save_habits,
};

/// The user starts a focus, or ends the one they have.
pub struct HabitsController<'a> {
    pub habits: &'a dyn SettingsDriver,
}

impl HabitsController<'_> {
    /// Keeps the change and returns the habits as they now are.
    pub fn change(&self, change: HabitChangeAt) -> Result<Reply<Habits>, Problem> {
        // Habits have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut habits = read_habits(self.habits, &mut diagnostics)?;
        habits.change(change);
        save_habits(&habits, self.habits, &mut diagnostics)?;
        Ok(Reply::of(habits))
    }
}

/// The habits as the last run of the app left them.
pub fn kept_habits(habits: &dyn SettingsDriver) -> Result<Habits, Problem> {
    read_habits(habits, &mut Vec::new())
}

/// One focus in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusLines {
    pub habit: String,
    /// Empty when the user gave no cue.
    pub cue: String,
    /// When it started and, for one from before, when it ended.
    pub dates: String,
    /// The name of the flag that shows the habit slipping, if one does.
    pub watches: Option<String>,
}

pub fn focus_lines(focus: &Focus, words: &Words) -> FocusLines {
    let started = day_name(focus.started);
    let dates = match focus.ended {
        None => format!("Since {started}"),
        Some(ended) => format!("{started} to {}", day_name(ended)),
    };
    FocusLines {
        habit: focus.plan.habit.clone(),
        cue: focus.plan.cue.clone(),
        dates,
        watches: focus.plan.flag.map(|flag| flag_name(flag, words)),
    }
}

/// A flag's name, in the user's language.
pub fn flag_name(flag: Flag, words: &Words) -> String {
    words.sentence(&Message {
        key: format!("flag_{}", flag_key(flag)),
        facts: BTreeMap::new(),
    })
}

/// How often the open match flags the focus's flag for one player: the
/// count the review screen shows beside the focus. `None` when the focus
/// watches no flag.
pub fn slips_in(focus: &Focus, open: &OpenMatch, player: Option<PlayerSlot>) -> Option<usize> {
    let flag = focus.plan.flag?;
    let slips = open
        .findings
        .iter()
        .filter(|finding| finding.flag == flag)
        .filter(|finding| player.is_none_or(|slot| finding.player == slot))
        .count();
    Some(slips)
}
