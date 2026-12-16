use csmango_engine::{
    ClipInput, ClipSettings, Finding, MatchId, OpenMatch, PlayerFact, PlayerSlot, Problem,
    RecordingPlan, Reply, RoundFact, Settings, SteamId, StoreDrivers, match_model, plan_clips,
    stored_match,
};

/// Whose clips to plan in which match. The findings come from the match
/// as the window holds it open, so the flags the clips follow are the
/// ones the review queue shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanRequest {
    pub match_id: MatchId,
    pub me: SteamId,
    pub findings: Vec<Finding>,
    pub settings: ClipSettings,
}

/// One match's clips for one player, with what the recorder and the
/// window need to name them.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchClips {
    pub match_id: MatchId,
    /// `None` when the player did not play in this match.
    pub subject: Option<PlayerSlot>,
    pub players: Vec<PlayerFact>,
    pub rounds: Vec<RoundFact>,
    pub plan: RecordingPlan,
}

/// Plans the clips of a stored match. It reads the whole match, ticks
/// and all, since a clip's length follows the duel before the death.
pub struct PlanClipsController<'a> {
    pub store: StoreDrivers<'a>,
}

impl PlanClipsController<'_> {
    pub fn plan(&self, request: &PlanRequest) -> Result<Reply<MatchClips>, Problem> {
        // A plan has no job row to keep diagnostics beside, so the
        // system's text stops here.
        let facts = stored_match(request.match_id, self.store, &mut Vec::new())?;
        let me = facts
            .players
            .iter()
            .find(|player| player.steam_id == request.me);
        let subject = me.map(|player| player.slot);
        let plan = subject.map_or_else(RecordingPlan::default, |subject| {
            plan_clips(&ClipInput {
                model: &match_model(&facts),
                rounds: &facts.rounds,
                findings: &request.findings,
                subject,
                settings: &request.settings,
            })
        });
        Ok(Reply::of(MatchClips {
            match_id: request.match_id,
            subject,
            players: facts.players,
            rounds: facts.rounds,
            plan,
        }))
    }
}

/// The request for the open match's clips. `None` until the user has
/// said which player they are.
pub fn plan_request(open: &OpenMatch, settings: &Settings) -> Option<PlanRequest> {
    Some(PlanRequest {
        match_id: open.match_id,
        me: settings.my_steam_id?,
        findings: open.findings.clone(),
        settings: settings.clips.clone(),
    })
}
