use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use csmango_engine::{Bytes, DriverError, FileFacts, MatchId, PackLevel};

use crate::failure::{damaged, read_failed, stored_demo_unread, write_failed};

/// Packing the demo is the largest share of an import's work, half of it
/// at level 9, the spec's first pick. Level 6, Balanced, does a third less
/// of that work with half the working memory, for a file 2% larger: 1.1 MB
/// on an 84 MB demo that packs to 51 MB. Level 3 is zstd's own default and
/// faster again; 12 is where its gains flatten before the slow levels.
/// Demos packed at any level read the same.
pub(crate) fn zstd_level(level: PackLevel) -> i32 {
    match level {
        PackLevel::Fast => 3,
        PackLevel::Balanced => 6,
        PackLevel::Smallest => 12,
    }
}

/// Compression splits a demo into pieces and packs them on this many threads
/// at most, with the same level and nearly the same size as on one thread.
/// Past eight, a demo has too few pieces to keep more busy, and each thread
/// holds a piece in memory.
const MOST_COMPRESSION_THREADS: usize = 8;

/// On Windows a virus scanner or the search indexer opens a file moments
/// after it is written, and nothing it has open can be renamed or removed.
/// It lets go well inside a second, so a refused rename or removal is tried
/// again for that long.
const TRIES: u32 = 10;
const BETWEEN_TRIES: Duration = Duration::from_millis(100);

pub(crate) fn size_if_present(file: &Path) -> Result<Option<Bytes>, DriverError> {
    match fs::metadata(file) {
        Ok(metadata) => Ok(Some(Bytes(metadata.len()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(read_failed(file, &error)),
    }
}

pub(crate) fn text_if_present(file: &Path) -> Result<Option<String>, DriverError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(read_failed(file, &error)),
    }
}

pub(crate) fn folders_in(folder: &Path) -> Result<Vec<PathBuf>, DriverError> {
    let entries = fs::read_dir(folder).map_err(|error| read_failed(folder, &error))?;
    let mut folders = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| read_failed(folder, &error))?.path();
        if path.is_dir() {
            folders.push(path);
        }
    }
    Ok(folders)
}

pub(crate) fn names_in(folder: &Path) -> Result<Vec<String>, DriverError> {
    let entries = fs::read_dir(folder).map_err(|error| read_failed(folder, &error))?;
    let mut names = Vec::new();
    for entry in entries {
        let name = entry.map_err(|error| read_failed(folder, &error))?;
        names.push(name.file_name().to_string_lossy().into_owned());
    }
    Ok(names)
}

pub(crate) fn make_folder(folder: &Path) -> Result<(), DriverError> {
    fs::create_dir_all(folder).map_err(|error| write_failed(folder, &error))
}

pub(crate) fn remove_folder(folder: &Path) -> Result<(), DriverError> {
    match patiently(|| fs::remove_dir_all(folder)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(write_failed(folder, &error)),
    }
}

pub(crate) fn remove_file(file: &Path) -> Result<(), DriverError> {
    match patiently(|| fs::remove_file(file)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(write_failed(file, &error)),
    }
}

pub(crate) fn move_into_place(from: &Path, to: &Path) -> Result<(), DriverError> {
    if let Some(parent) = to.parent() {
        make_folder(parent)?;
    }
    patiently(|| fs::rename(from, to)).map_err(|error| write_failed(to, &error))
}

fn patiently(mut change: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match change() {
            Err(error) if tries < TRIES && is_held_for_a_moment(&error) => {
                thread::sleep(BETWEEN_TRIES);
                tries += 1;
            }
            changed => return changed,
        }
    }
}

fn is_held_for_a_moment(error: &io::Error) -> bool {
    // Windows' sharing violation and lock violation, which have no kind of
    // their own.
    let held_open = matches!(error.raw_os_error(), Some(32 | 33));
    // A folder is "not empty" while a file removed from it is still open.
    let refused = matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::DirectoryNotEmpty
    );
    cfg!(windows) && (held_open || refused)
}

pub(crate) fn write_file(file: &Path, contents: &[u8]) -> Result<(), DriverError> {
    // The sync goes through the handle that wrote: Windows refuses to flush
    // a file opened only for reading.
    let written = File::create(file).and_then(|mut out| {
        out.write_all(contents)?;
        out.sync_all()
    });
    written.map_err(|error| write_failed(file, &error))
}

pub(crate) fn compress_demo(demo: &[u8], file: &Path, level: PackLevel) -> Result<(), DriverError> {
    let compressed = File::create(file)
        .and_then(|out| {
            let mut encoder = zstd::stream::Encoder::new(out, zstd_level(level))?;
            encoder.multithread(compression_threads())?;
            encoder.write_all(demo)?;
            encoder.finish()
        })
        .and_then(|out| out.sync_all());
    compressed.map_err(|error| write_failed(file, &error))
}

fn compression_threads() -> u32 {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let threads = cores.min(MOST_COMPRESSION_THREADS);
    u32::try_from(threads).unwrap_or(1)
}

pub(crate) fn unpack_demo(stored: &Path, to: &Path) -> Result<(), DriverError> {
    if let Some(folder) = to.parent() {
        make_folder(folder)?;
    }
    let mut demo = File::open(stored)
        .and_then(zstd::stream::Decoder::new)
        .map_err(|error| stored_demo_unread(stored, &error))?;
    let written = File::create(to).and_then(|mut out| io::copy(&mut demo, &mut out));
    written
        .map(|_| ())
        .map_err(|error| write_failed(to, &error))
}

pub(crate) fn read_stored_demo(stored: &Path) -> Result<Vec<u8>, DriverError> {
    File::open(stored)
        .and_then(zstd::stream::decode_all)
        .map_err(|error| stored_demo_unread(stored, &error))
}

pub(crate) fn check_stored_demo(file: &Path, id: MatchId) -> Result<(), DriverError> {
    let mut hasher = blake3::Hasher::new();
    let hashed = File::open(file)
        .and_then(zstd::stream::Decoder::new)
        .and_then(|mut demo| io::copy(&mut demo, &mut hasher));
    hashed.map_err(|error| read_failed(file, &error))?;
    let is_the_demo = *hasher.finalize().as_bytes() == id.0;
    if !is_the_demo {
        return Err(damaged(
            file,
            "the stored demo does not read back as written",
        ));
    }
    Ok(())
}

pub(crate) fn file_facts(file: &Path) -> Result<FileFacts, DriverError> {
    let mut hasher = blake3::Hasher::new();
    let bytes = File::open(file)
        .and_then(|mut contents| io::copy(&mut contents, &mut hasher))
        .map_err(|error| read_failed(file, &error))?;
    Ok(FileFacts {
        bytes,
        digest: hasher.finalize().to_hex().to_string(),
    })
}
