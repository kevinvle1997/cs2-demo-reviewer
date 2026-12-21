#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoPacking {
    Plain,
    Zstd,
    Gzip,
    Bzip2,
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
