//! Radar images on the store thread: read from the maps folder, fetched
//! once on a thread of their own, and told to the window per map.

use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use csmango_driver_download::open_download_driver;
use csmango_engine::{LogEvent, MatchRow, RadarImage, radar_file_name};
use csmango_feature_replay::FetchRadarImagesController;

use crate::log_file::append_log;

use super::{MAPS_FOLDER, RadarFetch, Store, StoreEvent, StoreMessage};

impl Store {
    fn radar_file(&self, map: &str) -> Option<PathBuf> {
        let name = radar_file_name(map)?;
        Some(self.data_folder.join(MAPS_FOLDER).join(name))
    }

    /// Each map's radar image once, the first time a listed match is on it.
    pub(super) fn new_map_art(&mut self, matches: &[MatchRow]) -> Vec<(String, Vec<u8>)> {
        let mut art = Vec::new();
        for row in matches {
            if self.maps_told.contains(&row.map) {
                continue;
            }
            if let Some(png) = self.radar_png(&row.map) {
                self.maps_told.insert(row.map.clone());
                art.push((row.map.clone(), png));
            }
        }
        art
    }

    pub(super) fn radar_png(&self, map: &str) -> Option<Vec<u8>> {
        std::fs::read(self.radar_file(map)?).ok()
    }

    /// The download runs on a thread of its own and reports back here, so
    /// opening the match does not wait for it.
    pub(super) fn fetch_radar_images_once(&mut self) {
        if self.radar_images_asked {
            return;
        }
        self.radar_images_asked = true;
        let work = self.work.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let download = open_download_driver();
            let controller = FetchRadarImagesController {
                download: download.as_ref(),
            };
            let fetch = RadarFetch {
                fetched: controller.fetch().map(|reply| reply.value),
                took: started.elapsed(),
            };
            let _ = work.send(StoreMessage::RadarImagesFetched(fetch));
        });
    }

    pub(super) fn radar_images_fetched(&mut self, fetch: RadarFetch) {
        let images = fetch.fetched.as_ref().map_or(0, Vec::len);
        append_log(
            &self.data_folder,
            &LogEvent::RadarImagesFetched {
                images: u16::try_from(images).unwrap_or(u16::MAX),
                took_ms: u32::try_from(fetch.took.as_millis()).unwrap_or(u32::MAX),
                problem: fetch.fetched.as_ref().err().cloned(),
            },
        );
        match fetch.fetched {
            Ok(images) => {
                self.keep_radar_images(&images);
                // The list of matches shows the maps it had no image for.
                self.list_matches();
            }
            Err(problem) => self.say(&problem),
        }
    }

    /// Writes the images the maps folder does not have yet, and shows the
    /// one the open match was waiting for.
    fn keep_radar_images(&self, images: &[RadarImage]) {
        // A folder that cannot be made shows up as the images not being kept.
        let _ = std::fs::create_dir_all(self.data_folder.join(MAPS_FOLDER));
        for image in images {
            let Some(file) = self.radar_file(&image.map) else {
                continue;
            };
            if !file.exists() {
                // An image that cannot be kept is fetched again on the next run.
                let _ = std::fs::write(file, &image.png);
            }
        }
        let Some(map) = &self.open_map else {
            return;
        };
        if let Some(png) = self.radar_png(map) {
            self.tell(StoreEvent::Radar {
                map: map.clone(),
                png,
            });
        }
    }
}
