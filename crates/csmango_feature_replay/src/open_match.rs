use csmango_engine::{
    MatchAsk, OpenMatch, Problem, Reply, RoundRequest, RoundTicks, StoreDrivers, open_match,
    stored_round,
};

pub struct OpenMatchController<'a> {
    pub store: StoreDrivers<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub open: OpenMatch,
    pub first_round: RoundTicks,
}

impl OpenMatchController<'_> {
    pub fn open(&self, ask: MatchAsk<'_>) -> Result<Reply<Opened>, Problem> {
        let match_id = ask.match_id;
        let open = open_match(ask, self.store)?;
        let first = RoundRequest { match_id, round: 1 };
        let first_round = load_round(first, self.store)?;
        Ok(Reply::of(Opened { open, first_round }))
    }
}

pub fn load_round(request: RoundRequest, store: StoreDrivers<'_>) -> Result<RoundTicks, Problem> {
    stored_round(request, store).map_err(Problem::from)
}
