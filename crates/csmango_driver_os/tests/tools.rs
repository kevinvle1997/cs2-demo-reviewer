//! HLAE and FFmpeg as the app keeps them, and clips read back through
//! FFmpeg. Reading a clip needs FFmpeg on the path; without it that test
//! says so and passes.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use csmango_driver_os::{install_tools, open_video_driver};
use csmango_engine::{ArchiveFile, VideoAsk};

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("csmango-tools-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

fn file(name: &str, contents: &str) -> ArchiveFile {
    ArchiveFile {
        name: name.to_owned(),
        contents: contents.as_bytes().to_vec(),
    }
}

#[test]
fn tools_are_written_and_replace_the_last_copy_whole() {
    let tools = scratch("replace").join("hlae");
    install_tools(&tools, &[file("HLAE.exe", "old"), file("old.dll", "x")]).expect("installed");

    install_tools(
        &tools,
        &[file("HLAE.exe", "new"), file("ffmpeg/bin/ffmpeg.exe", "f")],
    )
    .expect("installed");

    assert_eq!(
        fs::read_to_string(tools.join("HLAE.exe")).expect("HLAE kept"),
        "new"
    );
    assert!(tools.join("ffmpeg/bin/ffmpeg.exe").is_file());
    assert!(!tools.join("old.dll").exists());
    assert!(!tools.with_extension("old").exists());
    assert!(!tools.with_extension("new").exists());
}

#[test]
fn names_that_climb_out_of_the_folder_are_left_out() {
    let base = scratch("climb");
    let tools = base.join("hlae");

    let files = [
        file("HLAE.exe", "ok"),
        file("../escaped.txt", "no"),
        file("/rooted.txt", "no"),
    ];
    install_tools(&tools, &files).expect("installed");

    assert!(tools.join("HLAE.exe").is_file());
    assert!(!base.join("escaped.txt").exists());
    assert!(!tools.join("rooted.txt").exists());
}

fn ffmpeg_runs() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// One second of FFmpeg's test picture at 60 frames a second, 640 by 360.
fn test_clip(folder: &Path) -> PathBuf {
    let clip = folder.join("clip.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=duration=1:size=640x360:rate=60")
        .args(["-pix_fmt", "yuv420p", "-y"])
        .arg(&clip)
        .status()
        .expect("installed");
    assert!(made.success());
    clip
}

#[test]
fn a_clip_is_read_back_small_and_at_the_rate_asked() {
    if !ffmpeg_runs() {
        // FFmpeg is not on the path: reading a clip is not tried.
        return;
    }
    let folder = scratch("read");
    let clip = test_clip(&folder);
    let ask = VideoAsk {
        file: &clip,
        width: 160,
        height: 120,
        frames_per_second: 30,
    };

    let mut stream = open_video_driver(&folder)
        .open(&ask)
        .expect("the clip opens");
    let frames: Vec<_> = std::iter::from_fn(|| stream.next_frame()).collect();

    assert_eq!(frames.len(), 30);
    let first = &frames[0];
    assert_eq!((first.width, first.height), (160, 120));
    assert_eq!(first.bgra.len(), 160 * 120 * 4);
    // A wide picture in a squarer box sits between black bars.
    assert_eq!(&first.bgra[..4], &[0, 0, 0, 255]);
}

#[test]
fn a_file_that_is_not_a_clip_gives_no_frames() {
    if !ffmpeg_runs() {
        return;
    }
    let folder = scratch("broken");
    let broken = folder.join("broken.mp4");
    fs::write(&broken, "not a video").expect("a broken clip");
    let ask = VideoAsk {
        file: &broken,
        width: 160,
        height: 120,
        frames_per_second: 30,
    };

    let frames = open_video_driver(&folder)
        .open(&ask)
        .map(|mut stream| stream.next_frame());

    assert!(matches!(frames, Ok(None) | Err(_)));
}
