//! Packed demos: a demo can arrive compressed, the way Valve, FACEIT and
//! people who share demos send them. Which packing it is comes from its
//! first bytes, never from its name, and it is unpacked before anything
//! else reads it.

/// How a demo file is packed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoPacking {
    /// A demo as the game writes it.
    Plain,
    /// `.dem.zst`: the library's own copies, and FACEIT's downloads.
    Zstd,
    /// `.dem.gz`.
    Gzip,
    /// `.dem.bz2`: Valve's match downloads.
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
