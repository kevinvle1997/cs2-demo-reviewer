use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::constants::{
    CLIP_AFTER_DEATH_MILLIS, CLIP_BEFORE_DUEL_MILLIS, CLIP_FRAMES_PER_SECOND,
    CLIP_LEAST_BEFORE_TICKS, CLIP_LEAST_FRAMES_PER_SECOND, CLIP_LEAST_IDLE_MINUTES,
    CLIP_LENGTH_GRAIN_MILLIS, CLIP_MERGE_GAP_TICKS, CLIP_MOST_AFTER_DEATH_MILLIS,
    CLIP_MOST_BEFORE_DUEL_MILLIS, CLIP_MOST_BEFORE_TICKS, CLIP_MOST_FRAMES_PER_SECOND,
    CLIP_MOST_IDLE_MINUTES, TICKS_PER_SECOND,
};
use crate::facts::RoundFact;
use crate::finding::{Finding, Flag};
use crate::model::{Death, MatchModel};
use crate::peeks::PeekOutcome;
use crate::review::aim_ask;
use crate::types::{MatchId, PlayerSlot, Tick};
use crate::video::PlayerSpeed;
use crate::words::{Message, Words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    Death,
    Flag(Flag),
    /// The player's peeks that began a fight.
    Peek,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipTrigger {
    pub key: &'static str,
    pub follows: TriggerSource,
}

pub static TRIGGERS: &[ClipTrigger] = &[
    ClipTrigger {
        key: "death",
        follows: TriggerSource::Death,
    },
    ClipTrigger {
        key: "whiffed_duel",
        follows: TriggerSource::Flag(Flag::WhiffedDuel),
    },
    ClipTrigger {
        key: "peek",
        follows: TriggerSource::Peek,
    },
];

/// A trigger's name, as Settings lists it.
pub fn trigger_name(trigger: &ClipTrigger, words: &Words) -> String {
    words.sentence(&Message {
        key: format!("clip_trigger_{}", trigger.key),
        facts: BTreeMap::new(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipSettings {
    pub before_duel_millis: u32,
    pub after_death_millis: u32,
    pub frames_per_second: u16,
    pub killer_view: bool,
    pub triggers_off: Vec<String>,
    pub hlae_folder: Option<String>,
    pub game_folder: Option<String>,
    pub record_by_itself: bool,
    pub idle_minutes: u16,
    pub fill_wide: bool,
    /// Clips older than this many days are deleted by themselves; 0 keeps
    /// them until the user deletes them.
    pub delete_after_days: u16,
    /// The oldest clips are deleted by themselves to stay under this many
    /// GB; 0 sets no limit.
    pub keep_at_most_gb: u16,
    /// At the end of a death's clips on Deaths, the next death's play.
    pub play_next: bool,
    /// A clip opens full screen, not beside the replay.
    pub open_full: bool,
    /// The speed a clip opens at.
    pub start_speed: PlayerSpeed,
    /// The most moments one match records, the ones more triggers asked
    /// for first; 0 sets no limit.
    pub most_moments: u16,
}

/// "Never" and the ages Settings offers, in days.
pub const DELETE_AFTER_DAYS_CHOICES: [u16; 4] = [0, 30, 60, 90];
/// "No limit" and the counts Settings offers. A match of 24 rounds has
/// at most 24 of my deaths, so 40 holds nearly any match with its flags.
pub const MOST_MOMENTS_CHOICES: [u16; 4] = [0, 10, 20, 40];
/// "No limit" and the sizes Settings offers, in GB.
pub const KEEP_AT_MOST_GB_CHOICES: [u16; 5] = [0, 5, 10, 25, 50];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipSwitch {
    RecordByItself,
    FillWide,
    KillerView,
    PlayNext,
    OpenFull,
}

/// The two folders a person can point the recorder at, when the ones it
/// finds by itself are not the ones to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipFolder {
    Hlae,
    Game,
}

/// One change to the clip settings, as made in Settings > Clips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipChange {
    Switch(ClipSwitch, bool),
    /// A clip length in milliseconds; more than can be set is cut to the most.
    Length(ClipLength, u32),
    FramesPerSecond(u16),
    /// Whether the moments of the trigger with this key are clipped.
    Trigger {
        key: &'static str,
        on: bool,
    },
    IdleMinutes(u16),
    /// `None` goes back to the folder the recorder finds by itself.
    Folder(ClipFolder, Option<String>),
    DeleteAfterDays(u16),
    KeepAtMostGb(u16),
    StartSpeed(PlayerSpeed),
    MostMoments(u16),
}

impl ClipSettings {
    pub fn change(&mut self, change: ClipChange) {
        match change {
            ClipChange::Switch(switch, on) => self.switch(switch, on),
            ClipChange::Length(length, millis) => self.set_length(length, millis),
            ClipChange::FramesPerSecond(frames) => {
                self.frames_per_second =
                    frames.clamp(CLIP_LEAST_FRAMES_PER_SECOND, CLIP_MOST_FRAMES_PER_SECOND);
            }
            ClipChange::Trigger { key, on } => self.set_trigger(key, on),
            ClipChange::IdleMinutes(minutes) => {
                self.idle_minutes = minutes.clamp(CLIP_LEAST_IDLE_MINUTES, CLIP_MOST_IDLE_MINUTES);
            }
            ClipChange::Folder(folder, place) => *self.folder_mut(folder) = place,
            ClipChange::DeleteAfterDays(days) => self.delete_after_days = days,
            ClipChange::KeepAtMostGb(gb) => self.keep_at_most_gb = gb,
            ClipChange::StartSpeed(speed) => self.start_speed = speed,
            ClipChange::MostMoments(most) => self.most_moments = most,
        }
    }

    pub fn switch(&mut self, switch: ClipSwitch, on: bool) {
        let kept = match switch {
            ClipSwitch::RecordByItself => &mut self.record_by_itself,
            ClipSwitch::FillWide => &mut self.fill_wide,
            ClipSwitch::KillerView => &mut self.killer_view,
            ClipSwitch::PlayNext => &mut self.play_next,
            ClipSwitch::OpenFull => &mut self.open_full,
        };
        *kept = on;
    }

    pub fn is_on(&self, switch: ClipSwitch) -> bool {
        match switch {
            ClipSwitch::RecordByItself => self.record_by_itself,
            ClipSwitch::FillWide => self.fill_wide,
            ClipSwitch::KillerView => self.killer_view,
            ClipSwitch::PlayNext => self.play_next,
            ClipSwitch::OpenFull => self.open_full,
        }
    }

    pub fn clips_trigger(&self, key: &str) -> bool {
        !self.triggers_off.iter().any(|off| off == key)
    }

    fn set_trigger(&mut self, key: &str, on: bool) {
        self.triggers_off.retain(|off| off != key);
        if !on {
            self.triggers_off.push(key.to_owned());
            self.triggers_off.sort_unstable();
        }
    }

    pub fn folder(&self, folder: ClipFolder) -> Option<&str> {
        match folder {
            ClipFolder::Hlae => self.hlae_folder.as_deref(),
            ClipFolder::Game => self.game_folder.as_deref(),
        }
    }

    fn folder_mut(&mut self, folder: ClipFolder) -> &mut Option<String> {
        match folder {
            ClipFolder::Hlae => &mut self.hlae_folder,
            ClipFolder::Game => &mut self.game_folder,
        }
    }

    pub fn length(&self, length: ClipLength) -> u32 {
        match length {
            ClipLength::BeforeFight => self.before_duel_millis,
            ClipLength::AfterDeath => self.after_death_millis,
        }
    }

    /// The numbers brought within what can be set, as typing them would:
    /// settings.json can be changed by hand, and HLAE takes what it is given.
    pub(crate) fn within_bounds(self) -> Self {
        let frames = CLIP_LEAST_FRAMES_PER_SECOND..=CLIP_MOST_FRAMES_PER_SECOND;
        let idle = CLIP_LEAST_IDLE_MINUTES..=CLIP_MOST_IDLE_MINUTES;
        Self {
            before_duel_millis: self.before_duel_millis.min(CLIP_MOST_BEFORE_DUEL_MILLIS),
            after_death_millis: self.after_death_millis.min(CLIP_MOST_AFTER_DEATH_MILLIS),
            frames_per_second: self.frames_per_second.clamp(*frames.start(), *frames.end()),
            idle_minutes: self.idle_minutes.clamp(*idle.start(), *idle.end()),
            ..self
        }
    }

    /// Keeps a length within what can be set; more is cut to the most.
    pub fn set_length(&mut self, length: ClipLength, millis: u32) {
        let kept = match length {
            ClipLength::BeforeFight => &mut self.before_duel_millis,
            ClipLength::AfterDeath => &mut self.after_death_millis,
        };
        *kept = millis.min(length.most_millis());
    }
}

/// The two parts of a clip's length a person sets, in Settings > Clips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipLength {
    /// How long before the fight begins a clip starts. Whatever it says, a
    /// clip starts 4 to 12 seconds before the death.
    BeforeFight,
    /// How long a clip runs past the death.
    AfterDeath,
}

impl ClipLength {
    pub fn most_millis(self) -> u32 {
        match self {
            Self::BeforeFight => CLIP_MOST_BEFORE_DUEL_MILLIS,
            Self::AfterDeath => CLIP_MOST_AFTER_DEATH_MILLIS,
        }
    }
}

/// Seconds as typed, such as "3", "2.5" or "1,5", in milliseconds to the
/// tenth of a second. Anything that is not a number of seconds, or is below
/// zero, is `None`.
pub fn millis_typed(text: &str) -> Option<u32> {
    let seconds: f64 = text.trim().replace(',', ".").parse().ok()?;
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let grain = f64::from(CLIP_LENGTH_GRAIN_MILLIS);
    let millis = (seconds * 1000.0 / grain).round() * grain;
    Some(millis.min(f64::from(u32::MAX)) as u32)
}

/// Milliseconds as seconds for the box: "3", "2.5".
pub fn seconds_shown(millis: u32) -> String {
    let grain = CLIP_LENGTH_GRAIN_MILLIS;
    let tenths = millis.saturating_add(grain / 2) / grain;
    match tenths % 10 {
        0 => format!("{}", tenths / 10),
        tenth => format!("{}.{tenth}", tenths / 10),
    }
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self {
            before_duel_millis: CLIP_BEFORE_DUEL_MILLIS,
            after_death_millis: CLIP_AFTER_DEATH_MILLIS,
            frames_per_second: CLIP_FRAMES_PER_SECOND,
            killer_view: true,
            triggers_off: Vec::new(),
            hlae_folder: None,
            game_folder: None,
            record_by_itself: true,
            idle_minutes: 5,
            fill_wide: true,
            delete_after_days: 0,
            keep_at_most_gb: 0,
            play_next: true,
            open_full: false,
            start_speed: PlayerSpeed::Normal,
            most_moments: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipView {
    Own,
    Killer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipAnchor {
    Kill(u16),
    Event(u16),
    /// A peek, by its order among the player's peeks of the round.
    Peek(u16),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipRequest {
    pub round: u16,
    pub anchor: ClipAnchor,
    pub subject: PlayerSlot,
    pub view: ClipView,
    pub viewer: PlayerSlot,
    pub first: Tick,
    pub last: Tick,
    pub moment: Tick,
    /// Why the clip was asked for. A recorder does not read it, so a run
    /// written down does not hold it.
    #[serde(skip)]
    pub triggers: Vec<&'static str>,
}

impl ClipRequest {
    pub fn seconds(&self) -> f64 {
        f64::from(self.last.0 - self.first.0) / TICKS_PER_SECOND
    }

    pub fn frames(&self, frames_per_second: u16) -> u32 {
        let frames = self.seconds() * f64::from(frames_per_second);
        frames.round().max(0.0) as u32
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordingPlan {
    pub clips: Vec<ClipRequest>,
}

pub struct ClipInput<'a> {
    pub model: &'a MatchModel,
    pub rounds: &'a [RoundFact],
    pub findings: &'a [Finding],
    /// The match's peeks, read with the tuned limits (`peek_limits`).
    pub peeks: &'a [PeekOutcome],
    pub subject: PlayerSlot,
    pub settings: &'a ClipSettings,
}

#[derive(Clone, Debug)]
struct Moment {
    round: u16,
    anchor: ClipAnchor,
    opponent: Option<PlayerSlot>,
    begins: Tick,
    at: Tick,
    trigger: &'static str,
}

struct Cut {
    own: ClipRequest,
    opponent: Option<PlayerSlot>,
}

pub fn plan_clips(input: &ClipInput<'_>) -> RecordingPlan {
    let is_on = |trigger: &&ClipTrigger| input.settings.clips_trigger(trigger.key);
    let mut cuts: Vec<Cut> = Vec::new();
    for trigger in TRIGGERS.iter().filter(is_on) {
        for moment in moments(trigger, input) {
            let cut = cut(&moment, input);
            match cuts.iter_mut().find(|planned| joins(planned, &cut)) {
                Some(planned) => join(&mut planned.own, &cut.own),
                None => cuts.push(cut),
            }
        }
    }
    keep_most_asked(&mut cuts, usize::from(input.settings.most_moments));
    cuts.sort_by_key(|cut| (cut.own.first, cut.own.round));
    let clips = cuts
        .iter()
        .flat_map(|cut| views(cut, input.settings))
        .collect();
    RecordingPlan { clips }
}

/// Cuts down to `most` moments, keeping those more triggers asked for and,
/// among equals, the earlier; 0 keeps them all.
fn keep_most_asked(cuts: &mut Vec<Cut>, most: usize) {
    if most == 0 || cuts.len() <= most {
        return;
    }
    cuts.sort_by_key(|cut| {
        (
            Reverse(cut.own.triggers.len()),
            cut.own.first,
            cut.own.round,
        )
    });
    cuts.truncate(most);
}

fn moments(trigger: &ClipTrigger, input: &ClipInput<'_>) -> Vec<Moment> {
    match trigger.follows {
        TriggerSource::Death => {
            let theirs = |death: &&Death| death.victim == input.subject;
            let moment = |death: &Death| death_moment(death, trigger.key, input.model);
            input
                .model
                .deaths
                .iter()
                .filter(theirs)
                .map(moment)
                .collect()
        }
        TriggerSource::Flag(flag) => {
            let theirs =
                |finding: &&Finding| finding.flag == flag && finding.player == input.subject;
            let moment = |finding: &Finding| flag_moment(finding, trigger.key, input.model);
            input.findings.iter().filter(theirs).map(moment).collect()
        }
        TriggerSource::Peek => {
            let theirs = |found: &&PeekOutcome| found.peek.player == input.subject;
            let moment = |found: &PeekOutcome| peek_moment(found, trigger.key);
            input
                .peeks
                .iter()
                .filter(theirs)
                .filter_map(moment)
                .collect()
        }
    }
}

/// A peek's moment, for a peek that began a fight: from the peek to the
/// fight's last bullet or death. A peek that ends in the player's death
/// shares the death's recording, as their cuts touch.
fn peek_moment(found: &PeekOutcome, trigger: &'static str) -> Option<Moment> {
    let fight = found.fight?;
    Some(Moment {
        round: found.peek.round,
        anchor: ClipAnchor::Peek(found.peek.order),
        opponent: Some(fight.opponent),
        begins: found.peek.start,
        at: fight.last.max(found.peek.end),
        trigger,
    })
}

fn death_moment(death: &Death, trigger: &'static str, model: &MatchModel) -> Moment {
    let lost = model.lost_duels().find(|duel| duel.death == death);
    Moment {
        round: death.round,
        anchor: ClipAnchor::Kill(death.order),
        opponent: death.killer,
        begins: lost.map_or(death.tick, |duel| duel.engagement.begins()),
        at: death.tick,
        trigger,
    }
}

/// A flag's moment. When the flag sits on the player's death, the clip is
/// that death's, so that the two triggers share one recording.
fn flag_moment(finding: &Finding, trigger: &'static str, model: &MatchModel) -> Moment {
    let opponent = aim_ask(finding).and_then(|ask| ask.opponent);
    let fight = model.engagements.iter().find(|fight| {
        fight.round == finding.round
            && fight.sides(finding.player).is_some()
            && (fight.begins()..=fight.last).contains(&finding.tick)
    });
    let death = model.deaths.iter().find(|death| {
        death.round == finding.round
            && death.victim == finding.player
            && fight.is_some_and(|fight| fight.lost_by(finding.player))
    });
    Moment {
        round: finding.round,
        anchor: death.map_or(ClipAnchor::Event(finding.event), |death| {
            ClipAnchor::Kill(death.order)
        }),
        opponent: death.map_or(opponent, |death| death.killer),
        begins: fight.map_or(finding.tick, |fight| fight.begins()),
        at: death.map_or(finding.tick, |death| death.tick),
        trigger,
    }
}

fn ticks_of(millis: u32) -> i32 {
    (f64::from(millis) / 1000.0 * TICKS_PER_SECOND).round() as i32
}

fn cut(moment: &Moment, input: &ClipInput<'_>) -> Cut {
    let settings = input.settings;
    let wanted = moment.begins.0 - ticks_of(settings.before_duel_millis);
    let first = wanted
        .min(moment.at.0 - CLIP_LEAST_BEFORE_TICKS)
        .max(moment.at.0 - CLIP_MOST_BEFORE_TICKS);
    let last = moment.at.0 + ticks_of(settings.after_death_millis);
    let round = input
        .rounds
        .iter()
        .find(|round| round.number == moment.round);
    let (start, end) = round.map_or((first, last), |round| (round.start.0, round.last.0));
    let own = ClipRequest {
        round: moment.round,
        anchor: moment.anchor,
        subject: input.subject,
        view: ClipView::Own,
        viewer: input.subject,
        first: Tick(first.max(start)),
        last: Tick(last.min(end).max(moment.at.0)),
        moment: moment.at,
        triggers: vec![moment.trigger],
    };
    Cut {
        own,
        opponent: moment.opponent,
    }
}

fn joins(planned: &Cut, cut: &Cut) -> bool {
    let (old, new) = (&planned.own, &cut.own);
    let same_fight = old.round == new.round && planned.opponent == cut.opponent;
    let touch = new.first.0 <= old.last.0 + CLIP_MERGE_GAP_TICKS
        && old.first.0 <= new.last.0 + CLIP_MERGE_GAP_TICKS;
    same_fight && touch
}

fn join(planned: &mut ClipRequest, cut: &ClipRequest) {
    planned.first = planned.first.min(cut.first);
    planned.last = planned.last.max(cut.last);
    let gives_way = match planned.anchor {
        ClipAnchor::Event(_) => true,
        ClipAnchor::Kill(_) | ClipAnchor::Peek(_) => false,
    };
    if gives_way {
        planned.anchor = cut.anchor;
        planned.moment = cut.moment;
    }
    for trigger in &cut.triggers {
        if !planned.triggers.contains(trigger) {
            planned.triggers.push(trigger);
        }
    }
}

fn views(cut: &Cut, settings: &ClipSettings) -> Vec<ClipRequest> {
    let killer = cut.opponent.filter(|_| settings.killer_view);
    let theirs = killer.map(|killer| ClipRequest {
        view: ClipView::Killer,
        viewer: killer,
        ..cut.own.clone()
    });
    std::iter::once(cut.own.clone()).chain(theirs).collect()
}

fn view_key(view: ClipView) -> &'static str {
    match view {
        ClipView::Own => "own",
        ClipView::Killer => "killer",
    }
}

pub fn clip_stem(match_id: MatchId, clip: &ClipRequest) -> String {
    let anchor = match clip.anchor {
        ClipAnchor::Kill(order) => format!("k{order}"),
        ClipAnchor::Event(event) => format!("e{event}"),
        ClipAnchor::Peek(order) => format!("q{order}"),
    };
    let hex = match_id.hex();
    let short = &hex[..16];
    format!(
        "{short}_p{}_r{:02}_{anchor}_{}",
        clip.subject.0,
        clip.round,
        view_key(clip.view)
    )
}
