//! The download driver: one zip archive fetched over HTTPS and unpacked in
//! memory. Requests block the thread that makes them.

mod failure;
mod unpack;

use std::time::Duration;

use csmango_engine::{ArchiveFile, ArchiveRequest, DownloadDriver, DriverError};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::failure::failed;
use crate::unpack::unpacked;

/// A whole download may take this long. The archives are a few megabytes,
/// so a minute covers a slow connection and ends one that hangs.
const DOWNLOAD_TIME_LIMIT: Duration = Duration::from_secs(60);

/// Opens the driver. Nothing touches the network until an archive is asked for.
pub fn open_download_driver() -> Box<dyn DownloadDriver> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent = Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .timeout_global(Some(DOWNLOAD_TIME_LIMIT))
        .build()
        .into();
    Box::new(HttpsDownloads { agent })
}

struct HttpsDownloads {
    agent: Agent,
}

impl DownloadDriver for HttpsDownloads {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        let mut response = self
            .agent
            .get(request.url)
            .call()
            .map_err(|error| failed("asking for the archive", &error))?;
        let archive = response
            .body_mut()
            .with_config()
            .limit(request.limit.0)
            .read_to_vec()
            .map_err(|error| failed("receiving the archive", &error))?;
        unpacked(archive, request.limit)
    }
}

/// Unpacks an archive that is already in memory, as a download would be.
/// The tests use it, so that they need no network.
pub fn unpack_archive(
    archive: Vec<u8>,
    request: ArchiveRequest<'_>,
) -> Result<Vec<ArchiveFile>, DriverError> {
    unpacked(archive, request.limit)
}
