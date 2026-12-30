use csmango_engine::{
    Finding, Judged, JudgedFlags, Judgments, MatchId, NotOnMe, OpenMatch, SteamId, Verdict,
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

pub fn judge(judgments: &mut Judgments, request: &JudgeRequest) {
    judgments.judge(&request.judged(), request.verdict);
    judgments.give_reason(&request.judged(), request.reason);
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

/// The user's word on each flag of one match, by the flag's place in the
/// match's list. Looked up once, when the match or the judgments change:
/// finding one flag's judgment scans every judgment, and Review and the
/// sidebar read every flag on show at each draw.
#[derive(Default)]
pub struct MatchVerdicts {
    said: Vec<Option<Said>>,
}

#[derive(Clone, Copy)]
struct Said {
    verdict: Verdict,
    reason: Option<NotOnMe>,
}

pub fn match_verdicts(judgments: &Judgments, open: &OpenMatch) -> MatchVerdicts {
    let judged = JudgedFlags::of(judgments);
    let said = open.findings.iter().map(|finding| {
        let player = open.players.get(usize::from(finding.player.0))?;
        let flag = Judged {
            match_id: open.match_id,
            player: player.steam_id,
            finding,
        };
        let judgment = judged.judgment_of(&flag)?;
        Some(Said {
            verdict: judgment.verdict,
            reason: judgment.reason,
        })
    });
    MatchVerdicts {
        said: said.collect(),
    }
}

impl MatchVerdicts {
    pub fn verdict(&self, finding: usize) -> Option<Verdict> {
        self.said(finding).map(|said| said.verdict)
    }

    pub fn reason(&self, finding: usize) -> Option<NotOnMe> {
        self.said(finding).and_then(|said| said.reason)
    }

    fn said(&self, finding: usize) -> Option<Said> {
        self.said.get(finding).copied().flatten()
    }

    /// The flags marked not on me.
    pub fn set_aside(&self) -> Vec<usize> {
        (0..self.said.len())
            .filter(|finding| self.verdict(*finding) == Some(Verdict::Wrong))
            .collect()
    }

    /// The verdicts given on `findings`, places in the match's list: the
    /// flags on show, so it counts what the queue counts as judged.
    pub fn judged_line(&self, findings: &[usize]) -> String {
        let said = findings.iter().filter_map(|finding| self.verdict(*finding));
        let (right, wrong) = said.fold((0, 0), |(right, wrong), verdict| match verdict {
            Verdict::Right => (right + 1, wrong),
            Verdict::Wrong => (right, wrong + 1),
        });
        format!("{right} my mistake, {wrong} not on me")
    }
}
