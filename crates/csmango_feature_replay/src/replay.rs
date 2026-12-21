use std::time::Duration;

use csmango_engine::{
    AimAsk, AimRound, AimView, DrawList, EventScene, Finding, FindingFilter, KillFact, Language,
    MapProjection, Metric, OpenMatch, PanelSize, Playback, PlaybackCommand, PlayerSlot, RadarBox,
    ReplayScene, RosterAt, RosterLine, RoundEvents, RoundMarker, RoundRequest, RoundTicks,
    ScoreFacts, ScoreLine, Side, SpotView, Spotlight, StoryLines, Team, Tick, ViewTransform,
    WeaponTable, advance, aim_ask, aim_view, apply, bookmark_markers, fill_event_marks,
    fill_replay_draw_list, fill_roster, flag_markers, flag_start, kill_feed, map_projection,
    playback_at_round, projection_fitting, round_events, round_markers, round_story, scoreboard,
    spot_box, spot_marks, spotlight, story_lines, view_fitting, view_focusing, weapon_table,
    words_in,
};

use crate::open_match::Opened;

/// An open match being played back. This is plain state the window holds:
/// nothing here reads the disk, so a frame may call any of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    open: OpenMatch,
    playback: Playback,
    /// The ticks of one round. They are the shown round's, except for the
    /// moment after the replay moved to another round and before its ticks
    /// arrived.
    ticks: RoundTicks,
    projection: Option<MapProjection>,
    /// The timeline marks of the round the replay is in. They change only
    /// when the round does, so no frame works them out.
    markers: Vec<RoundMarker>,
    /// Counted once when the match is opened.
    scoreboard: Vec<ScoreLine>,
    /// Which of the match's flags are marked on the timeline: the ones the
    /// review queue shows.
    flag_filter: FindingFilter,
    /// The guns of the match's game build, read once when it is opened.
    guns: WeaponTable,
    /// The fight last gone to: its round and whose fight it was.
    asked: Option<(u16, AimAsk)>,
    /// That fight, once its round's ticks are held.
    aim: Option<AimView>,
    /// The moments of the match the user marked, by round.
    bookmarks: Vec<(u16, Tick)>,
    /// The story of the round whose ticks are held, told once they arrive.
    story: StoryLines,
    /// The flag gone to last, as the map shows it while the replay is in it.
    spot: Option<Spotlight>,
    /// The part of the map its players move through, once its round's
    /// ticks are held.
    spot_box: Option<RadarBox>,
    /// The flag's moment plays again from its start when it ends.
    loops: bool,
    /// The map zooms to the flag's moment while it plays.
    zooms: bool,
}

/// How far the map may zoom in on a flag: enough to tell who stands where
/// in a site, not so far that the room around is lost.
const MOST_ZOOM: f32 = 2.5;

/// A moment of the open match to play from, with the fight to show
/// beside it: a death that has clips, for one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayMoment {
    pub round: u16,
    /// Where playing starts.
    pub from: Tick,
    pub fight: AimAsk,
}

impl Replay {
    /// `None` for a match without a first round, which the gate never lets
    /// into the library.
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

    /// The marks of the round the replay is in now.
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

    /// The match's findings and metrics as other thresholds made them.
    pub fn show_findings(&mut self, findings: Vec<Finding>, metrics: Vec<Metric>) {
        self.open.findings = findings;
        self.open.metrics = metrics;
        self.mark_round();
    }

    /// Marks the moments the user marked in this match.
    pub fn show_bookmarks(&mut self, bookmarks: Vec<(u16, Tick)>) {
        self.bookmarks = bookmarks;
        self.mark_round();
    }

    /// The round and the tick the replay stands at.
    pub fn here(&self) -> (u16, Tick) {
        (self.playback.round, self.tick())
    }

    /// Marks the flags this filter shows, and no others.
    pub fn show_flags(&mut self, filter: FindingFilter) {
        self.flag_filter = filter;
        self.mark_round();
    }

    /// Starts playing a little before one of the match's findings, named
    /// by its place among them. A place the match does not have changes
    /// nothing.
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

    /// The part of the map the flag's players move through, once the
    /// ticks of its round are held.
    fn frame_spot(&mut self) {
        self.spot_box = match (&self.spot, &self.projection) {
            (Some(spot), Some(projection)) => spot_box(spot, &self.ticks, projection),
            _ => None,
        };
    }

    /// The flag on show while the replay is inside its moment.
    fn spot_on_show(&self) -> Option<&Spotlight> {
        let spot = self.spot.as_ref()?;
        let here = self.missing_round().is_none();
        (here && spot.holds(self.playback.round, self.playback.tick)).then_some(spot)
    }

    /// The flag's moment is on the map now: the loop and zoom switches
    /// mean something.
    pub fn shows_spot(&self) -> bool {
        self.spot_on_show().is_some()
    }

    /// No flag is under review any more: the map shows everyone again.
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

    /// Starts playing at a moment and shows the fight it names.
    pub fn go_to_moment(&mut self, moment: &ReplayMoment) {
        self.leave_spot();
        self.command(PlaybackCommand::PlayFrom {
            round: moment.round,
            tick: moment.from,
        });
        self.asked = Some((moment.round, moment.fight));
        self.view_fight();
    }

    /// The fight last gone to, seen from its player. `None` for a flag
    /// that is about no fight, while the round's ticks are being read,
    /// and once the replay has left the fight's round.
    pub fn aim_view(&self) -> Option<&AimView> {
        self.aim.as_ref()
    }

    /// Builds the aim view of the fight gone to, if its round is the one
    /// the replay holds the ticks of.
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

    /// The moment shown as a whole tick: the one the replay has reached.
    fn tick(&self) -> Tick {
        Tick(self.playback.tick.floor() as i32)
    }

    /// The side a player is on in the round the replay is in.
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

    /// The marks of the shown round's timeline: the round's own from left
    /// to right, then its flags.
    pub fn markers(&self) -> &[RoundMarker] {
        &self.markers
    }

    /// One line per roster slot, in slot order.
    pub fn scoreboard(&self) -> &[ScoreLine] {
        &self.scoreboard
    }

    /// The round's latest kills at this moment, oldest first.
    pub fn kill_feed(&self) -> &[KillFact] {
        kill_feed(self.round_events().kills, self.tick())
    }

    /// Refills `out` with this moment's roster. While a round's ticks are
    /// missing, it holds nobody.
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
            // The fight gone to was in the round the replay has now left.
            self.asked = None;
            self.aim = None;
        }
    }

    /// Moves a playing replay on by `elapsed` of real time. It waits while
    /// the ticks of the round it has reached are still being read.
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

    /// The round the replay is in but does not hold the ticks of yet.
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

    /// Tells the story of the round whose ticks are held.
    fn tell_round(&mut self) {
        let story = round_story(&self.open, &self.ticks, &self.guns);
        let words = words_in(Language::English);
        self.story = story.map_or_else(StoryLines::default, |story| {
            story_lines(&story, &self.open, &words)
        });
    }

    /// The tags and sentences of the round on show. Empty while its ticks
    /// are still being read.
    pub fn story(&self) -> Option<&StoryLines> {
        self.missing_round().is_none().then_some(&self.story)
    }

    /// Refills `out` with this moment's players, grenades and bomb. While
    /// a round's ticks are missing, the list holds none of them.
    pub fn fill(&self, paint: &ReplayPaint<'_>, out: &mut DrawList) {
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
            view: paint.view,
        };
        fill_replay_draw_list(&scene, out);
        let events = EventScene {
            events: self.round_events(),
            tick: self.playback.tick,
            projection,
            view: paint.view,
        };
        fill_event_marks(&events, out);
        out.spot = self.spot_on_show().map(|spot| {
            let on = SpotView {
                view: paint.view,
                projection,
            };
            spot_marks(spot, &out.dots, on)
        });
    }
}

/// What a frame brings to a replay to be drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayPaint<'a> {
    pub view: &'a ViewTransform,
}
