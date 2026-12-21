use std::collections::BTreeMap;

use csmango_engine::{
    Flag, Focus, HabitChangeAt, Habits, Message, OpenMatch, PlayerSlot, Problem, Reply,
    SettingsDriver, Words, day_name, flag_key, read_habits, save_habits,
};

pub struct HabitsController<'a> {
    pub habits: &'a dyn SettingsDriver,
}

impl HabitsController<'_> {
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

pub fn kept_habits(habits: &dyn SettingsDriver) -> Result<Habits, Problem> {
    read_habits(habits, &mut Vec::new())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusLines {
    pub habit: String,
    pub cue: String,
    pub dates: String,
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

pub fn flag_name(flag: Flag, words: &Words) -> String {
    words.sentence(&Message {
        key: format!("flag_{}", flag_key(flag)),
        facts: BTreeMap::new(),
    })
}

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
