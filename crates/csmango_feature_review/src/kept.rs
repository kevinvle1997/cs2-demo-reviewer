//! The judgments as they are kept: the whole file as it was last written,
//! and after it the judgment changes, one line for each verdict given
//! since. A verdict then writes one line, however many judgments the
//! library holds, and the store writes the whole file again when it has a
//! moment, not at every verdict.

use csmango_engine::{
    Evidence, Finding, Flag, Judgments, MatchId, NotOnMe, PlayerSlot, Problem, SettingsDriver,
    SteamId, Tick, UserFile, Verdict, read_kept_or_set_aside,
};
use serde::{Deserialize, Serialize};

use crate::judge::{JudgeRequest, judge};

/// One verdict as its line holds it: what `judge` needs to give it again,
/// and the whole write of the judgments it was given after.
#[derive(Serialize, Deserialize)]
struct ChangeLine {
    follows: u64,
    match_id: MatchId,
    player: SteamId,
    flag: Flag,
    round: u16,
    event: u16,
    tick: Tick,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    evidence: Vec<Evidence>,
    verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<NotOnMe>,
}

impl ChangeLine {
    fn of(request: &JudgeRequest, follows: u64) -> Self {
        Self {
            follows,
            match_id: request.match_id,
            player: request.player,
            flag: request.finding.flag,
            round: request.finding.round,
            event: request.finding.event,
            tick: request.finding.tick,
            evidence: request.finding.evidence.clone(),
            verdict: request.verdict,
            reason: request.reason,
        }
    }

    fn request(self) -> JudgeRequest {
        JudgeRequest {
            match_id: self.match_id,
            player: self.player,
            finding: Finding {
                flag: self.flag,
                // `judge` names a flag by the player's Steam ID, not a slot.
                player: PlayerSlot(0),
                round: self.round,
                event: self.event,
                tick: self.tick,
                severity: 0.0,
                evidence: self.evidence,
            },
            verdict: self.verdict,
            reason: self.reason,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct JudgmentsRead {
    pub judgments: Judgments,
    /// Verdicts given again from the lines, which the whole file does not
    /// hold yet.
    pub given_again: usize,
    /// Why a file was set aside on the way, for the user.
    pub set_aside: Vec<Problem>,
}

/// The whole file, with every verdict given since it was written given
/// again in order. A line that does not read, as a crash can leave the
/// last one, is passed over. A line that follows an earlier write is in
/// the file already. Lines after a file that no build that keeps lines
/// wrote are set aside: an older build has written it since, and giving
/// them over what the user did there could undo it.
pub fn read_judgments(
    whole: &dyn SettingsDriver,
    changes: &dyn SettingsDriver,
) -> Result<JudgmentsRead, Problem> {
    let kept = read_kept_or_set_aside::<Judgments>(whole)?;
    let mut read = JudgmentsRead {
        judgments: kept.value,
        given_again: 0,
        set_aside: kept.set_aside.into_iter().collect(),
    };
    let text = changes.read().map_err(|_| not_read())?.unwrap_or_default();
    let lines: Vec<ChangeLine> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let Some(written) = read.judgments.write_number() else {
        if !lines.is_empty() {
            changes.set_aside()?;
            read.set_aside.push(Problem::JudgmentChangesSetAside);
        }
        return Ok(read);
    };
    for line in lines.into_iter().filter(|line| line.follows >= written) {
        judge(&mut read.judgments, &line.request());
        read.given_again += 1;
    }
    Ok(read)
}

fn not_read() -> Problem {
    Problem::UserFileNotRead {
        file: UserFile::Judgments,
    }
}

/// Keeps a verdict as one line after the whole file, then gives it. The
/// line begins a line of its own, so that one a crash cut short never runs
/// into it. The judgments must have been written whole once.
pub fn judge_and_keep(
    judgments: &mut Judgments,
    request: &JudgeRequest,
    changes: &dyn SettingsDriver,
) -> Result<(), Problem> {
    let follows = judgments
        .write_number()
        .expect("the judgments are written whole before a verdict is kept as a line");
    let line = serde_json::to_string(&ChangeLine::of(request, follows))
        .expect("a verdict holds only text and numbers");
    changes.append(&format!("\n{line}"))?;
    judge(judgments, request);
    Ok(())
}
