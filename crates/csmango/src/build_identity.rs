/// The commit this build was made from, as CI hands it to the compiler. A
/// build made on a dev box has none.
pub(crate) const BUILD_COMMIT: Option<&str> = option_env!("CSMANGO_BUILD_COMMIT");

/// What tells this build from another: its commit, or the package version
/// where it has none. Two builds are only ever asked whether they are the
/// same one, never which is newer.
pub(crate) const APP_VERSION: &str = match BUILD_COMMIT {
    Some(commit) => commit,
    None => env!("CARGO_PKG_VERSION"),
};
