//! A recorder's run written down: one line of JSON for each thing the run
//! asked of the PC, with the PC's answer, under a first line that says
//! what was run. The recorder driver writes one beside the log after each
//! run, and a test can run the driver's code against one in place of a
//! PC. Folders are written by name (`<data>`, `<steam>`, `<hlae>`) and
//! players by slot, so the file holds no name of the user's and can be
//! given to someone else. Its first line holds the whole job, so the one
//! who replays it needs nothing but the file.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::clips::{ClipRequest, ClipSettings, RecordingPlan};
use crate::facts::PlayerFact;
use crate::recording::RecordingJob;
use crate::types::{MatchId, PlayerSlot, SteamId, Team};

const EITHER_SLASH: [char; 2] = ['/', '\\'];

/// Paths are joined with a backslash on Windows and a slash elsewhere,
/// and Windows takes both. With one slash, a run written down on one
/// system reads the same on another.
fn with_one_slash(text: &str) -> String {
    text.replace('\\', "/")
}

/// What the first line's `transcript` says, to tell such a file from any
/// other.
pub const RUN_TRANSCRIPT_MARK: &str = "a recorder's run";

/// A shorter path is too little to tell from other text.
const SHORTEST_FOLDER: usize = 3;
/// An answer longer than twice this many lines, and one more, keeps this
/// many from its start and its end. FFmpeg writes a line for every frame
/// of a clip it looks at, and a run reads the first lines and the last.
const ANSWER_LINES_KEPT: usize = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunHead {
    pub transcript: String,
    /// Who gave the answers: a run on a PC, or a person writing a test.
    pub made: String,
    pub asked: RunPlaces,
    pub job: RunJob,
    pub limit_ms: u64,
}

/// The job a run was of: what a recorder is given, with no player's own
/// name. With it a test gives the replayed recorder the same job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunJob {
    pub match_id: MatchId,
    pub demo: String,
    pub clips_folder: String,
    /// The players whose names can be given to the game. A clip seen by
    /// any other player is skipped.
    pub players: Vec<RunPlayer>,
    pub clips: Vec<ClipRequest>,
    pub frames_per_second: u16,
    pub fill_wide: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPlayer {
    pub slot: PlayerSlot,
    /// What a transcript holds in place of the player's own name. Two
    /// players with one name have one here too.
    pub name: String,
}

impl RunJob {
    #[must_use]
    pub fn of(job: &RecordingJob<'_>, players: Vec<RunPlayer>) -> Self {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let as_recorded = |clip: &ClipRequest| ClipRequest {
            triggers: Vec::new(),
            ..clip.clone()
        };
        Self {
            match_id: job.match_id,
            demo: text(job.demo),
            clips_folder: text(job.clips),
            players,
            clips: job.plan.clips.iter().map(as_recorded).collect(),
            frames_per_second: job.settings.frames_per_second,
            fill_wide: job.settings.fill_wide,
        }
    }

    /// Gives `run` the job as a recorder is given one, each player under
    /// the name the transcript has for it.
    pub fn given<T>(&self, run: impl FnOnce(&RecordingJob<'_>) -> T) -> T {
        let player = |player: &RunPlayer| PlayerFact {
            slot: player.slot,
            steam_id: SteamId(0),
            name: player.name.clone(),
            team: Team::A,
        };
        let players: Vec<PlayerFact> = self.players.iter().map(player).collect();
        let (demo, clips) = (
            with_one_slash(&self.demo),
            with_one_slash(&self.clips_folder),
        );
        let plan = RecordingPlan {
            clips: self.clips.clone(),
        };
        let settings = ClipSettings {
            frames_per_second: self.frames_per_second,
            fill_wide: self.fill_wide,
            ..ClipSettings::default()
        };
        run(&RecordingJob {
            match_id: self.match_id,
            demo: Path::new(&demo),
            clips: Path::new(&clips),
            players: &players,
            plan: &plan,
            settings: &settings,
        })
    }
}

/// The places the recorder was told to look in, as the settings have them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPlaces {
    pub hlae: Option<String>,
    pub game: Option<String>,
    pub tools: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunAnswer {
    Answer(Vec<String>),
    /// The words of why the PC could not.
    Failed(String),
}

/// One thing a run asked of the PC, and what the PC answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunLine {
    pub call: String,
    pub with: Vec<String>,
    #[serde(flatten)]
    pub answer: RunAnswer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunTranscript {
    pub head: RunHead,
    pub lines: Vec<RunLine>,
}

/// What a transcript writes by name: folders, and texts that hold a
/// player's name.
#[derive(Clone, Debug, Default)]
pub struct RunNames {
    folders: Vec<(String, String)>,
    texts: Vec<(String, String)>,
}

impl RunNames {
    /// `folders` pairs a name with a folder's path, and `texts` a text
    /// with the one written in its place. Longer paths come first, so
    /// that a folder inside another keeps its own name, and a folder
    /// named twice keeps the first: Steam's own folder is also the first
    /// of its libraries.
    #[must_use]
    pub fn of(folders: Vec<(String, String)>, texts: Vec<(String, String)>) -> Self {
        let mut named: Vec<(String, String)> = Vec::new();
        for (name, folder) in folders {
            let folder = folder.trim_end_matches(EITHER_SLASH).to_owned();
            let known = named.iter().any(|(_, known)| *known == folder);
            if !known && folder.len() >= SHORTEST_FOLDER {
                named.push((name, folder));
            }
        }
        named.sort_by_key(|(_, folder)| std::cmp::Reverse(folder.len()));
        let mut texts = texts;
        texts.retain(|(_, text)| !text.is_empty());
        Self {
            folders: named,
            texts,
        }
    }

    /// `text` with every folder and player written by name.
    #[must_use]
    pub fn out_of(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (name, folder) in &self.folders {
            for spelled in spellings(folder) {
                text = replaced(&text, &spelled, name);
            }
        }
        for (name, held) in &self.texts {
            text = text.replace(held, name);
        }
        text
    }
}

/// Windows, the registry and Steam's own files spell one path with
/// either slash, and Steam's files double the backslash.
fn spellings(folder: &str) -> [String; 4] {
    let back = folder.replace('/', r"\");
    [
        folder.to_owned(),
        folder.replace('\\', "/"),
        back.replace('\\', r"\\"),
        back,
    ]
}

/// `text` with `name` in place of every `folder`, in whatever case it is
/// spelled: the registry has Steam's path in small letters.
fn replaced(text: &str, folder: &str, name: &str) -> String {
    // Lowering ASCII letters moves no byte, so a place found in the
    // lowered text is the same place in `text`.
    let (lowered, wanted) = (text.to_ascii_lowercase(), folder.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut passed = 0;
    for (found, _) in lowered.match_indices(&wanted) {
        let (before, after) = rest.split_at(found - passed);
        out.push_str(before);
        out.push_str(name);
        rest = after.split_at(wanted.len()).1;
        passed = found + wanted.len();
    }
    out.push_str(rest);
    out
}

fn shortened(answer: &str) -> String {
    let lines: Vec<&str> = answer.split('\n').collect();
    let Some(more) = lines.len().checked_sub(2 * ANSWER_LINES_KEPT + 2) else {
        return answer.to_owned();
    };
    let (start, rest) = lines.split_at(ANSWER_LINES_KEPT);
    let (_, end) = rest.split_at(rest.len() - ANSWER_LINES_KEPT);
    let between = format!("({} lines left out)", more + 2);
    let kept = start.iter().copied().chain([between.as_str()]);
    kept.chain(end.iter().copied())
        .collect::<Vec<_>>()
        .join("\n")
}

impl RunHead {
    #[must_use]
    pub fn named(self, names: &RunNames) -> Self {
        let named = |place: Option<String>| place.map(|place| names.out_of(&place));
        Self {
            asked: RunPlaces {
                hlae: named(self.asked.hlae),
                game: named(self.asked.game),
                tools: named(self.asked.tools),
            },
            job: RunJob {
                demo: names.out_of(&self.job.demo),
                clips_folder: names.out_of(&self.job.clips_folder),
                ..self.job
            },
            ..self
        }
    }

    fn with_one_slash(&self) -> Self {
        let plain = |place: &Option<String>| place.as_deref().map(with_one_slash);
        Self {
            asked: RunPlaces {
                hlae: plain(&self.asked.hlae),
                game: plain(&self.asked.game),
                tools: plain(&self.asked.tools),
            },
            job: RunJob {
                demo: with_one_slash(&self.job.demo),
                clips_folder: with_one_slash(&self.job.clips_folder),
                ..self.job.clone()
            },
            ..self.clone()
        }
    }
}

impl RunLine {
    /// The line as a transcript holds it: folders and players by name,
    /// and a long answer cut to its first and last lines.
    #[must_use]
    pub fn named(self, names: &RunNames) -> Self {
        let named = |words: Vec<String>| -> Vec<String> {
            words.iter().map(|word| names.out_of(word)).collect()
        };
        Self {
            call: self.call,
            with: named(self.with),
            answer: match self.answer {
                RunAnswer::Answer(words) => {
                    let words = named(words);
                    RunAnswer::Answer(words.iter().map(|word| shortened(word)).collect())
                }
                RunAnswer::Failed(why) => RunAnswer::Failed(names.out_of(&why)),
            },
        }
    }

    fn with_one_slash(&self) -> Self {
        let plain = |word: &String| with_one_slash(word);
        Self {
            call: self.call.clone(),
            with: self.with.iter().map(plain).collect(),
            answer: match &self.answer {
                RunAnswer::Answer(words) => RunAnswer::Answer(words.iter().map(plain).collect()),
                RunAnswer::Failed(why) => RunAnswer::Failed(plain(why)),
            },
        }
    }
}

impl RunTranscript {
    /// The transcript in `text`. The error is the number of the first
    /// line that is not one of a run, counted from 1.
    pub fn read(text: &str) -> Result<Self, usize> {
        let mut lines = text.lines().filter(|line| !line.trim().is_empty());
        let head = lines
            .next()
            .and_then(|line| serde_json::from_str::<RunHead>(line).ok());
        let head = head
            .filter(|head| head.transcript == RUN_TRANSCRIPT_MARK)
            .ok_or(1_usize)?;
        let line = |(at, line): (usize, &str)| serde_json::from_str(line).map_err(|_| at + 2);
        Ok(Self {
            head,
            lines: lines.enumerate().map(line).collect::<Result<_, _>>()?,
        })
    }

    #[must_use]
    pub fn text(&self) -> String {
        let written = |line: &RunLine| serde_json::to_string(line).unwrap_or_default();
        let head = serde_json::to_string(&self.head).unwrap_or_default();
        let lines: Vec<String> = std::iter::once(head)
            .chain(self.lines.iter().map(written))
            .collect();
        lines.join("\n") + "\n"
    }

    /// The number of the first line where this transcript is not the
    /// other, counted from 1, whichever slash their paths are joined
    /// with. `None` when both are the same run.
    #[must_use]
    pub fn first_difference(&self, other: &Self) -> Option<usize> {
        if self.head.with_one_slash() != other.head.with_one_slash() {
            return Some(1);
        }
        let plain = |line: Option<&RunLine>| line.map(RunLine::with_one_slash);
        let same = |at: &usize| plain(self.lines.get(*at)) == plain(other.lines.get(*at));
        let longer = self.lines.len().max(other.lines.len());
        (0..longer).find(|at| !same(at)).map(|at| at + 2)
    }
}
