use crate::constants::{ROSTER_LIMIT, TEAM_SIZE_LIMIT, WORLD_LIMIT};
use crate::decoded::Presence;
use crate::facts::{MatchFacts, PlayerFact, RoundFact, RoundTicks};
use crate::types::Team;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GateCheck {
    NoScoredRounds,
    RoundWithoutWinner,
    RoundsNotCounted,
    RoundTicksOutOfOrder,
    RosterDoesNotFit,
    RoundWithoutPlayers,
    PositionOutsideWorld,
    NumberNotFinite,
}

pub(crate) fn check_facts(facts: &MatchFacts) -> Result<(), GateCheck> {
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

/// A team may field more accounts over a match than it has places, with a
/// substitute or a player back on another account, so a side is counted
/// when each round goes live.
fn check_roster(facts: &MatchFacts) -> Result<(), GateCheck> {
    let has_players = |team: Team| facts.players.iter().any(|player| player.team == team);
    let fits_a_lineup = facts.players.len() <= ROSTER_LIMIT;
    let sides_fit = facts.rounds.iter().all(|round| {
        [Team::A, Team::B]
            .into_iter()
            .all(|team| playing_for(facts, round, team) <= TEAM_SIZE_LIMIT)
    });
    if has_players(Team::A) && has_players(Team::B) && fits_a_lineup && sides_fit {
        Ok(())
    } else {
        Err(GateCheck::RosterDoesNotFit)
    }
}

fn playing_for(facts: &MatchFacts, round: &RoundFact, team: Team) -> usize {
    let plays = |player: &&PlayerFact| player.team == team && round.played(player.slot);
    facts.players.iter().filter(plays).count()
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
