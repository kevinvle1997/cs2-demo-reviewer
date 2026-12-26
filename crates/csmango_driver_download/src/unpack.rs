use std::io::{Cursor, Read};

use csmango_engine::{ArchiveFile, Bytes, DriverError};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::failure::failed;

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
/// The gzip header's fixed part: magic, method, flags, time, extra flags, system.
const GZIP_HEADER: usize = 10;
const GZIP_DEFLATE: u8 = 8;
const GZIP_HAS_CRC: u8 = 0b0000_0010;
const GZIP_HAS_EXTRA: u8 = 0b0000_0100;
const GZIP_HAS_NAME: u8 = 0b0000_1000;
const GZIP_HAS_COMMENT: u8 = 0b0001_0000;
/// A tar is 512-byte blocks: a header block, then the file's blocks.
const TAR_BLOCK: usize = 512;
const TAR_NAME: std::ops::Range<usize> = 0..100;
const TAR_SIZE: std::ops::Range<usize> = 124..136;
const TAR_KIND: usize = 156;
const TAR_PREFIX: std::ops::Range<usize> = 345..500;
/// A tar packs a whole package, so it may unpack to this many times the
/// limit on one file before it is refused.
const TAR_FILES_LIMIT: u64 = 8;

pub(crate) fn unpacked(archive: Vec<u8>, limit: Bytes) -> Result<Vec<ArchiveFile>, DriverError> {
    if archive.starts_with(&GZIP_MAGIC) {
        return tar_files(&gunzipped(&archive, limit)?, limit);
    }
    zip_files(archive, limit)
}

fn zip_files(archive: Vec<u8>, limit: Bytes) -> Result<Vec<ArchiveFile>, DriverError> {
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

/// The deflate stream inside a gzip file, past the header's optional parts.
fn gunzipped(archive: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError> {
    let broken = || failed("opening the archive", &"the gzip header is cut short");
    let header = archive.get(..GZIP_HEADER).ok_or_else(broken)?;
    if header[2] != GZIP_DEFLATE {
        return Err(failed(
            "opening the archive",
            &"it is not packed with deflate",
        ));
    }
    let flags = header[3];
    let mut at = GZIP_HEADER;
    if flags & GZIP_HAS_EXTRA != 0 {
        let length = archive.get(at..at + 2).ok_or_else(broken)?;
        at += 2 + usize::from(u16::from_le_bytes([length[0], length[1]]));
    }
    for has_text in [GZIP_HAS_NAME, GZIP_HAS_COMMENT] {
        if flags & has_text != 0 {
            let text = archive.get(at..).ok_or_else(broken)?;
            at += text.iter().position(|byte| *byte == 0).ok_or_else(broken)? + 1;
        }
    }
    if flags & GZIP_HAS_CRC != 0 {
        at += 2;
    }
    let deflated = archive.get(at..).ok_or_else(broken)?;
    let most = usize::try_from(limit.0.saturating_mul(TAR_FILES_LIMIT)).unwrap_or(usize::MAX);
    decompress_to_vec_with_limit(deflated, most)
        .map_err(|error| failed("unpacking the archive", &error))
}

/// The regular files of a ustar archive. Links, folders and the extended
/// headers some tools add are passed over.
fn tar_files(tar: &[u8], limit: Bytes) -> Result<Vec<ArchiveFile>, DriverError> {
    let broken = |why: &str| failed("unpacking the archive", &why);
    let mut files = Vec::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + TAR_BLOCK) {
        let is_end = header.iter().all(|byte| *byte == 0);
        if is_end {
            break;
        }
        let size = tar_size(&header[TAR_SIZE]).ok_or_else(|| broken("a size is not a number"))?;
        if size > limit.0 {
            return Err(broken("a file is larger than the limit"));
        }
        let size = usize::try_from(size).map_err(|_| broken("a file is larger than the limit"))?;
        let start = at + TAR_BLOCK;
        let contents = tar
            .get(start..start + size)
            .ok_or_else(|| broken("a file is cut short"))?;
        let is_file = matches!(header[TAR_KIND], b'0' | 0);
        if is_file {
            files.push(ArchiveFile {
                name: tar_name(header),
                contents: contents.to_vec(),
            });
        }
        at = start + size.div_ceil(TAR_BLOCK) * TAR_BLOCK;
    }
    Ok(files)
}

fn tar_size(field: &[u8]) -> Option<u64> {
    let digits = text_of(field);
    let digits = digits.trim();
    if digits.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(digits, 8).ok()
}

fn tar_name(header: &[u8]) -> String {
    let name = text_of(&header[TAR_NAME]);
    let prefix = text_of(&header[TAR_PREFIX]);
    if prefix.is_empty() {
        return name;
    }
    format!("{prefix}/{name}")
}

fn text_of(field: &[u8]) -> String {
    let end = field
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}
