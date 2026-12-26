use std::path::Path;

use csmango_engine::{
    ClipAnchor, ClipRequest, ClipSettings, ClipView, MatchId, PlayerFact, PlayerSlot,
    RUN_TRANSCRIPT_MARK, RecordingJob, RecordingPlan, RunAnswer, RunHead, RunJob, RunLine,
    RunNames, RunPlaces, RunPlayer, RunTranscript, SteamId, Team, Tick,
};

fn named(pairs: &[(&str, &str)]) -> RunNames {
    let owned = |(name, folder): &(&str, &str)| ((*name).to_owned(), (*folder).to_owned());
    RunNames::of(pairs.iter().map(owned).collect(), Vec::new())
}

fn written_as(slot: u8, name: &str) -> RunPlayer {
    RunPlayer {
        slot: PlayerSlot(slot),
        name: name.to_owned(),
    }
}

fn line(call: &str, with: &[&str], answer: RunAnswer) -> RunLine {
    RunLine {
        call: call.to_owned(),
        with: with.iter().map(|word| (*word).to_owned()).collect(),
        answer,
    }
}

fn answered(words: &[&str]) -> RunAnswer {
    RunAnswer::Answer(words.iter().map(|word| (*word).to_owned()).collect())
}

fn a_clip(view: ClipView, viewer: u8) -> ClipRequest {
    ClipRequest {
        round: 3,
        anchor: ClipAnchor::Kill(4),
        subject: PlayerSlot(0),
        view,
        viewer: PlayerSlot(viewer),
        first: Tick(4_000),
        last: Tick(4_400),
        moment: Tick(4_272),
        triggers: Vec::new(),
    }
}

fn a_job() -> RunJob {
    RunJob {
        match_id: MatchId([0xab; 32]),
        demo: "<data>/recording/abababababababab.dem".to_owned(),
        clips_folder: "<data>/clips".to_owned(),
        players: vec![written_as(0, "<player 0>"), written_as(7, "<player 7>")],
        clips: vec![a_clip(ClipView::Own, 0), a_clip(ClipView::Killer, 7)],
        frames_per_second: 120,
        fill_wide: true,
    }
}

fn a_run() -> RunTranscript {
    RunTranscript {
        head: RunHead {
            transcript: RUN_TRANSCRIPT_MARK.to_owned(),
            made: "by hand".to_owned(),
            asked: RunPlaces {
                tools: Some("<hlae>".to_owned()),
                ..RunPlaces::default()
            },
            job: a_job(),
            limit_ms: 600_000,
        },
        lines: vec![
            line(
                "SizeOf",
                &["<hlae>/HLAE.exe"],
                RunAnswer::Failed("not a file".to_owned()),
            ),
            line("Waited", &[], answered(&["2000"])),
        ],
    }
}

fn a_player(slot: u8, name: &str) -> PlayerFact {
    PlayerFact {
        slot: PlayerSlot(slot),
        steam_id: SteamId(76_561_198_000_000_000 + u64::from(slot)),
        name: name.to_owned(),
        team: Team::B,
    }
}

#[test]
fn a_job_is_written_without_its_players_names_and_given_again_as_it_was() {
    let players = [a_player(0, "Mango"), a_player(7, "the one who shot")];
    let plan = RecordingPlan {
        clips: vec![ClipRequest {
            triggers: vec!["death"],
            ..a_clip(ClipView::Own, 0)
        }],
    };
    let settings = ClipSettings {
        frames_per_second: 60,
        fill_wide: false,
        ..ClipSettings::default()
    };
    let given = RecordingJob {
        match_id: MatchId([0xab; 32]),
        demo: Path::new("demos/one.dem"),
        clips: Path::new("clips"),
        players: &players,
        plan: &plan,
        settings: &settings,
    };
    let the_one_who_shot = || vec![written_as(7, "<player 7>")];
    let written = RunJob::of(&given, the_one_who_shot());
    let text = serde_json::to_string(&written).unwrap_or_default();
    assert!(
        !text.contains("Mango") && !text.contains("who shot") && !text.contains("7656"),
        "a transcript has no player's name and no Steam ID: {text}"
    );
    let again = written.given(|job| RunJob::of(job, the_one_who_shot()));
    assert_eq!(
        again, written,
        "what a recorder reads of a job is all there again"
    );
    let names = written.given(|job| (job.players.len(), job.players[0].name.clone()));
    assert_eq!(
        names,
        (1, "<player 7>".to_owned()),
        "the recorder is given the players the transcript has, under its names for them"
    );
}

#[test]
fn a_folder_is_written_by_name_in_every_spelling_windows_and_steam_give_it() {
    let names = named(&[
        ("<steam>", "c:/program files (x86)/steam"),
        ("<home>", r"C:\Users\Ana"),
        ("<data>", r"C:\Users\Ana\AppData\Local\CsMango"),
    ]);
    assert_eq!(
        names.out_of(r"C:\Program Files (x86)\Steam\steamapps"),
        r"<steam>\steamapps",
        "the registry has Steam's path in small letters with forward slashes, Windows does not"
    );
    assert_eq!(
        names.out_of(r#""path"  "C:\\Program Files (x86)\\Steam""#),
        r#""path"  "<steam>""#,
        "Steam's own files double each backslash"
    );
    assert_eq!(
        names.out_of(r"C:\Users\Ana\AppData\Local\CsMango\clips, C:\Users\Ana\Desktop"),
        r"<data>\clips, <home>\Desktop",
        "a folder inside another keeps its own name"
    );
    assert_eq!(
        names.out_of("c:/users/ana/appdata/local/csmango/clips"),
        "<data>/clips",
        "whichever letters and slashes spell the path, the user's name does not stay"
    );
}

#[test]
fn a_folder_named_twice_keeps_its_first_name() {
    let steam = r"C:\Program Files (x86)\Steam";
    let names = named(&[("<steam>", steam), ("<library 1>", steam)]);
    assert_eq!(
        names.out_of(steam),
        "<steam>",
        "Steam's folder is also the first of its libraries"
    );
    let replayed = named(&[("<steam>", "<steam>"), ("<library 1>", "<steam>")]);
    assert_eq!(
        replayed.out_of("<steam>/steamapps"),
        "<steam>/steamapps",
        "a run replayed from a transcript learns the names themselves, and leaves them be"
    );
}

#[test]
fn a_text_that_holds_a_players_name_is_written_as_the_one_given_for_it() {
    let line = |name: &str| format!("spec_player \"{name}\"");
    let names = RunNames::of(Vec::new(), vec![(line("<player 3>"), line("ace"))]);
    assert_eq!(
        names.out_of("spec_player \"ace\"\nmirv_streams record name \"a place\""),
        "spec_player \"<player 3>\"\nmirv_streams record name \"a place\"",
        "the line that names the player is replaced, and no other text that holds its letters"
    );
}

#[test]
fn a_folder_given_with_a_slash_at_its_end_is_the_same_folder() {
    let names = named(&[("<home>", "C:\\Users\\Ana\\"), ("<drive>", "D:\\")]);
    assert_eq!(
        names.out_of(r"C:\Users\Ana\Desktop and D:\Games"),
        r"<home>\Desktop and D:\Games",
        "the slash stays with what follows, and a path as short as a drive is not a name"
    );
}

#[test]
fn a_long_answer_keeps_its_first_and_last_lines() {
    let frames: Vec<String> = (0..100).map(|frame| format!("frame {frame}")).collect();
    let long = line("Ffmpeg", &[], answered(&[&frames.join("\n")]));
    let kept = long.named(&RunNames::default());
    let RunAnswer::Answer(words) = &kept.answer else {
        return;
    };
    let lines: Vec<&str> = words.iter().flat_map(|word| word.lines()).collect();
    assert_eq!(
        (lines.len(), lines.get(29..32)),
        (
            61,
            Some(&["frame 29", "(40 lines left out)", "frame 70"][..])
        ),
        "FFmpeg writes a line a frame, and a run reads the first lines and the last"
    );
    assert_eq!(
        kept.clone().named(&RunNames::default()),
        kept,
        "what was cut once is not cut again when a replayed run is written down"
    );
}

#[test]
fn a_transcript_reads_back_as_it_was_written_and_any_other_file_is_refused() {
    let run = a_run();
    let text = run.text();
    assert_eq!(
        text.lines().nth(1),
        Some(r#"{"call":"SizeOf","with":["<hlae>/HLAE.exe"],"failed":"not a file"}"#),
        "one line for each thing asked, the ask first and then the answer or why there is none"
    );
    assert_eq!(
        RunTranscript::read(&text),
        Ok(run),
        "nothing is lost on the way"
    );
    assert_eq!(
        RunTranscript::read("{\"at_ms\":1,\"event\":\"started\"}\n"),
        Err(1),
        "a line of the log is not the first line of a run"
    );
    assert_eq!(
        RunTranscript::read(&format!("{text}not a line of a run\n")),
        Err(4),
        "the line that is not one of a run is named by its number"
    );
}

#[test]
fn runs_that_differ_only_in_their_slashes_are_the_same_run() {
    let moved = |from: &str, to: &str| line("Rename", &[from, to], answered(&[]));
    let on_windows = moved(r"<data>\clips\take\video.mp4", r"<data>\clips\clip.mp4");
    let elsewhere = moved("<data>/clips/take/video.mp4", "<data>/clips/clip.mp4");
    let (mut windows_run, mut other_run) = (a_run(), a_run());
    windows_run.lines.push(on_windows);
    other_run.lines.push(elsewhere);
    windows_run.head.job.clips_folder = r"<data>\clips".to_owned();
    assert_eq!(
        windows_run.first_difference(&other_run),
        None,
        "paths are joined with a backslash on Windows and a slash elsewhere"
    );
    other_run
        .lines
        .push(line("Waited", &[], answered(&["4000"])));
    assert_eq!(
        windows_run.first_difference(&other_run),
        Some(5),
        "a line more is a difference, at the number the longer run has it"
    );
    other_run.head.job.fill_wide = false;
    assert_eq!(
        windows_run.first_difference(&other_run),
        Some(1),
        "a run of another job differs in its first line"
    );
}
