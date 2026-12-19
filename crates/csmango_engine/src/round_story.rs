//! What happened in a round, told in a few tags and sentences: each
//! side's buy, the opening kill, the plant, a clutch and how it ended.
//! It is worked out from the round's ticks when they are read, so an
//! open match needs nothing stored for it.

use std::collections::BTreeMap;

use crate::constants::TICKS_PER_SECOND;
use crate::decoded::BombMoment;
use crate::event_facts::{BombFact, Site};
use crate::facts::{KillFact, RoundFact, RoundTicks};
use crate::gear::{Buy, RoundWhat, round_gear, team_buy};
use crate::import::OpenMatch;
use crate::round_view::of_round;
use crate::types::{PlayerSlot, Side, Tick};
use crate::weapons::WeaponTable;
use crate::words::{Message, Words};

/// A round's story, as facts.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundStory {
    pub round: u16,
    pub winner: Side,
    /// The game's own name for why the round ended.
    pub reason: String,
    pub t_buy: Buy,
    pub ct_buy: Buy,
    pub opening: Option<Opening>,
    pub plant: Option<Plant>,
    /// Who defused the bomb, when it was defused.
    pub defuser: Option<PlayerSlot>,
    pub clutch: Option<Clutch>,
}

/// The round's first kill of an enemy.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub killer: PlayerSlot,
    pub victim: PlayerSlot,
    pub side: Side,
    /// The name the game shows for the gun, when it was a gun.
    pub weapon: Option<String>,
    /// From the end of the freeze time.
    pub seconds: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plant {
    pub player: Option<PlayerSlot>,
    pub site: Option<Site>,
    pub seconds: u32,
}

/// The winning side's last player alive, and how many enemies were left
/// when they were left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clutch {
    pub player: PlayerSlot,
    pub against: u8,
}

/// The story of the round whose ticks these are. `None` when the match
/// has no such round.
pub fn round_story(open: &OpenMatch, ticks: &RoundTicks, guns: &WeaponTable) -> Option<RoundStory> {
    let round = open
        .rounds
        .iter()
        .find(|round| round.number == ticks.round)?;
    let what = RoundWhat {
        round,
        ticks,
        events: &open.events,
    };
    let gear = round_gear(&what, (&open.players, &open.names, guns));
    let kills = in_time(
        of_round(&open.kills, round.number, |kill| kill.round),
        round,
    );
    let bomb = of_round(&open.events.bomb, round.number, |fact| fact.round);
    Some(RoundStory {
        round: round.number,
        winner: round.winner,
        reason: round.reason.clone(),
        t_buy: team_buy(&gear, round.number, Side::T),
        ct_buy: team_buy(&gear, round.number, Side::Ct),
        opening: opening(open, (round, &kills), guns),
        plant: plant(bomb, round),
        defuser: bomb
            .iter()
            .find(|fact| fact.moment == BombMoment::Defused)
            .and_then(|fact| fact.player),
        clutch: clutch(open, round, &kills),
    })
}

/// The kills before the round was decided, in order.
fn in_time<'a>(kills: &'a [KillFact], round: &RoundFact) -> Vec<&'a KillFact> {
    kills.iter().filter(|kill| kill.tick <= round.end).collect()
}

fn seconds_in(round: &RoundFact, tick: Tick) -> u32 {
    let ticks = f64::from((tick.0 - round.freeze_end.0).max(0));
    (ticks / TICKS_PER_SECOND) as u32
}

fn side_of(open: &OpenMatch, round: &RoundFact, slot: PlayerSlot) -> Option<Side> {
    let player = open.players.iter().find(|player| player.slot == slot)?;
    Some(round.side_of(player.team))
}

fn opening(
    open: &OpenMatch,
    (round, kills): (&RoundFact, &[&KillFact]),
    guns: &WeaponTable,
) -> Option<Opening> {
    kills.iter().find_map(|kill| {
        let killer = kill.attacker?;
        let side = side_of(open, round, killer)?;
        let enemy = side_of(open, round, kill.victim)? != side;
        enemy.then(|| Opening {
            killer,
            victim: kill.victim,
            side,
            weapon: guns.shown_name(&kill.weapon).map(str::to_owned),
            seconds: seconds_in(round, kill.tick),
        })
    })
}

fn plant(bomb: &[BombFact], round: &RoundFact) -> Option<Plant> {
    let planted = bomb
        .iter()
        .find(|fact| fact.moment == BombMoment::Planted)?;
    Some(Plant {
        player: planted.player,
        site: planted.site,
        seconds: seconds_in(round, planted.tick),
    })
}

/// The first moment the winners were down to one player with enemies
/// still alive.
fn clutch(open: &OpenMatch, round: &RoundFact, kills: &[&KillFact]) -> Option<Clutch> {
    let mut alive: BTreeMap<PlayerSlot, Side> = open
        .players
        .iter()
        .filter(|player| round.played(player.slot))
        .map(|player| (player.slot, round.side_of(player.team)))
        .collect();
    let count = |alive: &BTreeMap<PlayerSlot, Side>, side: Side| {
        alive.values().filter(|on| **on == side).count()
    };
    let loser = match round.winner {
        Side::T => Side::Ct,
        Side::Ct => Side::T,
    };
    for kill in kills {
        alive.remove(&kill.victim);
        let enemies = count(&alive, loser);
        if count(&alive, round.winner) == 1 && enemies >= 1 {
            let last = alive.iter().find(|(_, on)| **on == round.winner)?;
            return Some(Clutch {
                player: *last.0,
                against: u8::try_from(enemies).unwrap_or(u8::MAX),
            });
        }
    }
    None
}

/// A round's story in words: short tags, then a few sentences.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoryLines {
    pub tags: Vec<String>,
    pub sentences: Vec<String>,
}

/// What tells a story: the words, and the match for the players' names.
struct Teller<'a> {
    words: &'a Words,
    open: &'a OpenMatch,
    lines: StoryLines,
}

impl Teller<'_> {
    fn say(&self, key: &str, facts: &[(&str, &str)]) -> String {
        let facts = facts
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        self.words.sentence(&Message {
            key: key.to_owned(),
            facts: facts.collect(),
        })
    }

    fn tag(&mut self, key: &str, facts: &[(&str, &str)]) {
        let tag = self.say(key, facts);
        self.lines.tags.push(tag);
    }

    fn sentence(&mut self, key: &str, facts: &[(&str, &str)]) {
        let sentence = self.say(key, facts);
        self.lines.sentences.push(sentence);
    }

    fn name(&self, slot: PlayerSlot) -> String {
        let player = self.open.players.iter().find(|player| player.slot == slot);
        player.map_or_else(
            || format!("player {}", slot.0 + 1),
            |player| player.name.clone(),
        )
    }
}

/// Tells a round's story in `words`.
pub fn story_lines(story: &RoundStory, open: &OpenMatch, words: &Words) -> StoryLines {
    let mut teller = Teller {
        words,
        open,
        lines: StoryLines::default(),
    };
    buy_lines(story, &mut teller);
    opening_lines(story, &mut teller);
    plant_lines(story, &mut teller);
    if let Some(clutch) = story.clutch {
        let against = clutch.against.to_string();
        teller.tag("tag_clutch", &[("count", &against)]);
        let player = teller.name(clutch.player);
        teller.sentence("story_clutch", &[("player", &player), ("count", &against)]);
    }
    end_lines(story, &mut teller);
    teller.lines
}

fn buy_lines(story: &RoundStory, teller: &mut Teller<'_>) {
    if story.t_buy == Buy::Pistol && story.ct_buy == Buy::Pistol {
        teller.tag("tag_pistol", &[]);
        teller.sentence("story_pistol", &[]);
        return;
    }
    for (side, buy) in [(Side::T, story.t_buy), (Side::Ct, story.ct_buy)] {
        let buy = teller.say(&buy_key(buy, "tag_buy"), &[]);
        teller.tag("tag_side_buy", &[("side", side_short(side)), ("buy", &buy)]);
    }
    let t_buy = teller.say(&buy_key(story.t_buy, "story_buy"), &[]);
    let ct_buy = teller.say(&buy_key(story.ct_buy, "story_buy"), &[]);
    teller.sentence("story_buys", &[("t_buy", &t_buy), ("ct_buy", &ct_buy)]);
}

fn opening_lines(story: &RoundStory, teller: &mut Teller<'_>) {
    let Some(opening) = &story.opening else {
        return;
    };
    teller.tag("tag_opening", &[("side", side_short(opening.side))]);
    let (killer, victim) = (teller.name(opening.killer), teller.name(opening.victim));
    let clock = clock(opening.seconds);
    let mut facts = vec![
        ("killer", killer.as_str()),
        ("victim", victim.as_str()),
        ("clock", clock.as_str()),
    ];
    match &opening.weapon {
        Some(weapon) => {
            facts.push(("weapon", weapon));
            teller.sentence("story_opening", &facts);
        }
        None => teller.sentence("story_opening_no_gun", &facts),
    }
}

fn plant_lines(story: &RoundStory, teller: &mut Teller<'_>) {
    let Some(plant) = story.plant else {
        return;
    };
    let site = plant.site.map(|site| match site {
        Site::A => "A",
        Site::B => "B",
    });
    let clock = clock(plant.seconds);
    match (site, plant.player) {
        (Some(site), Some(planter)) => {
            teller.tag("tag_planted", &[("site", site)]);
            let planter = teller.name(planter);
            teller.sentence(
                "story_planted",
                &[("player", &planter), ("site", site), ("clock", &clock)],
            );
        }
        (None, _) | (_, None) => {
            teller.tag("tag_planted_somewhere", &[]);
            teller.sentence("story_planted_somewhere", &[("clock", &clock)]);
        }
    }
}

/// The game's names for why a round ended, that a story tells apart.
const ENDS: [(&str, Option<&str>); 4] = [
    ("t_killed", None),
    ("ct_killed", None),
    ("bomb_exploded", Some("tag_exploded")),
    ("time_ran_out", Some("tag_on_time")),
];

fn end_lines(story: &RoundStory, teller: &mut Teller<'_>) {
    if story.reason == "bomb_defused" {
        teller.tag("tag_defused", &[]);
        match story.defuser {
            Some(player) => {
                let player = teller.name(player);
                teller.sentence("story_end_defused_by", &[("player", &player)]);
            }
            None => teller.sentence("story_end_defused", &[]),
        }
        return;
    }
    let known = ENDS.iter().find(|(reason, _)| *reason == story.reason);
    let Some((reason, tag)) = known else {
        let winner = match story.winner {
            Side::T => "terrorists",
            Side::Ct => "counter-terrorists",
        };
        teller.sentence("story_end_other", &[("side", winner)]);
        return;
    };
    if let Some(tag) = tag {
        teller.tag(tag, &[]);
    }
    teller.sentence(&format!("story_end_{reason}"), &[]);
}

fn buy_key(buy: Buy, prefix: &str) -> String {
    let name = match buy {
        Buy::Pistol => "pistol",
        Buy::Eco => "eco",
        Buy::Force => "force",
        Buy::Full => "full",
    };
    format!("{prefix}_{name}")
}

fn side_short(side: Side) -> &'static str {
    match side {
        Side::T => "T",
        Side::Ct => "CT",
    }
}

fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
