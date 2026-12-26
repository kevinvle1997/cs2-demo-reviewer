use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoPacking {
    Plain,
    Zstd,
    Gzip,
    Bzip2,
}

/// An archive holds files rather than one packed demo, so the demo in it
/// is not read: the user unpacks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Archive {
    #[default]
    #[serde(rename = "zip")]
    Zip,
    #[serde(rename = "rar")]
    Rar,
    #[serde(rename = "7z")]
    SevenZip,
}

pub fn archive_of(start: &[u8]) -> Option<Archive> {
    const ZIP: &[u8] = b"PK\x03\x04";
    const RAR: &[u8] = b"Rar!\x1a\x07";
    const SEVEN_ZIP: &[u8] = &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
    let known = [
        (ZIP, Archive::Zip),
        (RAR, Archive::Rar),
        (SEVEN_ZIP, Archive::SevenZip),
    ];
    let mut archives = known.into_iter();
    archives
        .find(|(magic, _)| start.starts_with(magic))
        .map(|(_, archive)| archive)
}

/// Every packing reads as what its first bytes say. Anything that starts
/// otherwise is treated as a plain demo, which the parser then accepts or
/// refuses.
pub fn packing_of(start: &[u8]) -> DemoPacking {
    const ZSTD: &[u8] = &[0x28, 0xB5, 0x2F, 0xFD];
    const GZIP: &[u8] = &[0x1F, 0x8B];
    const BZIP2: &[u8] = b"BZh";
    let known = [
        (ZSTD, DemoPacking::Zstd),
        (GZIP, DemoPacking::Gzip),
        (BZIP2, DemoPacking::Bzip2),
    ];
    let mut packings = known.into_iter();
    packings
        .find(|(magic, _)| start.starts_with(magic))
        .map_or(DemoPacking::Plain, |(_, packing)| packing)
}
