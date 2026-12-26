use std::time::Duration;

use csmango_engine::{GAME_APPEARS_WITHIN, GameEnded, GameWatch};

const SOON: Duration = Duration::from_secs(10);
const LIMIT: Duration = Duration::from_secs(600);

fn after(looks: &[Option<bool>]) -> GameWatch {
    let look = |watch: GameWatch, running: &Option<bool>| watch.after(*running);
    looks.iter().fold(GameWatch::default(), look)
}

#[test]
fn one_look_that_misses_the_game_does_not_end_the_run_and_two_in_a_row_do() {
    let missed_once = after(&[Some(true), Some(false), Some(true), Some(false)]);
    assert_eq!(
        missed_once.ended(SOON, LIMIT),
        None,
        "one wrong answer from the task list must not take the script away from a running game"
    );
    let gone = missed_once.after(Some(false));
    assert_eq!(
        gone.ended(SOON, LIMIT),
        Some(GameEnded::Closed),
        "two looks in a row without the game are a game that closed"
    );
}

#[test]
fn a_look_with_no_answer_says_nothing_either_way() {
    let unanswered = after(&[Some(true), Some(false), None, Some(false)]);
    assert_eq!(
        unanswered.ended(SOON, LIMIT),
        None,
        "a look that got no answer comes between the two misses, so they are not in a row"
    );
    let never_answered = after(&[None, None, None]);
    assert_eq!(
        never_answered.ended(SOON, LIMIT),
        None,
        "no answer is not a game that closed"
    );
}

#[test]
fn a_game_that_never_shows_is_given_up_after_a_minute() {
    let unseen = after(&[Some(false), Some(false), Some(false)]);
    assert_eq!(
        unseen.ended(SOON, LIMIT),
        None,
        "misses before the game was ever seen are the game still starting"
    );
    let a_minute_on = GAME_APPEARS_WITHIN + Duration::from_secs(1);
    assert_eq!(
        unseen.ended(a_minute_on, LIMIT),
        Some(GameEnded::NeverStarted),
        "HLAE starts the game within seconds"
    );
    assert_eq!(
        after(&[Some(true)]).ended(a_minute_on, LIMIT),
        None,
        "a game that was seen is waited on past the first minute"
    );
}

#[test]
fn a_game_still_open_at_the_runs_limit_is_timed_out() {
    let open = after(&[Some(true), Some(true)]);
    assert_eq!(
        open.ended(LIMIT + Duration::from_secs(1), LIMIT),
        Some(GameEnded::TimedOut),
        "a run does not wait on the game for ever"
    );
    let closed_late = open.after(Some(false)).after(Some(false));
    assert_eq!(
        closed_late.ended(LIMIT + Duration::from_secs(1), LIMIT),
        Some(GameEnded::Closed),
        "a game that closed by itself is not stopped, even past the limit"
    );
}
