use csmango_engine::{
    ClipInput, ClipSettings, Finding, MatchId, OpenMatch, PeekOutcome, PlayerFact, PlayerPeeks,
    PlayerSlot, Problem, RecordingPlan, Reply, RoundFact, Settings, SteamId, StoreDrivers, Tuning,
    match_model, peek_limits, plan_clips, player_peeks, stored_match,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PlanRequest {
    pub match_id: MatchId,
    pub me: SteamId,
    pub findings: Vec<Finding>,
    pub settings: ClipSettings,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchClips {
    pub match_id: MatchId,
    pub subject: Option<PlayerSlot>,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub plan: RecordingPlan,
    /// The subject's peeks, in order. They are read here because finding
    /// them takes the whole match, as planning does.
    pub peeks: Vec<PeekOutcome>,
}

/// Plans the clips of a stored match. It reads the whole match, ticks
/// and all, since a clip's length follows the duel before the death, and
/// peeks are read from the ticks with the tuned thresholds.
pub struct PlanClipsController<'a> {
    pub store: StoreDrivers<'a>,
    pub tuning: &'a Tuning,
}

impl PlanClipsController<'_> {
    pub fn plan(&self, request: &PlanRequest) -> Result<Reply<MatchClips>, Problem> {
        let facts = stored_match(request.match_id, self.store)?;
        let me = facts
            .players
            .iter()
            .find(|player| player.steam_id == request.me);
        let subject = me.map(|player| player.slot);
        let Some(subject) = subject else {
            return Ok(Reply::of(MatchClips {
                match_id: request.match_id,
                subject,
                players: facts.players,
                rounds: facts.rounds,
                plan: RecordingPlan::default(),
                peeks: Vec::new(),
            }));
        };
        let model = match_model(&facts);
        let mine = PlayerPeeks {
            player: subject,
            limits: peek_limits(self.tuning),
        };
        let peeks = player_peeks(&facts, &model, mine);
        let plan = plan_clips(&ClipInput {
            model: &model,
            rounds: &facts.rounds,
            findings: &request.findings,
            peeks: &peeks,
            subject,
            settings: &request.settings,
        });
        Ok(Reply::of(MatchClips {
            match_id: request.match_id,
            subject: Some(subject),
            players: facts.players,
            rounds: facts.rounds,
            plan,
            peeks,
        }))
    }
}

pub fn plan_request(open: &OpenMatch, settings: &Settings) -> Option<PlanRequest> {
    Some(PlanRequest {
        match_id: open.match_id,
        me: settings.my_steam_id?,
        findings: open.findings.clone(),
        settings: settings.clips.clone(),
    })
}
