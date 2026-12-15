use serde::Serialize;
use strum::EnumIter;

use crate::constants::{TEAM_SIZE_LIMIT, WORLD_LIMIT};
use crate::decoded::Presence;
use crate::facts::{MatchFacts, RoundFact, RoundTicks};
use crate::types::Team;

/// A check the gate runs on decoded facts. A demo that fails one is stored
/// as nothing: a parser that silently broke on a game update fails here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, EnumIter)]
#[serde(rename_all = "snake_case")]
pub enum GateCheck {
    NoScoredRounds,
    RoundWithoutWinner,
    RoundsNotCounted,
    RoundTicksOutOfOrder,
    RosterDoesNotFit,
    RoundWithoutPlayers,
    PositionOutsideWorld,
    /// An angle, a speed or a time that is not a number at all.
    NumberNotFinite,
}

pub fn check_facts(facts: &MatchFacts) -> Result<(), GateCheck> {
    check_rounds(&facts.rounds)?;
    check_roster(facts)?;
    facts.ticks.iter().try_for_each(check_round_ticks)
}

fn check_rounds(rounds: &[RoundFact]) -> Result<(), GateCheck> {
    if rounds.is_empty() {
        return Err(GateCheck::NoScoredRounds);
    }
    let counted_from_one = rounds
        .iter()
        .zip(1..)
        .all(|(round, number)| round.number == number);
    if !counted_from_one {
        return Err(GateCheck::RoundsNotCounted);
    }
    let in_order = rounds.iter().all(|round| {
        round.start <= round.freeze_end && round.freeze_end <= round.end && round.end <= round.last
    });
    let follow_on = rounds.windows(2).all(|pair| pair[0].last < pair[1].start);
    if !(in_order && follow_on) {
        return Err(GateCheck::RoundTicksOutOfOrder);
    }
    Ok(())
}

fn check_roster(facts: &MatchFacts) -> Result<(), GateCheck> {
    let size_of = |team: Team| {
        facts
            .players
            .iter()
            .filter(|player| player.team == team)
            .count()
    };
    let fits = |size: usize| (1..=TEAM_SIZE_LIMIT).contains(&size);
    if fits(size_of(Team::A)) && fits(size_of(Team::B)) {
        Ok(())
    } else {
        Err(GateCheck::RosterDoesNotFit)
    }
}

fn check_round_ticks(round: &RoundTicks) -> Result<(), GateCheck> {
    let anyone_there = round
        .presence
        .iter()
        .any(|presence| *presence != Presence::Absent);
    if !anyone_there {
        return Err(GateCheck::RoundWithoutPlayers);
    }
    let inside_world = |coordinate: &f32| coordinate.abs() <= WORLD_LIMIT;
    let all_inside = [&round.x, &round.y, &round.z]
        .into_iter()
        .all(|column| column.iter().all(inside_world));
    if !all_inside {
        return Err(GateCheck::PositionOutsideWorld);
    }
    let others = [
        &round.yaw,
        &round.pitch,
        &round.velocity_x,
        &round.velocity_y,
        &round.velocity_z,
        &round.flash_seconds,
    ];
    let all_finite = others
        .into_iter()
        .all(|column| column.iter().all(|number| number.is_finite()));
    if all_finite {
        Ok(())
    } else {
        Err(GateCheck::NumberNotFinite)
    }
}
