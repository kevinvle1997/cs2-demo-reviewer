//! Clips: which moments of a match are recorded in the game, from whose
//! eyes, and from which tick to which. The trigger list says what is
//! recorded without being asked; the planner turns a match's deaths and
//! flags into clip requests. Recording itself is the recorder's work.

use serde::{Deserialize, Serialize};

use crate::aim_view::aim_ask;
use crate::constants::{
    CLIP_AFTER_DEATH_MILLIS, CLIP_BEFORE_DUEL_MILLIS, CLIP_FRAMES_PER_SECOND,
    CLIP_LEAST_BEFORE_TICKS, CLIP_MERGE_GAP_TICKS, CLIP_MOST_BEFORE_TICKS, TICKS_PER_SECOND,
};
use crate::facts::RoundFact;
use crate::finding::{Finding, Flag};
use crate::model::{Death, MatchModel};
use crate::types::{MatchId, PlayerSlot, Tick};

/// What a trigger follows: every death of the player, or one flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    Death,
    Flag(Flag),
}

/// One kind of moment that is recorded without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipTrigger {
    /// Stable: settings and clip files name a trigger by it.
    pub key: &'static str,
    pub follows: TriggerSource,
}

/// Every automatic trigger, one line each. A new one is a line here and
/// its name in the words file.
pub static TRIGGERS: &[ClipTrigger] = &[
    ClipTrigger {
        key: "death",
        follows: TriggerSource::Death,
    },
    ClipTrigger {
        key: "whiffed_duel",
        follows: TriggerSource::Flag(Flag::WhiffedDuel),
    },
];

/// How clips are cut and recorded. Part of the settings file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipSettings {
    /// How long before its duel begins a clip starts.
    pub before_duel_millis: u32,
    /// How long past the death a clip runs.
    pub after_death_millis: u32,
    pub frames_per_second: u16,
    /// Whether each moment is recorded a second time from the eyes of
    /// the player who won it.
    pub killer_view: bool,
    /// The triggers switched off, by key.
    pub triggers_off: Vec<String>,
    /// Where HLAE is, when it is not where its installer puts it: its
    /// folder or the program itself.
    pub hlae_folder: Option<String>,
    /// Where CS2 is, when Steam's own list of libraries does not lead to
    /// it: the folder of `cs2.exe` or the program itself.
    pub game_folder: Option<String>,
    /// Whether an imported match's clips are recorded by themselves, once
    /// CS2 is closed and the PC has been left alone.
    pub record_by_itself: bool,
    /// How long the PC must go without a key press or a mouse move first.
    pub idle_minutes: u16,
    /// Whether each recorded clip is made to fill 16:9 afterwards: black
    /// bars cut away and a 4:3 picture widened, as a stretched game looks
    /// on a wide screen. The recording holds only what the game drew.
    pub fill_wide: bool,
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
        }
    }
}

/// Whose eyes a clip looks through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipView {
    /// The player the clip is about.
    Own,
    /// The player who killed them.
    Killer,
}

/// What a clip hangs on in its round: a kill's place among the round's
/// kills, or else a flag's event. Never a tick, which a re-decode moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipAnchor {
    Kill(u16),
    Event(u16),
}

/// One recording to make: these ticks, through this player's eyes.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipRequest {
    pub round: u16,
    pub anchor: ClipAnchor,
    /// Whom the clip is about.
    pub subject: PlayerSlot,
    pub view: ClipView,
    /// Whose eyes it looks through.
    pub viewer: PlayerSlot,
    /// The first and last tick kept.
    pub first: Tick,
    pub last: Tick,
    /// The death or flag the clip is about, for the replay to go to.
    pub moment: Tick,
    /// The triggers that asked for it, by key.
    pub triggers: Vec<&'static str>,
}

impl ClipRequest {
    pub fn seconds(&self) -> f64 {
        f64::from(self.last.0 - self.first.0) / TICKS_PER_SECOND
    }

    /// The frames a whole recording of it holds.
    pub fn frames(&self, frames_per_second: u16) -> u32 {
        let frames = self.seconds() * f64::from(frames_per_second);
        frames.round().max(0.0) as u32
    }
}

/// Every clip of one match for one player, in the order of their first
/// ticks, a player's own view before the killer's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordingPlan {
    pub clips: Vec<ClipRequest>,
}

pub struct ClipInput<'a> {
    pub model: &'a MatchModel,
    pub rounds: &'a [RoundFact],
    pub findings: &'a [Finding],
    /// Whose clips to plan.
    pub subject: PlayerSlot,
    pub settings: &'a ClipSettings,
}

/// A moment worth a clip, before it is cut and given its views.
#[derive(Clone, Debug)]
struct Moment {
    round: u16,
    anchor: ClipAnchor,
    opponent: Option<PlayerSlot>,
    /// When what led to it began: the duel, or else the moment itself.
    begins: Tick,
    at: Tick,
    trigger: &'static str,
}

/// A clip from the subject's own eyes while the plan is being put
/// together, with the opponent a second view would look through.
struct Cut {
    own: ClipRequest,
    opponent: Option<PlayerSlot>,
}

pub fn plan_clips(input: &ClipInput<'_>) -> RecordingPlan {
    let is_on = |trigger: &&ClipTrigger| {
        let off = &input.settings.triggers_off;
        !off.iter().any(|key| key == trigger.key)
    };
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
    cuts.sort_by_key(|cut| (cut.own.first, cut.own.round));
    let clips = cuts
        .iter()
        .flat_map(|cut| views(cut, input.settings))
        .collect();
    RecordingPlan { clips }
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
    }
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

/// The clip of one moment from the subject's own eyes: it starts before
/// the duel began, within the least and the most a clip shows before its
/// moment, and never leaves its round.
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

/// Whether a new cut belongs to a clip already planned: the same round,
/// the same opponent, and ticks that overlap or nearly touch.
fn joins(planned: &Cut, cut: &Cut) -> bool {
    let (old, new) = (&planned.own, &cut.own);
    let same_fight = old.round == new.round && planned.opponent == cut.opponent;
    let touch = new.first.0 <= old.last.0 + CLIP_MERGE_GAP_TICKS
        && old.first.0 <= new.last.0 + CLIP_MERGE_GAP_TICKS;
    same_fight && touch
}

/// One clip for two moments. A clip that hung on a flag's event hangs on
/// the kill from then on, which is the steadier of the two.
fn join(planned: &mut ClipRequest, cut: &ClipRequest) {
    planned.first = planned.first.min(cut.first);
    planned.last = planned.last.max(cut.last);
    if matches!(planned.anchor, ClipAnchor::Event(_)) {
        planned.anchor = cut.anchor;
        planned.moment = cut.moment;
    }
    for trigger in &cut.triggers {
        if !planned.triggers.contains(trigger) {
            planned.triggers.push(trigger);
        }
    }
}

/// The subject's own view, and the killer's over the same ticks when
/// there was a killer and the setting asks for it.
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

/// The name a clip's file goes by, without its ending: the match, the
/// player, the round, what the clip hangs on, and the view.
pub fn clip_stem(match_id: MatchId, clip: &ClipRequest) -> String {
    let anchor = match clip.anchor {
        ClipAnchor::Kill(order) => format!("k{order}"),
        ClipAnchor::Event(event) => format!("e{event}"),
    };
    let hex = match_id.hex();
    let short = hex.get(..16).unwrap_or(&hex);
    format!(
        "{short}_p{}_r{:02}_{anchor}_{}",
        clip.subject.0,
        clip.round,
        view_key(clip.view)
    )
}
