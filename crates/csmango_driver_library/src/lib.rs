//! The library folder on disk: stored demos, bundles and the staging area.
//! The one crate that touches zstd and BLAKE3.

mod failure;
mod files;
mod library;

pub use library::open_library;
