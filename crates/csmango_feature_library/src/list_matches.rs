use csmango_engine::{
    IndexDrivers, IndexRequest, Language, MatchRow, Problem, Reply, UnixMillis, index_match,
    problem_from, problem_message, refresh_index, words_in,
};

pub struct ListMatchesController<'a> {
    pub drivers: IndexDrivers<'a>,
}

impl ListMatchesController<'_> {
    pub fn list(&self, now: UnixMillis) -> Result<Reply<Vec<MatchRow>>, Problem> {
        // No job row keeps diagnostics yet, so the system's text stops here.
        let refresh = refresh_index(now, self.drivers, &mut Vec::new())?;
        let words = words_in(Language::English);
        let sentences = refresh
            .left_out
            .iter()
            .map(|(_, problem)| words.sentence(&problem_message(problem)))
            .collect();
        Ok(Reply {
            value: refresh.rows,
            sentences,
        })
    }
}

pub fn list_match(
    request: IndexRequest,
    drivers: IndexDrivers<'_>,
) -> Result<Vec<MatchRow>, Problem> {
    let mut diagnostics = Vec::new();
    index_match(request, drivers, &mut diagnostics)?;
    drivers
        .index
        .matches()
        .map_err(|error| problem_from(error, &mut diagnostics))
}
