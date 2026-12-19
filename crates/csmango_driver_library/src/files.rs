use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use csmango_engine::{Bytes, DriverError, FileFacts, MatchId};

use crate::failure::{damaged, read_failed, write_failed};

/// Level 9 is the spec's pick for stored demos: written once, read rarely.
const DEMO_COMPRESSION_LEVEL: i32 = 9;

/// The size of a file, or `None` when there is no such file.
pub(crate) fn size_if_present(file: &Path) -> Result<Option<Bytes>, DriverError> {
    match fs::metadata(file) {
        Ok(metadata) => Ok(Some(Bytes(metadata.len()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(read_failed(file, &error)),
    }
}

/// A file's text, or `None` when there is no such file.
pub(crate) fn text_if_present(file: &Path) -> Result<Option<String>, DriverError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(read_failed(file, &error)),
    }
}

/// The folders directly inside a folder.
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

pub(crate) fn make_folder(folder: &Path) -> Result<(), DriverError> {
    fs::create_dir_all(folder).map_err(|error| write_failed(folder, &error))
}

/// Removes a folder and what is in it. A folder that is not there is fine.
pub(crate) fn remove_folder(folder: &Path) -> Result<(), DriverError> {
    match fs::remove_dir_all(folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(write_failed(folder, &error)),
    }
}

pub(crate) fn move_into_place(from: &Path, to: &Path) -> Result<(), DriverError> {
    if let Some(parent) = to.parent() {
        make_folder(parent)?;
    }
    fs::rename(from, to).map_err(|error| write_failed(to, &error))
}

/// Writes a whole file and waits until the disk has it.
pub(crate) fn write_file(file: &Path, contents: &[u8]) -> Result<(), DriverError> {
    // The sync goes through the handle that wrote: Windows refuses to flush
    // a file opened only for reading.
    let written = File::create(file).and_then(|mut out| {
        out.write_all(contents)?;
        out.sync_all()
    });
    written.map_err(|error| write_failed(file, &error))
}

pub(crate) fn compress_demo(demo: &[u8], file: &Path) -> Result<(), DriverError> {
    let compressed = File::create(file)
        .and_then(|mut out| {
            zstd::stream::copy_encode(demo, &mut out, DEMO_COMPRESSION_LEVEL)?;
            Ok(out)
        })
        .and_then(|out| out.sync_all());
    compressed.map_err(|error| write_failed(file, &error))
}

/// Writes a stored demo out uncompressed, making the folder it goes in.
pub(crate) fn unpack_demo(stored: &Path, to: &Path) -> Result<(), DriverError> {
    if let Some(folder) = to.parent() {
        make_folder(folder)?;
    }
    let mut demo = File::open(stored)
        .and_then(zstd::stream::Decoder::new)
        .map_err(|error| read_failed(stored, &error))?;
    let written = File::create(to).and_then(|mut out| io::copy(&mut demo, &mut out));
    written
        .map(|_| ())
        .map_err(|error| write_failed(to, &error))
}

pub(crate) fn read_stored_demo(stored: &Path) -> Result<Vec<u8>, DriverError> {
    File::open(stored)
        .and_then(zstd::stream::decode_all)
        .map_err(|error| read_failed(stored, &error))
}

/// Reads a stored demo back and checks it is the demo the match ID names.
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
        .and_then(|mut contents| copy_all(&mut contents, &mut hasher))
        .map_err(|error| read_failed(file, &error))?;
    Ok(FileFacts {
        bytes,
        digest: hasher.finalize().to_hex().to_string(),
    })
}

fn copy_all(from: &mut impl Read, hasher: &mut blake3::Hasher) -> io::Result<u64> {
    io::copy(from, hasher)
}
