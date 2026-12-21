use csmango_engine::{DownloadDriver, Problem, RadarImage, Reply, fetch_radar_images};

pub struct FetchRadarImagesController<'a> {
    pub download: &'a dyn DownloadDriver,
}

impl FetchRadarImagesController<'_> {
    pub fn fetch(&self) -> Result<Reply<Vec<RadarImage>>, Problem> {
        // Nothing keeps diagnostics for a download yet, so the network's text stops here.
        let mut diagnostics = Vec::new();
        let images = fetch_radar_images(self.download, &mut diagnostics)?;
        Ok(Reply::of(images))
    }
}
