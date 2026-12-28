//! The disk recorded clips take, and what a delete would free. The shell
//! lists the clips folder and removes the files; what to remove, and what
//! is said before and after, is decided here, so the sentence asking
//! "Delete 40 clips?" names the very files that are then deleted.

use std::path::PathBuf;
use std::time::Duration;

/// Clips recorded longer ago than this are old: about a month of matches.
pub const OLD_CLIP_DAYS: u64 = 30;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

/// One recorded clip on disk, as the shell found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptClip {
    pub file: PathBuf,
    pub bytes: u64,
    /// Since the file was last written, which is when it was recorded.
    pub age: Duration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipsToDelete {
    pub files: Vec<PathBuf>,
    pub bytes: u64,
}

impl ClipsToDelete {
    pub fn of(kept: &[KeptClip]) -> Self {
        Self {
            files: kept.iter().map(|clip| clip.file.clone()).collect(),
            bytes: kept.iter().map(|clip| clip.bytes).sum(),
        }
    }

    pub fn add(&mut self, file: PathBuf, bytes: u64) {
        self.files.push(file);
        self.bytes += bytes;
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// "12 clips (340.0 MB)".
    pub fn size_line(&self) -> String {
        format!(
            "{} ({})",
            clips_counted(self.files.len()),
            size_of(self.bytes)
        )
    }
}

/// Every recorded clip, and the old ones among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipSpace {
    pub all: ClipsToDelete,
    pub old: ClipsToDelete,
}

pub fn clip_space(kept: &[KeptClip]) -> ClipSpace {
    let oldest_kept = Duration::from_secs(OLD_CLIP_DAYS * SECONDS_PER_DAY);
    let old: Vec<KeptClip> = kept
        .iter()
        .filter(|clip| clip.age > oldest_kept)
        .cloned()
        .collect();
    ClipSpace {
        all: ClipsToDelete::of(kept),
        old: ClipsToDelete::of(&old),
    }
}

/// What Settings > Clips asks to delete by itself: clips older than
/// `after_days`, then the oldest until the rest fit in `most_gb`. A 0
/// asks for nothing.
pub fn over_limits(kept: &[KeptClip], after_days: u16, most_gb: u16) -> ClipsToDelete {
    let mut oldest_first: Vec<&KeptClip> = kept.iter().collect();
    oldest_first.sort_by_key(|clip| std::cmp::Reverse(clip.age));
    let too_old = Duration::from_secs(u64::from(after_days) * SECONDS_PER_DAY);
    let most = u64::from(most_gb) * BYTES_PER_GB;
    let mut left: u64 = kept.iter().map(|clip| clip.bytes).sum();
    let mut over = ClipsToDelete::default();
    for clip in oldest_first {
        let old = after_days > 0 && clip.age > too_old;
        let too_big = most_gb > 0 && left > most;
        if old || too_big {
            over.add(clip.file.clone(), clip.bytes);
            left -= clip.bytes;
        }
    }
    over
}

/// A gigabyte as Windows shows disk sizes: 1024 to the third.
const BYTES_PER_GB: u64 = 1024 * 1024 * 1024;

/// What a delete did. A file that could not be removed is counted and
/// said, never dropped quietly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipsDeleted {
    pub deleted: usize,
    pub freed: u64,
    pub left: usize,
}

pub fn deleted_sentence(done: &ClipsDeleted) -> String {
    let mut said = if done.deleted == 0 {
        "No clips deleted.".to_owned()
    } else {
        format!(
            "Deleted {}, freed {}.",
            clips_counted(done.deleted),
            size_of(done.freed)
        )
    };
    if done.left > 0 {
        said += &format!(
            " {} couldn't be deleted. Close the player and retry.",
            clips_counted(done.left)
        );
    }
    said
}

pub fn clips_counted(count: usize) -> String {
    if count == 1 {
        "1 clip".to_owned()
    } else {
        format!("{count} clips")
    }
}

/// "18.3 MB", or "2.4 GB" from a thousand megabytes on.
pub fn size_of(bytes: u64) -> String {
    const MEGABYTE: f64 = 1024.0 * 1024.0;
    const GIGABYTE: f64 = 1024.0 * MEGABYTE;
    let bytes = bytes as f64;
    if bytes >= 1000.0 * MEGABYTE {
        format!("{:.1} GB", bytes / GIGABYTE)
    } else {
        format!("{:.1} MB", bytes / MEGABYTE)
    }
}
