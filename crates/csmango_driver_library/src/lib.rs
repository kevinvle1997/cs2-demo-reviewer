//! The library folder on disk: stored demos, bundles and the staging area.
//! The one crate that touches zstd, BLAKE3 and the formats demos arrive
//! packed in.

mod failure;
mod files;
mod library;
mod unpack;

pub use library::open_library;
