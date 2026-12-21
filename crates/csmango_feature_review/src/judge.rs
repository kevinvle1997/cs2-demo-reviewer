use csmango_engine::{
    Finding, Judged, Judgments, MatchId, NotOnMe, OpenMatch, Problem, Reply, SettingsDriver,
    SteamId, Verdict, read_judgments, save_judgments,
};

#[derive(Clone, Debug, PartialEq)]
pub struct JudgeRequest {
    pub match_id: MatchId,
    pub player: SteamId,
    pub finding: Finding,
    pub verdict: Option<Verdict>,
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

pub struct JudgeController<'a> {
    pub judgments: &'a dyn SettingsDriver,
}

impl JudgeController<'_> {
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

pub fn kept_judgments(judgments: &dyn SettingsDriver) -> Result<Judgments, Problem> {
    read_judgments(judgments, &mut Vec::new())
}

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

pub fn verdict_of(judgments: &Judgments, open: &OpenMatch, finding: usize) -> Option<Verdict> {
    let request = judge_request(open, finding, None)?;
    judgments.verdict(&request.judged())
}

pub fn reason_of(judgments: &Judgments, open: &OpenMatch, finding: usize) -> Option<NotOnMe> {
    let request = judge_request(open, finding, None)?;
    judgments.reason(&request.judged())
}

pub fn set_aside_findings(judgments: &Judgments, open: &OpenMatch) -> Vec<usize> {
    (0..open.findings.len())
        .filter(|finding| verdict_of(judgments, open, *finding) == Some(Verdict::Wrong))
        .collect()
}

pub fn judged_line(judgments: &Judgments) -> String {
    let right = judgments
        .judged
        .iter()
        .filter(|judgment| judgment.verdict == Verdict::Right)
        .count();
    let wrong = judgments.judged.len() - right;
    format!("{right} my mistake, {wrong} not on me")
}
