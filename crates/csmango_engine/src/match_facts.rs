use std::collections::BTreeMap;

use crate::decoded::{
    DecodedDemo, DecodedKill, Presence, RoundEvent, RoundEventKind, SampleAt, TickSamples,
};
use crate::facts::{KillFact, MatchFacts, PlayerFact, RoundFact, RoundTicks};
use crate::gate::{GateCheck, check_facts};
use crate::match_events::{Shaping, event_facts};
use crate::types::{PlayerSlot, SteamId, Team, Tick};

/// Shapes what the driver decoded into the fact tables, and passes them
/// through the gate.
pub(crate) fn match_facts(decoded: DecodedDemo) -> Result<MatchFacts, GateCheck> {
    let last_tick = decoded.samples.tick.last().copied().unwrap_or_default();
    let rounds = round_facts(&decoded.round_events, last_tick)?;
    let first_live_tick = rounds.first().ok_or(GateCheck::NoScoredRounds)?.freeze_end;
    let players = roster(&decoded, first_live_tick);
    let slots: BTreeMap<SteamId, PlayerSlot> = players
        .iter()
        .map(|player| (player.steam_id, player.slot))
        .collect();
    let ticks = round_ticks(&decoded.samples, &rounds, &slots);
    let rounds = with_lineups(rounds, &ticks, &players);
    let shaping = Shaping {
        rounds: &rounds,
        slots: &slots,
        ticks: &ticks,
        names: &decoded.samples.names,
    };
    let events = event_facts(&decoded, &shaping);
    let kills = kill_facts(&decoded.kills, &shaping);
    let facts = MatchFacts {
        ticks,
        kills,
        events,
        names: decoded.samples.names,
        header: decoded.header,
        players,
        rounds,
    };
    check_facts(&facts)?;
    Ok(facts)
}

/// A round under way: what has been seen of it before its end.
#[derive(Default)]
struct OpenRound {
    start: Option<Tick>,
    freeze_end: Option<Tick>,
}

fn round_facts(events: &[RoundEvent], last_tick: Tick) -> Result<Vec<RoundFact>, GateCheck> {
    let mut rounds: Vec<RoundFact> = Vec::new();
    let mut open = OpenRound::default();
    for event in events {
        match &event.kind {
            RoundEventKind::Start => {
                open = OpenRound {
                    start: Some(event.tick),
                    freeze_end: None,
                };
            }
            RoundEventKind::FreezeEnd => open.freeze_end = Some(event.tick),
            RoundEventKind::End { .. } => {
                if let Some(round) = scored_round(event, &mut open)? {
                    // A restart plays a round number again: the later one counts.
                    rounds.retain(|earlier| earlier.number < round.number);
                    rounds.push(round);
                }
            }
            RoundEventKind::OfficiallyEnded => {}
        }
    }
    set_last_ticks(&mut rounds, events, last_tick);
    Ok(rounds)
}

/// `None` for a round end that scores nothing: a warm-up or knife round, or
/// an end the demo repeats with no round started before it.
fn scored_round(event: &RoundEvent, open: &mut OpenRound) -> Result<Option<RoundFact>, GateCheck> {
    let RoundEventKind::End { winner, reason } = &event.kind else {
        return Ok(None);
    };
    let scores = event.rounds_played > 0;
    let (Some(start), Some(freeze_end), true) = (open.start, open.freeze_end, scores) else {
        return Ok(None);
    };
    *open = OpenRound::default();
    Ok(Some(RoundFact {
        number: event.rounds_played,
        start,
        freeze_end,
        end: event.tick,
        last: event.tick,
        winner: winner.ok_or(GateCheck::RoundWithoutWinner)?,
        // Both worked out from who stands where, once the ticks are shaped.
        t_team: Team::A,
        lineup: 0,
        reason: reason.clone(),
    }))
}

/// A round runs on to the tick before the next round starts, whether or
/// not that next round counts. A round that was started and then played
/// again leaves ticks between two scored rounds that belong to neither.
fn set_last_ticks(rounds: &mut [RoundFact], events: &[RoundEvent], last_tick: Tick) {
    let next_start_after = |end: Tick| {
        let later = |event: &&RoundEvent| event.kind == RoundEventKind::Start && event.tick > end;
        events.iter().find(later).map(|event| event.tick)
    };
    let count = rounds.len();
    for round in rounds.iter_mut().take(count.saturating_sub(1)) {
        let next_start = next_start_after(round.end);
        round.last = next_start.map_or(round.end, |start| Tick(start.0 - 1).max(round.end));
    }
    if let Some(final_round) = rounds.last_mut() {
        let officially_ended = events
            .iter()
            .find(|event| {
                event.kind == RoundEventKind::OfficiallyEnded && event.tick >= final_round.end
            })
            .map(|event| event.tick);
        final_round.last = officially_ended.unwrap_or(last_tick).max(final_round.end);
    }
}

/// Everyone who played, in slot order: team A, then team B, each by Steam ID.
fn roster(decoded: &DecodedDemo, first_live_tick: Tick) -> Vec<PlayerFact> {
    let mut teams: BTreeMap<SteamId, Team> = BTreeMap::new();
    let samples = &decoded.samples;
    for row in 0..samples.tick.len() {
        let playing = samples.presence[row] != Presence::Absent;
        let counts =
            playing && samples.tick[row] >= first_live_tick && samples.steam_id[row].0 != 0;
        if counts && !teams.contains_key(&samples.steam_id[row]) {
            let team = team_joined(samples, row, &teams);
            teams.insert(samples.steam_id[row], team);
        }
    }
    let mut players: Vec<(Team, SteamId)> =
        teams.into_iter().map(|(id, team)| (team, id)).collect();
    players.sort_unstable();
    players
        .into_iter()
        .zip(0..)
        .map(|((team, steam_id), slot)| PlayerFact {
            slot: PlayerSlot(slot),
            steam_id,
            name: name_of(decoded, steam_id),
            team,
        })
        .collect()
}

/// The team a newly seen player is on: the team of anyone already known who
/// is on the same side at that tick. The very first players start the match,
/// where the T side is team A.
fn team_joined(samples: &TickSamples, row: usize, teams: &BTreeMap<SteamId, Team>) -> Team {
    let tick = samples.tick[row];
    let side = samples.presence[row];
    let same_tick = (0..samples.tick.len())
        .skip_while(|other| samples.tick[*other] < tick)
        .take_while(|other| samples.tick[*other] == tick);
    let known = same_tick
        .filter(|other| samples.presence[*other] != Presence::Absent)
        .find_map(|other| {
            let team = teams.get(&samples.steam_id[other])?;
            Some((*team, samples.presence[other]))
        });
    let Some((team, their_side)) = known else {
        return if side == Presence::T {
            Team::A
        } else {
            Team::B
        };
    };
    if their_side == side {
        return team;
    }
    team.other()
}

/// Sets each round's lineup and T-side team from where its players stand
/// once the round is live.
fn with_lineups(
    mut rounds: Vec<RoundFact>,
    ticks: &[RoundTicks],
    players: &[PlayerFact],
) -> Vec<RoundFact> {
    for (round, round_ticks) in rounds.iter_mut().zip(ticks) {
        let side_of = |player: &PlayerFact| {
            let row = round_ticks.row(player.slot, round.freeze_end)?;
            match round_ticks.presence[row] {
                Presence::Absent => None,
                Presence::T => Some(player.team),
                Presence::Ct => Some(player.team.other()),
            }
        };
        // A round nobody stands in fails the gate, so any team will do here.
        round.t_team = players.iter().find_map(side_of).unwrap_or(Team::A);
        round.lineup = players
            .iter()
            .filter(|player| side_of(player).is_some() && player.slot.0 < 16)
            .fold(0, |lineup, player| lineup | 1 << player.slot.0);
    }
    rounds
}

fn name_of(decoded: &DecodedDemo, steam_id: SteamId) -> String {
    decoded
        .players
        .iter()
        .find(|player| player.steam_id == steam_id)
        .map(|player| player.name.clone())
        .unwrap_or_default()
}

fn round_ticks(
    samples: &TickSamples,
    rounds: &[RoundFact],
    slots: &BTreeMap<SteamId, PlayerSlot>,
) -> Vec<RoundTicks> {
    let players = u8::try_from(slots.len()).unwrap_or(u8::MAX);
    let mut tables: Vec<RoundTicks> = rounds
        .iter()
        .map(|round| RoundTicks::absent(round, players))
        .collect();
    let spotters: Vec<Option<PlayerSlot>> = samples
        .spotters
        .iter()
        .map(|spotter| slots.get(spotter).copied())
        .collect();
    let mut current = 0;
    for sample in 0..samples.tick.len() {
        let tick = samples.tick[sample];
        while current < rounds.len() && tick > rounds[current].last {
            current += 1;
        }
        let Some(table) = tables.get_mut(current) else {
            break;
        };
        let slot = slots.get(&samples.steam_id[sample]);
        if let Some(row) = slot.and_then(|slot| table.row(*slot, tick)) {
            table.put(
                row,
                SampleAt {
                    samples,
                    index: sample,
                },
            );
            table.spotted_by[row] = spotted_by_slots(samples.spotted_by[sample], &spotters);
        }
    }
    tables
}

/// The driver's set of spotters, each a place in its own list, as a set
/// of roster slots. A spotter who is not in the roster is left out.
fn spotted_by_slots(spotted_by: u32, spotters: &[Option<PlayerSlot>]) -> u16 {
    if spotted_by == 0 {
        return 0;
    }
    let slot_bit = |(place, slot): (usize, &Option<PlayerSlot>)| {
        let seen = spotted_by & 1_u32.checked_shl(u32::try_from(place).ok()?)? != 0;
        1_u16.checked_shl(u32::from(slot.filter(|_| seen)?.0))
    };
    spotters
        .iter()
        .enumerate()
        .filter_map(slot_bit)
        .fold(0, |slots, bit| slots | bit)
}

/// Kills outside every scored round (warm-up, a knife round) are left out,
/// and so is a kill of someone who is not in the roster.
fn kill_facts(kills: &[DecodedKill], shaping: &Shaping<'_>) -> Vec<KillFact> {
    let slot_of =
        |steam_id: &Option<SteamId>| steam_id.and_then(|id| shaping.slots.get(&id).copied());
    kills
        .iter()
        .filter_map(|kill| {
            Some(KillFact {
                round: shaping.round_at(kill.tick)?.number,
                tick: kill.tick,
                victim: *shaping.slots.get(&kill.victim)?,
                attacker: slot_of(&kill.attacker),
                assister: slot_of(&kill.assister),
                weapon: kill.weapon.clone(),
                headshot: kill.headshot,
                flash_assist: kill.flash_assist,
            })
        })
        .collect()
}
