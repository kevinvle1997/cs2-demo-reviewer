use csmango_engine::{
    MatchAsk, OpenMatch, Problem, Reply, RoundRequest, RoundTicks, StoreDrivers, open_match,
    stored_round,
};

/// The user opens a match from the library.
pub struct OpenMatchController<'a> {
    pub store: StoreDrivers<'a>,
}

/// A match and the first of its rounds, which is what the replay shows
/// first.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub open: OpenMatch,
    pub first_round: RoundTicks,
}

impl OpenMatchController<'_> {
    pub fn open(&self, ask: MatchAsk<'_>) -> Result<Reply<Opened>, Problem> {
        // No job row keeps diagnostics yet, so the system's text stops here.
        let mut diagnostics = Vec::new();
        let match_id = ask.match_id;
        let open = open_match(ask, self.store, &mut diagnostics)?;
        let first = RoundRequest { match_id, round: 1 };
        let first_round = load_round(first, self.store)?;
        Ok(Reply::of(Opened { open, first_round }))
    }
}

/// One round's ticks from the library, for a replay that moves to it.
pub fn load_round(request: RoundRequest, store: StoreDrivers<'_>) -> Result<RoundTicks, Problem> {
    stored_round(request, store, &mut Vec::new())
}
