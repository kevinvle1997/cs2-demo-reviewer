use csmango_engine::{DownloadDriver, Problem, RadarImage, Reply, fetch_radar_images};

/// The replay needs a radar image the app does not have yet.
pub struct FetchRadarImagesController<'a> {
    pub download: &'a dyn DownloadDriver,
}

impl FetchRadarImagesController<'_> {
    /// Every map's image at once: they arrive as one small archive, and the
    /// next map opened is then already there.
    pub fn fetch(&self) -> Result<Reply<Vec<RadarImage>>, Problem> {
        // Nothing keeps diagnostics for a download yet, so the network's text stops here.
        let mut diagnostics = Vec::new();
        let images = fetch_radar_images(self.download, &mut diagnostics)?;
        Ok(Reply::of(images))
    }
}
