use csmango_engine::{
    Finding, Judged, Judgments, MatchId, NotOnMe, OpenMatch, Problem, Reply, SettingsDriver,
    SteamId, Verdict, read_judgments, save_judgments,
};

/// The user's word on one flag, with all that names it outside its match.
#[derive(Clone, Debug, PartialEq)]
pub struct JudgeRequest {
    pub match_id: MatchId,
    /// Whom the flag is about.
    pub player: SteamId,
    pub finding: Finding,
    /// `None` takes an earlier word back.
    pub verdict: Option<Verdict>,
    /// Why it was not on the user. Kept only with "not on me".
    pub reason: Option<NotOnMe>,
}

impl JudgeRequest {
    fn judged(&self) -> Judged<'_> {
        Judged {
            match_id: self.match_id,
            player: self.player,
            finding: &self.finding,
        }
    }
}

/// The user says a flag was right or wrong, or takes that back.
pub struct JudgeController<'a> {
    pub judgments: &'a dyn SettingsDriver,
}

impl JudgeController<'_> {
    /// Keeps the word and returns every judgment as they now are.
    pub fn judge(&self, request: &JudgeRequest) -> Result<Reply<Judgments>, Problem> {
        // Judgments have no job row to keep diagnostics beside, so the
        // system's text stops here.
        let mut diagnostics = Vec::new();
        let mut judgments = read_judgments(self.judgments, &mut diagnostics)?;
        judgments.judge(&request.judged(), request.verdict);
        judgments.give_reason(&request.judged(), request.reason);
        save_judgments(&judgments, self.judgments, &mut diagnostics)?;
        Ok(Reply::of(judgments))
    }
}

/// The judgments as the last run of the app left them.
pub fn kept_judgments(judgments: &dyn SettingsDriver) -> Result<Judgments, Problem> {
    read_judgments(judgments, &mut Vec::new())
}

/// The request that gives one of the open match's findings a verdict.
/// `None` for a place the match has no finding at.
pub fn judge_request(
    open: &OpenMatch,
    finding: usize,
    verdict: Option<Verdict>,
) -> Option<JudgeRequest> {
    let finding = open.findings.get(finding)?;
    let player = open.players.get(usize::from(finding.player.0))?;
    Some(JudgeRequest {
        match_id: open.match_id,
        player: player.steam_id,
        finding: finding.clone(),
        verdict,
        reason: None,
    })
}

/// What the user said of one of the open match's findings, if anything.
pub fn verdict_of(judgments: &Judgments, open: &OpenMatch, finding: usize) -> Option<Verdict> {
    let request = judge_request(open, finding, None)?;
    judgments.verdict(&request.judged())
}

/// Why the user said one of the open match's findings was not on them.
pub fn reason_of(judgments: &Judgments, open: &OpenMatch, finding: usize) -> Option<NotOnMe> {
    let request = judge_request(open, finding, None)?;
    judgments.reason(&request.judged())
}

/// The open match's findings the user set aside as not a mistake.
pub fn set_aside_findings(judgments: &Judgments, open: &OpenMatch) -> Vec<usize> {
    (0..open.findings.len())
        .filter(|finding| verdict_of(judgments, open, *finding) == Some(Verdict::Wrong))
        .collect()
}

/// How many flags the user has judged in all, right and wrong, as a line
/// for under the queue.
pub fn judged_line(judgments: &Judgments) -> String {
    let right = judgments
        .judged
        .iter()
        .filter(|judgment| judgment.verdict == Verdict::Right)
        .count();
    let wrong = judgments.judged.len() - right;
    format!("{right} my mistake, {wrong} not on me")
}
