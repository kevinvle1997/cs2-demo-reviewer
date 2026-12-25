use crate::aim::{Aim, angle_off, eye};
use crate::constants::{
    CROSSHAIR_LEAD_TICKS, ENGAGEMENT_GAP_TICKS, SEEN_GAP_TICKS, SEEN_LOOK_BACK_TICKS,
};
use crate::facts::RoundTicks;
use crate::scoreboard::team_of;
use crate::shots::{AimRound, Shot, spot_at};
use crate::types::{PlayerSlot, Tick};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fighter {
    pub player: PlayerSlot,
    pub seen: Option<Tick>,
    pub crosshair_off: Option<f32>,
    pub first_shot: Option<Tick>,
    pub shots: u16,
    pub hits: u16,
    pub damage: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engagement {
    pub round: u16,
    pub order: u16,
    pub first: Tick,
    pub last: Tick,
    pub fighters: [Fighter; 2],
    pub died: Option<u8>,
}

impl Engagement {
    pub fn sides(&self, player: PlayerSlot) -> Option<(&Fighter, &Fighter)> {
        let [one, other] = &self.fighters;
        if one.player == player {
            return Some((one, other));
        }
        (other.player == player).then_some((other, one))
    }

    pub fn lost_by(&self, player: PlayerSlot) -> bool {
        self.died
            .is_some_and(|died| self.fighters[usize::from(died)].player == player)
    }

    pub fn begins(&self) -> Tick {
        let seen = self.fighters.iter().filter_map(|fighter| fighter.seen);
        seen.min().map_or(self.first, |seen| seen.min(self.first))
    }
}

pub(crate) fn round_engagements(input: &AimRound<'_>, shots: &[Shot]) -> Vec<Engagement> {
    let mut engagements: Vec<Engagement> = Vec::new();
    for shot in shots {
        let Some(target) = shot.target else {
            continue;
        };
        let open = open_between(&engagements, (shot.shooter, target), shot.tick);
        let at = open.unwrap_or_else(|| {
            engagements.push(new_engagement(shot, target, engagements.len()));
            engagements.len() - 1
        });
        count_shot(&mut engagements[at], shot);
    }
    end_with_deaths(&mut engagements, input);
    for engagement in &mut engagements {
        set_seen(engagement, input.ticks);
        set_crosshairs(engagement, input.ticks);
    }
    engagements
}

fn open_between(
    engagements: &[Engagement],
    pair: (PlayerSlot, PlayerSlot),
    tick: Tick,
) -> Option<usize> {
    let latest = engagements.iter().rposition(|engagement| {
        engagement
            .sides(pair.0)
            .is_some_and(|(_, other)| other.player == pair.1)
    })?;
    let engagement = &engagements[latest];
    let carries_on =
        engagement.died.is_none() && tick.0 - engagement.last.0 <= ENGAGEMENT_GAP_TICKS;
    carries_on.then_some(latest)
}

fn new_engagement(shot: &Shot, target: PlayerSlot, order: usize) -> Engagement {
    let fighter = |player| Fighter {
        player,
        seen: None,
        crosshair_off: None,
        first_shot: None,
        shots: 0,
        hits: 0,
        damage: 0,
    };
    Engagement {
        round: shot.round,
        order: u16::try_from(order).unwrap_or(u16::MAX),
        first: shot.tick,
        last: shot.tick,
        fighters: [fighter(shot.shooter), fighter(target)],
        died: None,
    }
}

fn count_shot(engagement: &mut Engagement, shot: &Shot) {
    engagement.last = engagement.last.max(shot.tick);
    let shooter = engagement
        .fighters
        .iter_mut()
        .find(|fighter| fighter.player == shot.shooter)
        .expect("the engagement was found or made by this shooter");
    shooter.first_shot.get_or_insert(shot.tick);
    shooter.shots += 1;
    if let Some(hit) = shot.hit {
        shooter.hits += 1;
        shooter.damage += hit.damage;
    }
}

fn end_with_deaths(engagements: &mut [Engagement], input: &AimRound<'_>) {
    for kill in input.kills {
        let team = team_of(input.teams, kill.victim);
        let killer = kill
            .attacker
            .filter(|attacker| team_of(input.teams, *attacker) != team);
        let open =
            killer.and_then(|killer| open_between(engagements, (killer, kill.victim), kill.tick));
        let Some(engagement) = open.and_then(|at| engagements.get_mut(at)) else {
            continue;
        };
        let died = engagement
            .fighters
            .iter()
            .position(|fighter| fighter.player == kill.victim)
            .expect("the engagement was found between the killer and this victim");
        engagement.died = Some(u8::try_from(died).expect("an engagement has two fighters"));
        engagement.last = engagement.last.max(kill.tick);
    }
}

fn set_seen(engagement: &mut Engagement, ticks: &RoundTicks) {
    let [one, other] = engagement.fighters;
    let first = engagement.first;
    engagement.fighters[0].seen = seen_since(ticks, (one.player, other.player), first);
    engagement.fighters[1].seen = seen_since(ticks, (other.player, one.player), first);
}

fn set_crosshairs(engagement: &mut Engagement, ticks: &RoundTicks) {
    let [one, other] = engagement.fighters;
    let before = Tick(engagement.first.0 - CROSSHAIR_LEAD_TICKS);
    engagement.fighters[0].crosshair_off = crosshair_off(ticks, (one.player, other.player), before);
    engagement.fighters[1].crosshair_off = crosshair_off(ticks, (other.player, one.player), before);
}

pub(crate) fn crosshair_off(
    ticks: &RoundTicks,
    pair: (PlayerSlot, PlayerSlot),
    tick: Tick,
) -> Option<f32> {
    let (aimer, aimed_at) = (ticks.row(pair.0, tick)?, ticks.row(pair.1, tick)?);
    let both_alive = ticks.alive[aimer] && ticks.alive[aimed_at];
    let view = Aim {
        pitch: ticks.pitch[aimer],
        yaw: ticks.yaw[aimer],
    };
    let from = eye(spot_at(ticks, aimer), ticks.duck[aimer]);
    let head = eye(spot_at(ticks, aimed_at), ticks.duck[aimed_at]);
    both_alive.then(|| angle_off(view, from, head))
}

fn seen_since(ticks: &RoundTicks, pair: (PlayerSlot, PlayerSlot), tick: Tick) -> Option<Tick> {
    let (watcher, watched) = pair;
    let on_radar = |at: i32| {
        let row = ticks.row(watched, Tick(at))?;
        let by = ticks.spotted_by.get(row)?;
        Some(by & 1_u16.checked_shl(u32::from(watcher.0))? != 0)
    };
    let mut since = None;
    let mut gap = 0;
    for at in (tick.0 - SEEN_LOOK_BACK_TICKS..=tick.0).rev() {
        match on_radar(at) {
            Some(true) => (since, gap) = (Some(Tick(at)), 0),
            Some(false) if gap < SEEN_GAP_TICKS => gap += 1,
            Some(false) | None => break,
        }
    }
    since
}
