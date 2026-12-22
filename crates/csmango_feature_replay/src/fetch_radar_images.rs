use csmango_engine::{DownloadDriver, Problem, RadarImage, Reply, fetch_radar_images};

pub struct FetchRadarImagesController<'a> {
    pub download: &'a dyn DownloadDriver,
}

impl FetchRadarImagesController<'_> {
    pub fn fetch(&self) -> Result<Reply<Vec<RadarImage>>, Problem> {
        let images = fetch_radar_images(self.download)?;
        Ok(Reply::of(images))
    }
}
