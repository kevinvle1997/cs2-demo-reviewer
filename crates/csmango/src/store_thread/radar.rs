use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use csmango_driver_download::open_download_driver;
use csmango_engine::{
    LogEvent, MatchRow, Problem, RadarImage, fetch_radar_images, radar_file_name,
};

use crate::log_file::append_log;

use super::{MAPS_FOLDER, RadarFetch, Store, StoreEvent, StoreMessage};

impl Store {
    fn radar_file(&self, map: &str) -> Option<PathBuf> {
        let name = radar_file_name(map)?;
        Some(self.data_folder.join(MAPS_FOLDER).join(name))
    }

    pub(super) fn new_map_art(&mut self, matches: &[MatchRow]) -> Vec<(String, Vec<u8>)> {
        let mut art = Vec::new();
        // A map with no picture on disk is looked for once a list, not
        // once a match: 5,000 failed opens at 5,000 matches.
        let mut looked_for = HashSet::new();
        for row in matches {
            let is_first_of_its_map = looked_for.insert(row.map.as_str());
            if !is_first_of_its_map || self.radar.maps_told.contains(&row.map) {
                continue;
            }
            if let Some(png) = self.radar_png(&row.map) {
                self.radar.maps_told.insert(row.map.clone());
                art.push((row.map.clone(), png));
            }
        }
        art
    }

    pub(super) fn radar_png(&self, map: &str) -> Option<Vec<u8>> {
        whole_png(&self.radar_file(map)?)
    }

    pub(super) fn fetch_radar_images_once(&mut self) {
        if self.radar.asked {
            return;
        }
        self.radar.asked = true;
        let failed = StoreMessage::RadarImagesFetched(RadarFetch {
            fetched: Err(Problem::Unexpected),
            took: Duration::ZERO,
        });
        self.on_a_thread("map images", failed, |work| {
            let started = Instant::now();
            let download = open_download_driver();
            let fetch = RadarFetch {
                fetched: fetch_radar_images(download.as_ref()).map_err(Problem::from),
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
                self.list_matches();
            }
            Err(problem) => self.say(&problem),
        }
    }

    fn keep_radar_images(&self, images: &[RadarImage]) {
        // A folder that cannot be made shows up as the images not being kept.
        let _ = std::fs::create_dir_all(self.data_folder.join(MAPS_FOLDER));
        for image in images {
            let Some(file) = self.radar_file(&image.map) else {
                continue;
            };
            if self.radar_png(&image.map).is_none() {
                // An image that cannot be kept is fetched again on the next run.
                let _ = write_whole(&file, &image.png);
            }
        }
        let Some(map) = &self.radar.open_map else {
            return;
        };
        let open_radar = images.iter().find(|image| &image.map == map);
        if let Some(image) = open_radar {
            self.tell(StoreEvent::Radar {
                map: map.clone(),
                png: image.png.clone(),
            });
        }
    }
}

/// Every PNG ends with this chunk, so a file without it was cut short.
pub(super) const PNG_END: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
const BEING_WRITTEN: &str = "new";

/// The PNG kept in the file, if it was written whole: one cut short by an
/// older version is fetched again.
fn whole_png(file: &Path) -> Option<Vec<u8>> {
    let png = std::fs::read(file).ok()?;
    png.ends_with(&PNG_END).then_some(png)
}

/// Writes beside the file and renames it into place, so a write cut short
/// never leaves half a radar under its name.
fn write_whole(file: &Path, png: &[u8]) -> std::io::Result<()> {
    let being_written = file.with_extension(BEING_WRITTEN);
    std::fs::write(&being_written, png)?;
    std::fs::rename(&being_written, file)
}

#[cfg(test)]
mod tests {
    use super::{PNG_END, whole_png, write_whole};

    #[test]
    fn a_radar_cut_short_is_fetched_again_and_one_written_whole_is_kept() {
        let folder = std::env::temp_dir().join(format!("csmango-radar-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the temp folder is writable");
        let file = folder.join("de_dust2.png");
        let png = [b"\x89PNG".as_slice(), &[7; 64], &PNG_END].concat();

        std::fs::write(&file, &png[..png.len() / 2]).expect("the temp folder is writable");
        assert_eq!(
            whole_png(&file),
            None,
            "half a PNG is not kept as the map's radar"
        );

        write_whole(&file, &png).expect("the temp folder is writable");
        assert_eq!(
            whole_png(&file),
            Some(png),
            "a PNG written whole is the map's radar"
        );
        assert!(
            !file.with_extension("new").exists(),
            "nothing is left beside the radar once it is in place"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
