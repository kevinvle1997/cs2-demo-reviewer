use csmango_engine::{
    IndexDrivers, IndexRequest, Language, MatchRow, Problem, Reply, UnixMillis, index_match,
    problem_from, problem_message, refresh_index, words_in,
};

/// The user opens the library: the index is brought in line with the
/// bundles on disk, and every match is listed.
pub struct ListMatchesController<'a> {
    pub drivers: IndexDrivers<'a>,
}

impl ListMatchesController<'_> {
    /// Every match, newest first. A stored match that cannot be listed is
    /// left out, and the reply says why in a sentence of its own.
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

/// Lists one match that was just imported and returns the whole list,
/// newest first.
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
