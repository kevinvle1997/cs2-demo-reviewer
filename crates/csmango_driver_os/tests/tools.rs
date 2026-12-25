use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use csmango_driver_os::{
    fill_clip, frame_size_in, gather_take, install_tools, next_jpeg, open_video_driver,
};
use csmango_engine::{ArchiveFile, ClipOutcome, FrameFormat, FramePixels, ReadFor, VideoAsk};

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

#[cfg(windows)]
#[test]
fn tools_in_use_are_never_left_half_replaced() {
    let tools = scratch("in_use").join("hlae");
    install_tools(&tools, &[file("HLAE.exe", "old"), file("old.dll", "x")]).expect("installed");
    // A file held open, as HLAE's own is while it runs. Windows may
    // refuse to move the folder such a file is in.
    let in_use = fs::File::open(tools.join("HLAE.exe")).expect("the tool opens");
    let installed = install_tools(&tools, &[file("HLAE.exe", "new")]);
    drop(in_use);

    let kept = fs::read_to_string(tools.join("HLAE.exe")).expect("HLAE is still there");
    match installed {
        Ok(()) => {
            assert_eq!(
                kept, "new",
                "an install that went through left the new tools"
            );
            assert!(!tools.join("old.dll").exists(), "and none of the old ones");
        }
        Err(_) => {
            assert_eq!(
                kept, "old",
                "an install that was refused left the old tools"
            );
            assert!(tools.join("old.dll").is_file(), "and all of them");
        }
    }
    install_tools(&tools, &[file("HLAE.exe", "newer")]).expect("installed once let go");
    assert_eq!(
        fs::read_to_string(tools.join("HLAE.exe")).expect("HLAE kept"),
        "newer"
    );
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
#[ignore = "needs FFmpeg on PATH"]
fn a_clip_is_read_back_small_and_at_the_rate_asked() {
    let folder = scratch("read");
    let clip = test_clip(&folder);
    let ask = VideoAsk {
        file: &clip,
        width: 160,
        height: 120,
        frames_per_second: 30,
        format: FrameFormat::Bgra,
        read_for: ReadFor::Now,
    };

    let mut stream = open_video_driver(&folder)
        .open(&ask)
        .expect("the clip opens");
    let frames: Vec<_> = std::iter::from_fn(|| stream.next_frame()).collect();

    assert_eq!(frames.len(), 30);
    let first = &frames[0];
    assert_eq!((first.width, first.height), (160, 120));
    let FramePixels::Bgra(bgra) = &first.pixels else {
        panic!("raw pixels were asked for");
    };
    assert_eq!(bgra.len(), 160 * 120 * 4);
    assert_eq!(&bgra[..4], &[0, 0, 0, 255]);
}

#[test]
#[ignore = "needs FFmpeg on PATH"]
fn a_file_that_is_not_a_clip_gives_no_frames() {
    let folder = scratch("broken");
    let broken = folder.join("broken.mp4");
    fs::write(&broken, "not a video").expect("a broken clip");
    let ask = VideoAsk {
        file: &broken,
        width: 160,
        height: 120,
        frames_per_second: 30,
        format: FrameFormat::Bgra,
        read_for: ReadFor::Now,
    };

    let frames = open_video_driver(&folder)
        .open(&ask)
        .map(|mut stream| stream.next_frame());

    assert!(matches!(frames, Ok(None) | Err(_)));
}

fn barred_clip(folder: &Path) -> PathBuf {
    let clip = folder.join("barred.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("color=c=white:duration=1:size=480x360:rate=30")
        .args(["-vf", "pad=640:360:80:0:black"])
        .args(["-pix_fmt", "yuv420p", "-y"])
        .arg(&clip)
        .status()
        .expect("installed");
    assert!(made.success());
    clip
}

fn frame_size(clip: &Path) -> (u32, u32) {
    let said = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(clip)
        .output()
        .expect("installed");
    frame_size_in(&String::from_utf8_lossy(&said.stderr)).expect("a video stream")
}

#[test]
#[ignore = "needs FFmpeg on PATH"]
fn a_clip_between_black_bars_is_cut_free_and_widened_to_fill_16_9() {
    let folder = scratch("fill");
    let barred = barred_clip(&folder);
    let bytes = fill_clip(Path::new("ffmpeg"), &barred).expect("the clip is filled");
    assert!(bytes > 0);
    assert_eq!(
        frame_size(&barred),
        (640, 360),
        "16:9 again, at the same height"
    );
    let ask = VideoAsk {
        file: &barred,
        width: 64,
        height: 36,
        frames_per_second: 30,
        format: FrameFormat::Bgra,
        read_for: ReadFor::Now,
    };
    let mut stream = open_video_driver(&folder)
        .open(&ask)
        .expect("the clip opens");
    let first = stream.next_frame().expect("a frame");
    assert!(
        matches!(&first.pixels, FramePixels::Bgra(bgra) if bgra[..3].iter().all(|&channel| channel > 100)),
        "no bar left"
    );

    let wide = test_clip(&folder);
    let before = fs::read(&wide).expect("written");
    fill_clip(Path::new("ffmpeg"), &wide).expect("nothing to do");
    assert_eq!(
        fs::read(&wide).expect("kept"),
        before,
        "a 16:9 clip is not touched"
    );
}

#[test]
#[ignore = "needs FFmpeg on PATH"]
fn a_clip_is_read_back_as_one_jpeg_a_frame() {
    let folder = scratch("jpeg");
    let clip = test_clip(&folder);
    let ask = VideoAsk {
        file: &clip,
        width: 1280,
        height: 720,
        frames_per_second: 30,
        format: FrameFormat::Jpeg { quality: 3 },
        read_for: ReadFor::Later,
    };
    let mut stream = open_video_driver(&folder)
        .open(&ask)
        .expect("the clip opens");
    let frames: Vec<_> = std::iter::from_fn(|| stream.next_frame()).collect();
    assert_eq!(frames.len(), 30, "every frame, none split or run together");
    for frame in &frames {
        let FramePixels::Jpeg(jpeg) = &frame.pixels else {
            panic!("JPEG was asked for");
        };
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "starts a JPEG");
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xFF, 0xD9], "ends it");
        assert!(jpeg.len() < 400_000, "far smaller than raw 720p");
    }
}

#[test]
fn jpegs_run_together_are_split_at_each_end_marker() {
    let one = [0xFF, 0xD8, 0x01, 0xFF, 0x00, 0x02, 0xFF, 0xFF, 0xD9];
    let two = [0xFF, 0xD8, 0x03, 0xFF, 0xD0, 0x04, 0xFF, 0xD9];
    let stream: Vec<u8> = one.iter().chain(&two).copied().collect();
    let mut input = std::io::BufReader::new(&stream[..]);
    assert_eq!(
        next_jpeg(&mut input).as_deref(),
        Some(&one[..]),
        "a stuffed 0xFF and fill bytes do not end it"
    );
    assert_eq!(
        next_jpeg(&mut input).as_deref(),
        Some(&two[..]),
        "a restart marker does not end it"
    );
    assert_eq!(next_jpeg(&mut input), None, "the end of the stream");
}

fn recorded_take(folder: &Path) -> (PathBuf, PathBuf) {
    let take = folder.join("take");
    let recorded = take.join("take0000").join("video.mp4");
    fs::create_dir_all(recorded.parent().expect("the recording is in a folder"))
        .expect("the take folder is made");
    fs::write(&recorded, "new").expect("the take is written");
    (take, recorded)
}

#[test]
fn a_new_take_replaces_the_old_clip_and_its_folder_goes() {
    let folder = scratch("take_replaces");
    let (take, _) = recorded_take(&folder);
    let kept = folder.join("clip.mp4");
    fs::write(&kept, "old clip").expect("the old clip is written");
    assert_eq!(
        gather_take(&take, &kept),
        ClipOutcome::Recorded { bytes: 3 },
        "the new take is the clip now"
    );
    assert_eq!(
        fs::read_to_string(&kept).expect("the clip reads"),
        "new",
        "the clip file holds the new take"
    );
    assert!(!take.exists(), "what the game left beside the clip goes");
}

#[test]
fn a_take_that_cannot_replace_the_old_clip_is_kept_and_said() {
    let folder = scratch("take_not_replaced");
    let (take, recorded) = recorded_take(&folder);
    // A folder in the clip's place cannot be renamed over, as an open file on
    // Windows cannot.
    let kept = folder.join("clip.mp4");
    fs::create_dir_all(kept.join("inside")).expect("the stand-in is made");
    assert_eq!(
        gather_take(&take, &kept),
        ClipOutcome::NotReplaced,
        "the user is told the clip was recorded but not kept, not that it is missing"
    );
    assert!(
        recorded.is_file(),
        "the new recording is still in its take folder"
    );
    assert!(kept.join("inside").exists(), "the old clip is left whole");
}
