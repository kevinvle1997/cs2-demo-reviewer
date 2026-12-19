//! The download driver: one zip archive fetched over HTTPS and unpacked in
//! memory. Requests block the thread that makes them.

mod failure;
mod unpack;

use csmango_engine::{ArchiveFile, ArchiveRequest, DownloadDriver, DriverError};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::failure::failed;
use crate::unpack::unpacked;

/// Opens the driver. Nothing touches the network until an archive is asked for.
pub fn open_download_driver() -> Box<dyn DownloadDriver> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent = Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .build()
        .into();
    Box::new(HttpsDownloads { agent })
}

struct HttpsDownloads {
    agent: Agent,
}

impl DownloadDriver for HttpsDownloads {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        let archive = self.file(request)?;
        unpacked(archive, request.limit)
    }

    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        let mut response = self
            .agent
            .get(request.url)
            .config()
            .timeout_global(Some(request.time_limit))
            .build()
            .call()
            .map_err(|error| failed("asking for the file", &error))?;
        response
            .body_mut()
            .with_config()
            .limit(request.limit.0)
            .read_to_vec()
            .map_err(|error| failed("receiving the file", &error))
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
