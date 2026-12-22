use csmango_engine::{
    IndexDrivers, IndexRequest, Language, MatchRow, Problem, Reply, UnixMillis, index_match,
    problem_message, refresh_index, words_in,
};

pub struct ListMatchesController<'a> {
    pub drivers: IndexDrivers<'a>,
}

impl ListMatchesController<'_> {
    pub fn list(&self, now: UnixMillis) -> Result<Reply<Vec<MatchRow>>, Problem> {
        let refresh = refresh_index(now, self.drivers)?;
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
    index_match(request, drivers)?;
    drivers.index.matches().map_err(Problem::from)
}
