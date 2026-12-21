//! Packed demo files, unpacked in memory. Each reader stops a byte past
//! the limit, so a small file that unpacks into something huge costs no
//! more than the limit.

use std::io::Read;

use csmango_engine::{Bytes, DemoPacking, DriverError, Reason};

pub(crate) fn unpacked(
    packing: DemoPacking,
    file: &[u8],
    limit: Bytes,
) -> Result<Vec<u8>, DriverError> {
    match packing {
        DemoPacking::Plain => Ok(file.to_vec()),
        DemoPacking::Zstd => zstd::stream::Decoder::new(file)
            .map_err(broken)
            .and_then(|stream| read_up_to(stream, limit)),
        DemoPacking::Gzip => read_up_to(flate2::read::MultiGzDecoder::new(file), limit),
        DemoPacking::Bzip2 => read_up_to(bzip2_rs::DecoderReader::new(file), limit),
    }
}

fn read_up_to(stream: impl Read, limit: Bytes) -> Result<Vec<u8>, DriverError> {
    let mut demo = Vec::new();
    stream
        .take(limit.0 + 1)
        .read_to_end(&mut demo)
        .map_err(broken)?;
    Ok(demo)
}

fn broken(error: impl std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::PackedDemoBroken(format!("unpacking a demo: {error}")),
    }
}
