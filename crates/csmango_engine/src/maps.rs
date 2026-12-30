use std::time::Duration;

use crate::constants::{RADAR_ARCHIVE_LIMIT, RADAR_ARCHIVE_URL, RADAR_IMAGE_SIDE};
use crate::decoded::Presence;
use crate::driver::{ArchiveFile, ArchiveRequest, DownloadDriver, Failed};
use crate::facts::RoundTicks;
use crate::problem::Problem;
use crate::scene::RadarPos;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapProjection {
    pub left: f32,
    pub top: f32,
    pub units_per_pixel: f32,
}

const PROJECTIONS: &[(&str, MapProjection)] = &[
    ("cs_italy", projection(-2647.0, 2592.0, 4.6)),
    ("cs_office", projection(-1838.0, 1858.0, 4.1)),
    ("de_ancient", projection(-2953.0, 2164.0, 5.0)),
    ("de_ancient_night", projection(-2953.0, 2164.0, 5.0)),
    ("de_anubis", projection(-2796.0, 3328.0, 5.22)),
    ("de_cache", projection(-2000.0, 3250.0, 5.5)),
    ("de_cbble", projection(-3615.0, 2712.0, 4.724_792)),
    ("de_dust2", projection(-2476.0, 3239.0, 4.4)),
    ("de_inferno", projection(-2087.0, 3870.0, 4.9)),
    ("de_mirage", projection(-3230.0, 1713.0, 5.0)),
    ("de_nuke", projection(-3453.0, 2887.0, 7.0)),
    ("de_overpass", projection(-4831.0, 1781.0, 5.2)),
    ("de_train", projection(-2308.0, 2078.0, 4.082_077)),
    ("de_vertigo", projection(-3168.0, 1762.0, 4.0)),
];

/// A map with a floor under another: a player below `top` stands on the
/// lower one, which the radar of the upper one draws over.
struct LowerLevel {
    map: &'static str,
    top: f32,
}

/// The game's own split heights, as awpy's map data gives them. Train's
/// lower radar has no height there yet.
const LOWER_LEVELS: &[LowerLevel] = &[
    LowerLevel {
        map: "de_nuke",
        top: -495.0,
    },
    LowerLevel {
        map: "de_vertigo",
        top: 11_700.0,
    },
];

/// The height below which a player is on the map's lower floor.
pub fn lower_level_top(map: &str) -> Option<f32> {
    let level = LOWER_LEVELS.iter().find(|level| level.map == map)?;
    Some(level.top)
}

const fn projection(left: f32, top: f32, units_per_pixel: f32) -> MapProjection {
    MapProjection {
        left,
        top,
        units_per_pixel,
    }
}

pub fn map_projection(map: &str) -> Option<MapProjection> {
    PROJECTIONS
        .iter()
        .find(|(name, _)| *name == map)
        .map(|(_, projection)| *projection)
}

pub fn radar_pos(x: f32, y: f32, projection: &MapProjection) -> RadarPos {
    RadarPos {
        x: (x - projection.left) / projection.units_per_pixel,
        y: (projection.top - y) / projection.units_per_pixel,
    }
}

const FIT_MARGIN: f32 = 0.08;

pub fn projection_fitting(round: &RoundTicks) -> Option<MapProjection> {
    let there = |row: &usize| round.presence[*row] != Presence::Absent;
    let rows = || (0..round.x.len()).filter(there);
    let low = |column: &[f32]| rows().map(|row| column[row]).reduce(f32::min);
    let high = |column: &[f32]| rows().map(|row| column[row]).reduce(f32::max);
    let (west, east) = (low(&round.x)?, high(&round.x)?);
    let (south, north) = (low(&round.y)?, high(&round.y)?);
    let span = (east - west).max(north - south).max(1.0);
    let units_per_pixel = span / (RADAR_IMAGE_SIDE * (1.0 - 2.0 * FIT_MARGIN));
    let half_image = RADAR_IMAGE_SIDE * units_per_pixel / 2.0;
    Some(MapProjection {
        left: (west + east) / 2.0 - half_image,
        top: (south + north) / 2.0 + half_image,
        units_per_pixel,
    })
}

const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadarImage {
    pub map: String,
    pub png: Vec<u8>,
}

/// The prefixes the game puts before a map's own name: the kind of mode
/// the map was made for.
const MAP_KIND_PREFIXES: [&str; 3] = ["de_", "cs_", "ar_"];

#[must_use]
pub fn map_title(map: &str) -> String {
    let own_name = MAP_KIND_PREFIXES
        .iter()
        .find_map(|prefix| map.strip_prefix(prefix))
        .unwrap_or(map);
    let mut letters = own_name.chars();
    letters.next().map_or_else(
        || map.to_owned(),
        |first| first.to_uppercase().chain(letters).collect(),
    )
}

#[must_use]
pub fn place_title(place: &str) -> String {
    let letters: Vec<char> = place
        .chars()
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    let mut said = String::with_capacity(place.len() + 4);
    for (at, letter) in letters.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|at| letters.get(at));
        let after = letters.get(at + 1);
        let starts_a_word = letter.is_uppercase()
            && before.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_ascii_digit()
                    || (before.is_uppercase() && after.is_some_and(|after| after.is_lowercase()))
            });
        if starts_a_word {
            said.push(' ');
        }
        said.push(*letter);
    }
    said
}

pub fn radar_file_name(map: &str) -> Option<String> {
    let is_a_plain_name = !map.is_empty()
        && map
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
    is_a_plain_name.then(|| format!("{map}.png"))
}

pub fn fetch_radar_images(download: &dyn DownloadDriver) -> Result<Vec<RadarImage>, Failed> {
    let request = ArchiveRequest {
        url: RADAR_ARCHIVE_URL,
        limit: RADAR_ARCHIVE_LIMIT,
        // The archive is a few megabytes: ten minutes is 5 KB/s. A
        // download that hangs ends at its first quiet minute.
        time_limit: Duration::from_secs(10 * 60),
    };
    let files = download.archive(request).map_err(|error| Failed {
        problem: Problem::RadarImagesNotFetched,
        said: Failed::from(error).said,
    })?;
    let images: Vec<RadarImage> = files.into_iter().filter_map(radar_image).collect();
    if images.is_empty() {
        let said = "the radar archive holds no radar image".to_owned();
        return Err(Failed::said(Problem::RadarImagesNotFetched, said));
    }
    Ok(images)
}

fn radar_image(file: ArchiveFile) -> Option<RadarImage> {
    let name = file.name.rsplit('/').next()?;
    let map = name.strip_suffix(".png")?;
    radar_file_name(map)?;
    file.contents
        .starts_with(PNG_SIGNATURE)
        .then(|| RadarImage {
            map: map.to_owned(),
            png: file.contents,
        })
}
