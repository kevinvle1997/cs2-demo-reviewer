use std::io::{Cursor, Read};

use csmango_engine::{ArchiveFile, Bytes, DriverError};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::failure::failed;

/// Every file in the archive, in the archive's order. Folders are left out.
/// A file larger than the limit fails the whole archive: what was asked for
/// has no such file in it.
pub(crate) fn unpacked(archive: Vec<u8>, limit: Bytes) -> Result<Vec<ArchiveFile>, DriverError> {
    let mut archive = ZipArchive::new(Cursor::new(archive))
        .map_err(|error| failed("opening the archive", &error))?;
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let file = file_at(&mut archive, index, limit)
            .map_err(|error| failed("unpacking the archive", &error))?;
        files.extend(file);
    }
    Ok(files)
}

fn file_at(
    archive: &mut ZipArchive<Cursor<Vec<u8>>>,
    index: usize,
    limit: Bytes,
) -> Result<Option<ArchiveFile>, ZipError> {
    let mut file = archive.by_index(index)?;
    if !file.is_file() {
        return Ok(None);
    }
    let name = file.name()?.into_owned();
    // The size an archive states is not trusted: reading stops at the limit.
    let mut contents = Vec::new();
    let read = file
        .by_ref()
        .take(limit.0.saturating_add(1))
        .read_to_end(&mut contents)?;
    if read as u64 > limit.0 {
        return Err(ZipError::InvalidArchive(
            "a file is larger than the limit".into(),
        ));
    }
    Ok(Some(ArchiveFile { name, contents }))
}
