use serde::{Deserialize, Serialize};

use crate::constants::TICKS_PER_SECOND;
use crate::event_facts::{EventFacts, PurchaseFact};
use crate::facts::{MatchFacts, PlayerFact, RoundFact, RoundTicks};
use crate::model::round_ticks;
use crate::round_view::of_round;
use crate::types::{PlayerSlot, Side, Team, Tick};
use crate::weapons::{WeaponClass, WeaponTable};

const BUY_SECONDS: f64 = 20.0;
/// A held gun is looked at every this many ticks: a gun is held for
/// seconds at a time, so a quarter second misses none worth counting.
const GEAR_STEP: usize = 16;
const FULL_BUY_RIFLES: usize = 4;
const FORCE_BUY_GUNS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Gear {
    pub round: u16,
    pub slot: PlayerSlot,
    pub side: Side,
    pub best: Option<WeaponClass>,
    pub spent: i32,
    pub armor: Option<u8>,
    pub rifle_bought: Option<String>,
}

impl Gear {
    fn has_rifle(&self) -> bool {
        matches!(self.best, Some(WeaponClass::Rifle | WeaponClass::Sniper))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Buy {
    Pistol,
    Eco,
    Force,
    Full,
}

pub fn is_pistol_round(round: u16) -> bool {
    round == 1 || round == 13
}

pub(crate) fn match_gear(facts: &MatchFacts, guns: &WeaponTable) -> Vec<Gear> {
    let mut gear = Vec::new();
    for round in &facts.rounds {
        let Some(ticks) = round_ticks(&facts.ticks, round.number) else {
            continue;
        };
        let what = RoundWhat {
            round,
            ticks,
            events: &facts.events,
        };
        gear.extend(round_gear(&what, (&facts.players, &facts.names, guns)));
    }
    gear
}

pub(crate) struct RoundWhat<'a> {
    pub(crate) round: &'a RoundFact,
    pub(crate) ticks: &'a RoundTicks,
    pub(crate) events: &'a EventFacts,
}

pub(crate) type Lookups<'a> = (&'a [PlayerFact], &'a [String], &'a WeaponTable);

pub(crate) fn round_gear(what: &RoundWhat<'_>, (players, names, guns): Lookups<'_>) -> Vec<Gear> {
    let number = what.round.number;
    let shown = RoundShown {
        names,
        guns,
        round: what.round,
        ticks: what.ticks,
        bought: real_purchases(of_round(&what.events.purchases, number, |buy| buy.round)),
    };
    let played = players
        .iter()
        .filter(|player| what.round.played(player.slot));
    played
        .map(|player| shown.gear_of(player.slot, player.team))
        .collect()
}

struct RoundShown<'a> {
    names: &'a [String],
    guns: &'a WeaponTable,
    round: &'a RoundFact,
    ticks: &'a RoundTicks,
    bought: Vec<&'a PurchaseFact>,
}

impl RoundShown<'_> {
    fn gear_of(&self, slot: PlayerSlot, team: Team) -> Gear {
        let spent = self
            .bought
            .iter()
            .filter(|buy| buy.buyer == slot)
            .map(|buy| i32::from(buy.cost))
            .sum();
        Gear {
            round: self.round.number,
            slot,
            side: self.round.side_of(team),
            best: self.best_gun(slot),
            spent,
            armor: self.armor_while_buying(slot),
            rifle_bought: self.rifle_bought(slot),
        }
    }

    fn best_gun(&self, slot: PlayerSlot) -> Option<WeaponClass> {
        let ticks = self.ticks;
        let from = self.round.freeze_end.0;
        let rows = (from..=self.round.end.0)
            .step_by(GEAR_STEP)
            .filter_map(|tick| ticks.row(slot, Tick(tick)));
        rows.filter(|row| ticks.alive.get(*row).copied().unwrap_or(false))
            .filter_map(|row| {
                let name = self.names.get(usize::from(*ticks.weapon.get(row)?))?;
                Some(self.guns.gun_shown(name)?.class)
            })
            .filter(|class| *class != WeaponClass::Pistol)
            .max_by_key(|class| class_rank(*class))
    }

    fn armor_while_buying(&self, slot: PlayerSlot) -> Option<u8> {
        let buy_ticks = (BUY_SECONDS * TICKS_PER_SECOND) as i32;
        let from = self.round.freeze_end.0;
        let to = (from + buy_ticks).min(self.round.end.0);
        let ticks = self.ticks;
        let rows = (from..=to)
            .step_by(GEAR_STEP)
            .filter_map(|tick| ticks.row(slot, Tick(tick)));
        rows.filter(|row| ticks.alive.get(*row).copied().unwrap_or(false))
            .filter_map(|row| ticks.armor.get(row).copied())
            .max()
    }

    fn rifle_bought(&self, slot: PlayerSlot) -> Option<String> {
        let is_rifle = |item: &str| {
            let gun = self.guns.gun_shown(item);
            gun.is_some_and(|gun| matches!(gun.class, WeaponClass::Rifle | WeaponClass::Sniper))
        };
        let mine = self
            .bought
            .iter()
            .filter(|buy| buy.buyer == slot && !buy.sold);
        mine.map(|buy| buy.item.as_str())
            .rfind(|item| is_rifle(item))
            .map(str::to_owned)
    }
}

pub(crate) fn real_purchases(round: &[PurchaseFact]) -> Vec<&PurchaseFact> {
    let mut kept: Vec<&PurchaseFact> = Vec::new();
    let mut at = 0;
    while let Some(first) = round.get(at) {
        let batch: Vec<&PurchaseFact> = round[at..]
            .iter()
            .take_while(|buy| buy.tick == first.tick && buy.buyer == first.buyer)
            .collect();
        at += batch.len();
        let bought_before = |buy: &&PurchaseFact| {
            kept.iter()
                .any(|known| known.buyer == buy.buyer && known.item == buy.item)
        };
        let a_repeat = batch.len() > 1 && batch.iter().all(bought_before);
        if !a_repeat {
            kept.extend(batch.into_iter().filter(|buy| !buy.sold));
        }
    }
    kept
}

fn class_rank(class: WeaponClass) -> u8 {
    match class {
        WeaponClass::Pistol => 0,
        WeaponClass::Shotgun => 1,
        WeaponClass::Smg => 2,
        WeaponClass::MachineGun => 3,
        WeaponClass::Rifle => 4,
        WeaponClass::Sniper => 5,
    }
}

pub fn team_buy(gear: &[Gear], round: u16, side: Side) -> Buy {
    if is_pistol_round(round) {
        return Buy::Pistol;
    }
    let team: Vec<&Gear> = gear
        .iter()
        .filter(|gear| gear.round == round && gear.side == side)
        .collect();
    let rifles = team.iter().filter(|gear| gear.has_rifle()).count();
    let guns = team.iter().filter(|gear| gear.best.is_some()).count();
    if rifles >= FULL_BUY_RIFLES {
        Buy::Full
    } else if guns >= FORCE_BUY_GUNS {
        Buy::Force
    } else {
        Buy::Eco
    }
}
