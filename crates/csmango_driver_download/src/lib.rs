mod failure;
mod unpack;

use csmango_engine::{ApiRequest, ArchiveFile, ArchiveRequest, DownloadDriver, DriverError};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::failure::not_downloaded;
pub use crate::failure::status_reason;
use crate::unpack::unpacked;

pub fn open_download_driver() -> Box<dyn DownloadDriver> {
    Box::new(HttpsDownloads {
        agent: agent(true),
        plain_agent: agent(false),
    })
}

fn agent(https_only: bool) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(https_only)
        .build()
        .into()
}

struct HttpsDownloads {
    agent: Agent,
    /// For the one kind of server that has no https: Valve's replay
    /// servers. The engine names the address.
    plain_agent: Agent,
}

impl DownloadDriver for HttpsDownloads {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        let archive = self.file(request)?;
        unpacked(archive, request.limit)
    }

    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        downloaded(&self.agent, request)
    }

    fn api_text(&self, request: ApiRequest<'_>) -> Result<String, DriverError> {
        let mut response = self
            .agent
            .get(request.url)
            .header("Authorization", &format!("Bearer {}", request.bearer))
            .header("Accept", "application/json")
            .config()
            .timeout_global(Some(request.time_limit))
            .build()
            .call()
            .map_err(|error| not_downloaded(&error))?;
        response
            .body_mut()
            .with_config()
            .limit(request.limit.0)
            .read_to_string()
            .map_err(|error| not_downloaded(&error))
    }

    fn plain_http_file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        downloaded(&self.plain_agent, request)
    }
}

fn downloaded(agent: &Agent, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
    let mut response = agent
        .get(request.url)
        .config()
        .timeout_global(Some(request.time_limit))
        .build()
        .call()
        .map_err(|error| not_downloaded(&error))?;
    response
        .body_mut()
        .with_config()
        .limit(request.limit.0)
        .read_to_vec()
        .map_err(|error| not_downloaded(&error))
}

/// Unpacks an archive that is already in memory, as a download would be.
/// The tests use it, so that they need no network.
pub fn unpack_archive(
    archive: Vec<u8>,
    request: ArchiveRequest<'_>,
) -> Result<Vec<ArchiveFile>, DriverError> {
    unpacked(archive, request.limit)
}
