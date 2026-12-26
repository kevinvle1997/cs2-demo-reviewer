use std::time::Duration;

use csmango_engine::{
    AimAsk, AimRound, AimView, DrawList, EventScene, Finding, FindingFilter, KillFact, Language,
    MapProjection, Metric, OpenMatch, PanelSize, Playback, PlaybackCommand, PlayerSlot, RadarBox,
    ReplayScene, RosterAt, RosterLine, RoundEvents, RoundMarker, RoundRequest, RoundTicks,
    ScoreFacts, ScoreLine, Side, SpotView, Spotlight, StoryLines, Team, Tick, ViewTransform,
    WeaponTable, advance, aim_ask, aim_view, apply, bookmark_markers, fill_event_marks,
    fill_replay_draw_list, fill_roster, flag_markers, flag_start, kill_feed, lower_level_top,
    map_projection, playback_at_round, projection_fitting, round_events, round_markers,
    round_story, scoreboard, spot_box, spot_marks, spotlight, story_lines, view_fitting,
    view_focusing, weapon_table, words_in,
};

use crate::open_match::Opened;

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    open: OpenMatch,
    playback: Playback,
    ticks: RoundTicks,
    projection: Option<MapProjection>,
    markers: Vec<RoundMarker>,
    scoreboard: Vec<ScoreLine>,
    flag_filter: FindingFilter,
    guns: WeaponTable,
    asked: Option<(u16, AimAsk)>,
    aim: Option<AimView>,
    bookmarks: Vec<(u16, Tick)>,
    story: StoryLines,
    spot: Option<Spotlight>,
    spot_box: Option<RadarBox>,
    loops: bool,
    zooms: bool,
}

/// How far the map may zoom in on a flag: enough to tell who stands where
/// in a site, not so far that the room around is lost.
const MOST_ZOOM: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayMoment {
    pub round: u16,
    pub from: Tick,
    pub fight: AimAsk,
}

impl Replay {
    pub fn new(opened: Opened) -> Option<Self> {
        let playback = playback_at_round(1, &opened.open.rounds)?;
        let projection = map_projection(&opened.open.header.map)
            .or_else(|| projection_fitting(&opened.first_round));
        let scoreboard = scoreboard(ScoreFacts {
            players: &opened.open.players,
            rounds: &opened.open.rounds,
            kills: &opened.open.kills,
            damages: &opened.open.events.damages,
        });
        let mut replay = Self {
            playback,
            ticks: opened.first_round,
            projection,
            markers: Vec::new(),
            scoreboard,
            flag_filter: FindingFilter::default(),
            guns: weapon_table(opened.open.header.game_build),
            asked: None,
            aim: None,
            bookmarks: Vec::new(),
            story: StoryLines::default(),
            spot: None,
            spot_box: None,
            loops: true,
            zooms: true,
            open: opened.open,
        };
        replay.mark_round();
        replay.tell_round();
        Some(replay)
    }

    fn mark_round(&mut self) {
        let number = self.playback.round;
        let round = self.open.rounds.iter().find(|round| round.number == number);
        self.markers = round.map_or_else(Vec::new, |round| {
            let mut marks = round_markers(round, &self.round_events(), &self.open.players);
            marks.extend(flag_markers(round, &self.open.findings, &self.flag_filter));
            marks.extend(bookmark_markers(round, &self.bookmarks));
            marks
        });
    }

    pub fn show_findings(&mut self, findings: Vec<Finding>, metrics: Vec<Metric>) {
        self.open.findings = findings;
        self.open.metrics = metrics;
        self.mark_round();
    }

    pub fn show_bookmarks(&mut self, bookmarks: Vec<(u16, Tick)>) {
        self.bookmarks = bookmarks;
        self.mark_round();
    }

    pub fn here(&self) -> (u16, Tick) {
        (self.playback.round, self.tick())
    }

    pub fn show_flags(&mut self, filter: FindingFilter) {
        self.flag_filter = filter;
        self.mark_round();
    }

    pub fn go_to_flag(&mut self, index: usize) {
        let Some(finding) = self.open.findings.get(index) else {
            return;
        };
        let command = PlaybackCommand::PlayFrom {
            round: finding.round,
            tick: flag_start(finding, &self.open.rounds),
        };
        let asked = aim_ask(finding).map(|ask| (finding.round, ask));
        let spot = spotlight(finding, &self.open.kills, &self.open.rounds);
        self.command(command);
        self.asked = asked;
        self.spot = Some(spot);
        self.frame_spot();
        self.view_fight();
    }

    fn frame_spot(&mut self) {
        self.spot_box = match (&self.spot, &self.projection) {
            (Some(spot), Some(projection)) => spot_box(spot, &self.ticks, projection),
            _ => None,
        };
    }

    fn spot_on_show(&self) -> Option<&Spotlight> {
        let spot = self.spot.as_ref()?;
        let here = self.missing_round().is_none();
        (here && spot.holds(self.playback.round, self.playback.tick)).then_some(spot)
    }

    pub fn shows_spot(&self) -> bool {
        self.spot_on_show().is_some()
    }

    pub fn leave_spot(&mut self) {
        self.spot = None;
        self.spot_box = None;
    }

    pub fn loops(&self) -> bool {
        self.loops
    }

    pub fn toggle_loop(&mut self) {
        self.loops = !self.loops;
    }

    pub fn zooms(&self) -> bool {
        self.zooms
    }

    pub fn toggle_zoom(&mut self) {
        self.zooms = !self.zooms;
    }

    /// How the map lies in a panel this size: zoomed to the flag's moment
    /// while the replay is in it, and the whole map otherwise.
    pub fn view(&self, panel: PanelSize) -> ViewTransform {
        let focus = self.spot_box.filter(|_| self.zooms && self.shows_spot());
        match focus {
            Some(focus) => view_focusing(panel, focus, MOST_ZOOM),
            None => view_fitting(panel),
        }
    }

    pub fn go_to_moment(&mut self, moment: &ReplayMoment) {
        self.leave_spot();
        self.command(PlaybackCommand::PlayFrom {
            round: moment.round,
            tick: moment.from,
        });
        self.asked = Some((moment.round, moment.fight));
        self.view_fight();
    }

    pub fn aim_view(&self) -> Option<&AimView> {
        self.aim.as_ref()
    }

    fn view_fight(&mut self) {
        let held = self
            .asked
            .filter(|(round, _)| *round == self.ticks.round && *round == self.playback.round);
        self.aim = held.and_then(|(number, ask)| {
            let round = self
                .open
                .rounds
                .iter()
                .find(|round| round.number == number)?;
            let events = self.round_events();
            let teams: Vec<Team> = self.open.players.iter().map(|player| player.team).collect();
            let input = AimRound {
                guns: &self.guns,
                teams: &teams,
                round,
                kills: events.kills,
                shots: events.shots,
                damages: events.damages,
                ticks: &self.ticks,
            };
            aim_view(&input, &ask)
        });
    }

    fn round_events(&self) -> RoundEvents<'_> {
        round_events(&self.open.kills, &self.open.events, self.playback.round)
    }

    fn tick(&self) -> Tick {
        Tick(self.playback.tick.floor() as i32)
    }

    pub fn side_of(&self, slot: PlayerSlot) -> Option<Side> {
        let number = self.playback.round;
        let round = self
            .open
            .rounds
            .iter()
            .find(|round| round.number == number)?;
        let player = self.open.players.get(usize::from(slot.0))?;
        Some(round.side_of(player.team))
    }

    pub fn markers(&self) -> &[RoundMarker] {
        &self.markers
    }

    pub fn scoreboard(&self) -> &[ScoreLine] {
        &self.scoreboard
    }

    pub fn kill_feed(&self) -> &[KillFact] {
        kill_feed(self.round_events().kills, self.tick())
    }

    /// What killed, as the game's buy menu names it: "USP-S", not
    /// "usp_silencer".
    pub fn weapon_name(&self, weapon: &str) -> String {
        if let Some(gun) = self.guns.shown_name(weapon) {
            return gun.to_owned();
        }
        not_a_gun_name(weapon)
    }

    pub fn fill_roster(&self, out: &mut Vec<RosterLine>) {
        if self.missing_round().is_some() {
            out.clear();
            return;
        }
        let at = RosterAt {
            ticks: &self.ticks,
            tick: self.tick(),
            bomb: self.round_events().bomb,
        };
        fill_roster(&at, out);
    }

    pub fn open(&self) -> &OpenMatch {
        &self.open
    }

    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    pub fn command(&mut self, command: PlaybackCommand) {
        self.move_to(apply(self.playback, command, &self.open.rounds));
    }

    fn move_to(&mut self, playback: Playback) {
        let round_changed = playback.round != self.playback.round;
        self.playback = playback;
        if round_changed {
            self.mark_round();
            self.asked = None;
            self.aim = None;
        }
    }

    pub fn advance(&mut self, elapsed: Duration) {
        if self.missing_round().is_some() {
            return;
        }
        let before = self.playback.tick;
        self.move_to(advance(self.playback, elapsed, &self.open.rounds));
        let again = self
            .spot
            .as_ref()
            .filter(|_| self.loops)
            .filter(|spot| spot.played_past(self.playback.round, (before, self.playback.tick)))
            .map(|spot| spot.from);
        if let Some(from) = again {
            self.command(PlaybackCommand::PlayFrom {
                round: self.playback.round,
                tick: from,
            });
        }
    }

    pub fn missing_round(&self) -> Option<RoundRequest> {
        let held = self.ticks.round == self.playback.round;
        (!held).then_some(RoundRequest {
            match_id: self.open.match_id,
            round: self.playback.round,
        })
    }

    /// Takes a round's ticks once they are read. Ticks of another match, or
    /// of a round the replay has since left, are dropped.
    pub fn round_loaded(&mut self, request: RoundRequest, ticks: RoundTicks) {
        let wanted = request.match_id == self.open.match_id
            && request.round == self.playback.round
            && ticks.round == request.round;
        if !wanted {
            return;
        }
        if map_projection(&self.open.header.map).is_none() {
            self.projection = projection_fitting(&ticks);
        }
        self.ticks = ticks;
        self.frame_spot();
        self.view_fight();
        self.tell_round();
    }

    fn tell_round(&mut self) {
        let story = round_story(&self.open, &self.ticks, &self.guns);
        let words = words_in(Language::English);
        self.story = story.map_or_else(StoryLines::default, |story| {
            story_lines(&story, &self.open, &words)
        });
    }

    pub fn story(&self) -> Option<&StoryLines> {
        self.missing_round().is_none().then_some(&self.story)
    }

    pub fn fill(&self, view: &ViewTransform, out: &mut DrawList) {
        let ready = self.missing_round().is_none();
        let (Some(projection), true) = (&self.projection, ready) else {
            out.dots.clear();
            out.grenades.clear();
            out.bomb = None;
            out.spot = None;
            return;
        };
        let scene = ReplayScene {
            ticks: &self.ticks,
            tick: self.playback.tick,
            projection,
            view,
            lower_level_top: lower_level_top(&self.open.header.map),
        };
        fill_replay_draw_list(&scene, out);
        let events = EventScene {
            events: self.round_events(),
            tick: self.playback.tick,
            projection,
            view,
        };
        fill_event_marks(&events, out);
        out.spot = self.spot_on_show().map(|spot| {
            let on = SpotView { view, projection };
            spot_marks(spot, &out.dots, on)
        });
    }
}

struct NotAGun {
    weapon: &'static str,
    name: &'static str,
}

/// What kills and is no gun, as a kill names it. The weapon table holds
/// guns alone, for the rules.
const NOT_GUNS: &[NotAGun] = &[
    NotAGun {
        weapon: "hegrenade",
        name: "HE grenade",
    },
    NotAGun {
        weapon: "inferno",
        name: "Fire",
    },
    NotAGun {
        weapon: "molotov",
        name: "Molotov",
    },
    NotAGun {
        weapon: "incgrenade",
        name: "Incendiary",
    },
    NotAGun {
        weapon: "flashbang",
        name: "Flashbang",
    },
    NotAGun {
        weapon: "smokegrenade",
        name: "Smoke",
    },
    NotAGun {
        weapon: "decoy",
        name: "Decoy",
    },
    NotAGun {
        weapon: "taser",
        name: "Zeus",
    },
    NotAGun {
        weapon: "planted_c4",
        name: "Bomb",
    },
    NotAGun {
        weapon: "world",
        name: "World",
    },
];

/// Every knife kills as a name of its own ("knife_t", "bayonet",
/// "knife_karambit").
fn is_a_knife(weapon: &str) -> bool {
    weapon.starts_with("knife") || weapon == "bayonet"
}

fn not_a_gun_name(weapon: &str) -> String {
    let weapon = weapon.strip_prefix("weapon_").unwrap_or(weapon);
    if is_a_knife(weapon) {
        return "Knife".to_owned();
    }
    let known = NOT_GUNS.iter().find(|not_gun| not_gun.weapon == weapon);
    known.map_or_else(
        || weapon.replace('_', " "),
        |not_gun| not_gun.name.to_owned(),
    )
}
