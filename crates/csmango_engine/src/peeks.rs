//! Peeks: how a player came out from a spot where they stood still, read
//! from their movement alone. A jiggle goes out a little and comes straight
//! back in without a shot. A swing stays out, shoots or goes far, and is
//! tight or wide by how far it went sideways. The demo has no walls, so how
//! far past a corner a swing went can't be known: the distance moved
//! sideways stands in for it.

use crate::aim_view::FightEnd;
use crate::constants::{
    ACCURATE_SPEED_SHARE, JIGGLE_CHAIN_TICKS, PEEK_ANSWER_TICKS, PEEK_BACK_SHARE, PEEK_FIGHT_TICKS,
    PEEK_GOING_SPEED, PEEK_LEAST_UNITS, PEEK_MOST_OUT_TICKS, PEEK_MOST_TURN_DEGREES,
    PEEK_RETURN_TICKS, PEEK_SIDEWAYS_RATIO, PEEK_START_SPEED, PEEK_STILL_SPEED, PEEK_STILL_TICKS,
    PEEK_TOP_SPEED, TICKS_PER_SECOND,
};
use crate::engagements::Engagement;
use crate::facts::{MatchFacts, RoundFact, RoundTicks};
use crate::model::{MatchModel, round_ticks};
use crate::scoreboard::team_of;
use crate::shots::Shot;
use crate::types::{PlayerSlot, Team, Tick};
use crate::weapons::weapon_table;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PeekKind {
    Jiggle,
    TightSwing,
    WideSwing,
}

/// The two numbers a player may tune: how far sideways makes a swing wide,
/// and how soon a peek must come back in to be a jiggle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeekLimits {
    pub wide_units: f32,
    pub back_seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peek {
    pub round: u16,
    pub player: PlayerSlot,
    pub kind: PeekKind,
    /// The last tick standing still.
    pub start: Tick,
    /// The tick furthest out, where the player stopped moving out.
    pub out: Tick,
    /// Back in and stopped, for a jiggle; the same as `out` for a swing.
    pub end: Tick,
    /// How far sideways the player went, in units.
    pub units: f32,
    /// How many times a jiggle went out and back in a row.
    pub shakes: u8,
    /// Its place among the player's peeks of the round, from 0: with the
    /// round and the player, what names this peek.
    pub order: u16,
}

/// The fight a peek began: who against, how it ended, and its last tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeekFight {
    pub end: FightEnd,
    pub opponent: PlayerSlot,
    pub last: Tick,
}

/// A peek and what came of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeekOutcome {
    pub peek: Peek,
    /// An enemy fired at the player during the peek or just after it.
    pub shot_at: bool,
    /// The fight the peek began, if one began within a second of it.
    pub fight: Option<PeekFight>,
    /// For a peek the player shot from: whether the first bullet left while
    /// standing still enough to be accurate.
    pub stopped: Option<bool>,
}

pub fn match_peeks(facts: &MatchFacts, model: &MatchModel, limits: PeekLimits) -> Vec<PeekOutcome> {
    let everyone = Sought {
        limits,
        player: None,
    };
    peeks_sought(facts, model, everyone)
}

/// Whose peeks to find, and by which limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerPeeks {
    pub player: PlayerSlot,
    pub limits: PeekLimits,
}

/// One player's peeks, the same ones `match_peeks` finds for them. Where
/// only they are shown this is a tenth of the work: a peek is read from
/// the player's own movement and no one else's.
pub fn player_peeks(facts: &MatchFacts, model: &MatchModel, of: PlayerPeeks) -> Vec<PeekOutcome> {
    let one = Sought {
        limits: of.limits,
        player: Some(of.player),
    };
    peeks_sought(facts, model, one)
}

#[derive(Clone, Copy)]
struct Sought {
    limits: PeekLimits,
    /// `None` for every player.
    player: Option<PlayerSlot>,
}

fn peeks_sought(facts: &MatchFacts, model: &MatchModel, sought: Sought) -> Vec<PeekOutcome> {
    let guns = weapon_table(facts.header.game_build);
    let holds_gun: Vec<bool> = facts
        .names
        .iter()
        .map(|name| guns.gun_shown(name).is_some())
        .collect();
    let mut peeks = Vec::new();
    for round in &facts.rounds {
        let Some(ticks) = round_ticks(&facts.ticks, round.number) else {
            continue;
        };
        let players = (0..ticks.players)
            .map(PlayerSlot)
            .filter(|&player| sought.player.is_none_or(|only| only == player));
        for player in players {
            let ask = TrackAsk {
                round,
                player,
                holds_gun: &holds_gun,
                fired: fired_at(&model.shots, round.number, player),
                limits: sought.limits,
            };
            peeks.extend(
                Track::of(ticks, ask)
                    .map(|track| track.peeks())
                    .unwrap_or_default(),
            );
        }
    }
    outcomes(&peeks, model)
}

fn fired_at(shots: &[Shot], round: u16, player: PlayerSlot) -> Vec<Tick> {
    let own = |shot: &&Shot| shot.round == round && shot.shooter == player;
    shots.iter().filter(own).map(|shot| shot.tick).collect()
}

struct TrackAsk<'a> {
    round: &'a RoundFact,
    player: PlayerSlot,
    /// By name: whether a weapon of that name is a gun.
    holds_gun: &'a [bool],
    /// When the player fired, over the round.
    fired: Vec<Tick>,
    limits: PeekLimits,
}

/// One player's ticks over the live part of one round.
struct Track<'a> {
    ticks: &'a RoundTicks,
    round: u16,
    player: PlayerSlot,
    /// The row of the round's first live tick.
    base: usize,
    len: usize,
    first: Tick,
    holds_gun: &'a [bool],
    fired: Vec<Tick>,
    limits: PeekLimits,
}

/// Where a strafe set off from, and which way is out.
#[derive(Clone, Copy)]
struct Strafe {
    start: usize,
    way: [f32; 2],
}

#[derive(Clone, Copy)]
struct Span {
    start: usize,
    out: usize,
    end: usize,
    units: f32,
}

impl<'a> Track<'a> {
    fn of(ticks: &'a RoundTicks, ask: TrackAsk<'a>) -> Option<Self> {
        let TrackAsk {
            round,
            player,
            holds_gun,
            fired,
            limits,
        } = ask;
        let first = Tick(round.freeze_end.0.max(ticks.first.0));
        let last = Tick(
            round
                .end
                .0
                .min(ticks.first.0 + ticks.ticks.cast_signed() - 1),
        );
        let base = ticks.row(player, first)?;
        ticks.row(player, last)?;
        if last < first {
            return None;
        }
        Some(Self {
            ticks,
            round: round.number,
            player,
            base,
            len: usize::try_from(last.0 - first.0 + 1).ok()?,
            first,
            holds_gun,
            fired,
            limits,
        })
    }

    fn tick(&self, at: usize) -> Tick {
        Tick(self.first.0 + i32::try_from(at).unwrap_or(i32::MAX))
    }

    fn velocity(&self, at: usize) -> [f32; 2] {
        let row = self.base + at;
        [self.ticks.velocity_x[row], self.ticks.velocity_y[row]]
    }

    fn speed(&self, at: usize) -> f32 {
        let [x, y] = self.velocity(at);
        x.hypot(y)
    }

    fn spot(&self, at: usize) -> [f32; 2] {
        let row = self.base + at;
        [self.ticks.x[row], self.ticks.y[row]]
    }

    fn yaw(&self, at: usize) -> f32 {
        self.ticks.yaw[self.base + at]
    }

    /// Which way is the player's right, flat on the ground.
    fn right(&self, at: usize) -> [f32; 2] {
        let yaw = self.yaw(at).to_radians();
        [yaw.sin(), -yaw.cos()]
    }

    fn can_peek(&self, at: usize) -> bool {
        let row = self.base + at;
        let weapon = usize::from(self.ticks.weapon[row]);
        self.ticks.alive[row]
            && !self.ticks.airborne[row]
            && self.holds_gun.get(weapon).copied().unwrap_or(false)
    }

    /// Strafing at this tick: sideways at speed, and more sideways than
    /// forward. The sign says which way: plus to the right.
    fn strafe(&self, at: usize) -> Option<f32> {
        let velocity = self.velocity(at);
        let yaw = self.yaw(at).to_radians();
        let sideways = dot(velocity, self.right(at));
        let forward = dot(velocity, [yaw.cos(), yaw.sin()]);
        let strafing = sideways.abs() >= PEEK_START_SPEED
            && sideways.abs() >= PEEK_SIDEWAYS_RATIO * forward.abs();
        (self.can_peek(at) && strafing).then_some(sideways.signum())
    }

    fn still_through(&self, from: usize, to: usize) -> bool {
        (from..to).all(|at| self.speed(at) <= PEEK_STILL_SPEED && self.can_peek(at))
    }

    fn peeks(&self) -> Vec<Peek> {
        let mut peeks: Vec<Peek> = Vec::new();
        let mut swing: Option<Found> = None;
        let mut at = PEEK_STILL_TICKS + 1;
        while at < self.len {
            let Some(found) = self.peek_from(at) else {
                at += 1;
                continue;
            };
            if swing.is_some_and(|swing| self.comes_back(&swing, &found)) {
                swing = None;
                at = found.out + 1;
                continue;
            }
            at = found.next;
            let Some(peek) = found.peek else {
                continue;
            };
            let after_a_jiggle = peeks
                .last()
                .is_some_and(|last| follows_a_jiggle(last, &peek));
            if !found.held && !after_a_jiggle {
                continue;
            }
            swing = (peek.kind != PeekKind::Jiggle).then_some(found);
            match peeks.last_mut() {
                Some(last) if after_a_jiggle && peek.kind == PeekKind::Jiggle => {
                    last.end = peek.end;
                    last.shakes = last.shakes.saturating_add(1);
                }
                Some(_) | None => peeks.push(Peek {
                    order: u16::try_from(peeks.len()).unwrap_or(u16::MAX),
                    ..peek
                }),
            }
        }
        peeks
    }

    /// Whether a strafe takes the player back in from a swing they stayed
    /// out on: it starts out there, soon after, heads the other way and
    /// ends near where the swing set off. That is leaving the angle, not a
    /// new peek.
    fn comes_back(&self, swing: &Found, then: &Found) -> bool {
        let reach = swing.peek.map_or(0.0, |peek| peek.units) * PEEK_BACK_SHARE;
        let soon = then.strafe.start.saturating_sub(swing.out) <= PEEK_RETURN_TICKS;
        soon && dot(then.strafe.way, swing.strafe.way) < 0.0
            && self.along(swing.strafe, then.strafe.start) > reach
            && self.along(swing.strafe, then.out) <= reach
    }

    /// The peek that begins with a strafe at `at`, if one does, and where
    /// to look for the next. A strafe that is no peek is passed over whole.
    fn peek_from(&self, at: usize) -> Option<Found> {
        let side = self.strafe(at)?;
        let (start, held) = self.start_before(at)?;
        let strafe = Strafe {
            start,
            way: self.right(start).map(|part| part * side),
        };
        let out = self.out_end(at, strafe);
        let Some(units) = self.sideways(strafe, out) else {
            return Some(Found {
                peek: None,
                held,
                strafe,
                out,
                next: out + 1,
            });
        };
        let (kind, end) = self.kind_and_end(strafe, (out, units));
        let span = Span {
            start,
            out,
            end,
            units,
        };
        Some(Found {
            peek: Some(self.peek(kind, span)),
            held,
            strafe,
            out,
            next: end + 1,
        })
    }

    /// What kind of peek a strafe out to `out` was, and the tick it ended.
    fn kind_and_end(&self, strafe: Strafe, (out, units): (usize, f32)) -> (PeekKind, usize) {
        let back = self.back_in(strafe, out);
        // Out and back, short and without a shot. Far out and back is a
        // wide swing given up, not a jiggle.
        let short = units < self.limits.wide_units;
        let jiggle = back.filter(|back| short && !self.fired_between(strafe.start, *back));
        let Some(back) = jiggle else {
            let kind = if short {
                PeekKind::TightSwing
            } else {
                PeekKind::WideSwing
            };
            return (kind, out);
        };
        // A jiggle ends when the player stops coming back in.
        let back_way = Strafe {
            way: strafe.way.map(|part| -part),
            ..strafe
        };
        (PeekKind::Jiggle, self.out_end(back, back_way))
    }

    fn fired_between(&self, from: usize, till: usize) -> bool {
        let (from, till) = (self.tick(from), self.tick(till));
        self.fired.iter().any(|tick| (from..=till).contains(tick))
    }

    fn peek(&self, kind: PeekKind, span: Span) -> Peek {
        Peek {
            round: self.round,
            player: self.player,
            kind,
            start: self.tick(span.start),
            out: self.tick(span.out),
            end: self.tick(span.end),
            units: span.units,
            shakes: 1,
            order: 0,
        }
    }

    /// The last still tick before the strafe at `at`, and whether the
    /// player had stood still there for a moment. A peek starts from a
    /// held spot, unless it follows a jiggle, which a short stop is enough
    /// for.
    fn start_before(&self, at: usize) -> Option<(usize, bool)> {
        let earliest = at.saturating_sub(PEEK_STILL_TICKS);
        let start = (earliest..at)
            .rev()
            .find(|tick| self.speed(*tick) <= PEEK_STILL_SPEED)?;
        let held = start
            .checked_sub(PEEK_STILL_TICKS)
            .is_some_and(|held| self.still_through(held, start + 1));
        Some((start, held))
    }

    /// The last tick still moving out.
    fn out_end(&self, at: usize, strafe: Strafe) -> usize {
        let going = |tick: usize| {
            self.can_peek(tick) && dot(self.velocity(tick), strafe.way) > PEEK_GOING_SPEED
        };
        let mut out = at;
        while out + 1 < self.len && going(out + 1) && out - at <= PEEK_MOST_OUT_TICKS {
            out += 1;
        }
        out
    }

    /// How far out the strafe went, if it was a peek: far enough, fast
    /// enough, short enough and with the crosshair kept on its angle.
    fn sideways(&self, strafe: Strafe, out: usize) -> Option<f32> {
        let units = self.along(strafe, out);
        let fastest = (strafe.start..=out)
            .map(|tick| dot(self.velocity(tick), strafe.way))
            .fold(0.0_f32, f32::max);
        let turn = turned(self.yaw(strafe.start), self.yaw(out));
        let peeked = units >= PEEK_LEAST_UNITS
            && fastest >= PEEK_TOP_SPEED
            && out - strafe.start <= PEEK_MOST_OUT_TICKS
            && turn <= PEEK_MOST_TURN_DEGREES;
        peeked.then_some(units)
    }

    /// How far out along the strafe the player is at `at`.
    fn along(&self, strafe: Strafe, at: usize) -> f32 {
        let ([x, y], [to_x, to_y]) = (self.spot(strafe.start), self.spot(at));
        dot([to_x - x, to_y - y], strafe.way)
    }

    /// The tick the player came back in, if they did in time.
    fn back_in(&self, strafe: Strafe, out: usize) -> Option<usize> {
        let reach = self.along(strafe, out) * PEEK_BACK_SHARE;
        let seconds = f64::from(self.limits.back_seconds);
        let within = (seconds * TICKS_PER_SECOND).round() as usize;
        let last = (out + within).min(self.len - 1);
        (out + 1..=last)
            .take_while(|tick| self.can_peek(*tick))
            .find(|tick| self.along(strafe, *tick) <= reach)
    }
}

#[derive(Clone, Copy)]
struct Found {
    peek: Option<Peek>,
    held: bool,
    strafe: Strafe,
    /// The tick furthest out.
    out: usize,
    next: usize,
}

fn follows_a_jiggle(last: &Peek, peek: &Peek) -> bool {
    last.kind == PeekKind::Jiggle
        && last.round == peek.round
        && last.player == peek.player
        && peek.start.0 - last.end.0 <= JIGGLE_CHAIN_TICKS
}

fn dot([x, y]: [f32; 2], [other_x, other_y]: [f32; 2]) -> f32 {
    x * other_x + y * other_y
}

fn turned(from: f32, to: f32) -> f32 {
    ((to - from + 180.0).rem_euclid(360.0) - 180.0).abs()
}

fn outcomes(peeks: &[Peek], model: &MatchModel) -> Vec<PeekOutcome> {
    peeks
        .iter()
        .enumerate()
        .map(|(index, peek)| {
            let next = peeks
                .get(index + 1)
                .filter(|next| next.round == peek.round && next.player == peek.player)
                .map(|next| next.start);
            outcome(peek, next, model)
        })
        .collect()
}

/// What came of a peek, up to the next peek of the same player at most, so
/// that one fight is never counted for two peeks.
fn outcome(peek: &Peek, next: Option<Tick>, model: &MatchModel) -> PeekOutcome {
    let till = |after: i32| {
        Tick(
            next.map_or(i32::MAX, |next| next.0 - 1)
                .min(peek.end.0 + after),
        )
    };
    let answer = peek.start..=till(PEEK_ANSWER_TICKS);
    let window = peek.start..=till(PEEK_FIGHT_TICKS);
    let team = team_of(&model.teams, peek.player);
    let in_round = |shot: &&Shot| shot.round == peek.round;
    let shots = || model.shots.iter().filter(in_round);
    let shot_at = shots().any(|shot| {
        shot.target == Some(peek.player)
            && is_enemy(&model.teams, team, shot.shooter)
            && answer.contains(&shot.tick)
    });
    let first_shot = shots().find(|shot| {
        shot.shooter == peek.player && shot.target.is_some() && window.contains(&shot.tick)
    });
    let fight = peek_fight(peek, &window, model);
    PeekOutcome {
        peek: *peek,
        shot_at,
        fight,
        stopped: first_shot.map(|shot| !shot.moving(ACCURATE_SPEED_SHARE)),
    }
}

fn peek_fight(
    peek: &Peek,
    window: &std::ops::RangeInclusive<Tick>,
    model: &MatchModel,
) -> Option<PeekFight> {
    let fight = model.engagements.iter().find(|fight| {
        fight.round == peek.round
            && window.contains(&fight.begins())
            && fight.sides(peek.player).is_some()
    })?;
    let (_, opponent) = fight.sides(peek.player)?;
    Some(PeekFight {
        end: fight_end(fight, peek.player),
        opponent: opponent.player,
        last: fight.last,
    })
}

fn is_enemy(teams: &[Team], team: Option<Team>, other: PlayerSlot) -> bool {
    team.is_some() && team_of(teams, other) != team
}

fn fight_end(fight: &Engagement, player: PlayerSlot) -> FightEnd {
    match fight.died {
        None => FightEnd::Open,
        Some(_) if fight.lost_by(player) => FightEnd::Lost,
        Some(_) => FightEnd::Won,
    }
}
