use std::time::Duration;

use crate::constants::{RADAR_ARCHIVE_LIMIT, RADAR_ARCHIVE_URL, RADAR_IMAGE_SIDE};
use crate::decoded::Presence;
use crate::driver::{ArchiveFile, ArchiveRequest, DownloadDriver, problem_from};
use crate::facts::RoundTicks;
use crate::problem::Problem;
use crate::scene::RadarPos;

/// How a map's world lies on its square radar image: the world position of
/// the image's top left corner, and how many world units one pixel covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapProjection {
    pub left: f32,
    pub top: f32,
    pub units_per_pixel: f32,
}

/// The game's own overview numbers for each map (`pos_x`, `pos_y`, `scale`
/// in its `resource/overviews` files), as collected in awpy-data.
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

const fn projection(left: f32, top: f32, units_per_pixel: f32) -> MapProjection {
    MapProjection {
        left,
        top,
        units_per_pixel,
    }
}

/// `None` for a map the table does not hold yet.
pub fn map_projection(map: &str) -> Option<MapProjection> {
    PROJECTIONS
        .iter()
        .find(|(name, _)| *name == map)
        .map(|(_, projection)| *projection)
}

/// World y grows to the north and image y grows downward.
pub fn radar_pos(x: f32, y: f32, projection: &MapProjection) -> RadarPos {
    RadarPos {
        x: (x - projection.left) / projection.units_per_pixel,
        y: (projection.top - y) / projection.units_per_pixel,
    }
}

/// The share of the image left empty on each side of a fitted round.
const FIT_MARGIN: f32 = 0.08;

/// A projection for a map without one: everywhere anyone stood in the round,
/// centered in the image. `None` when nobody stood anywhere.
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

/// How every PNG file starts.
const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// A map's radar image, as the PNG file it arrived as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadarImage {
    pub map: String,
    pub png: Vec<u8>,
}

/// The prefixes the game puts before a map's own name: the kind of mode
/// the map was made for.
const MAP_KIND_PREFIXES: [&str; 3] = ["de_", "cs_", "ar_"];

/// A map as players say it: "Inferno" for `de_inferno`. A name with no
/// known prefix is said as it is written.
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

/// A callout as players say it: the game writes "PalaceInterior" and
/// "CTSpawn", which read as "Palace Interior" and "CT Spawn".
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

/// The file a map's radar image is kept in, or `None` for a map name that
/// is not safe to use as a file name. Map names come out of demos.
pub fn radar_file_name(map: &str) -> Option<String> {
    let is_a_plain_name = !map.is_empty()
        && map
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
    is_a_plain_name.then(|| format!("{map}.png"))
}

/// Fetches the radar images of every map the source has. The network's own
/// text goes to `diagnostics`; the user hears one thing, that the images
/// did not arrive.
pub fn fetch_radar_images(
    download: &dyn DownloadDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Vec<RadarImage>, Problem> {
    let request = ArchiveRequest {
        url: RADAR_ARCHIVE_URL,
        limit: RADAR_ARCHIVE_LIMIT,
        // The archive is a few megabytes: a minute covers a slow
        // connection and ends one that hangs.
        time_limit: Duration::from_secs(60),
    };
    let files = download.archive(request).map_err(|error| {
        problem_from(error, diagnostics);
        Problem::RadarImagesNotFetched
    })?;
    let images: Vec<RadarImage> = files.into_iter().filter_map(radar_image).collect();
    if images.is_empty() {
        diagnostics.push("the radar archive holds no radar image".to_owned());
        return Err(Problem::RadarImagesNotFetched);
    }
    Ok(images)
}

/// An archive file is a radar image when it is named `<map>.png`, in any
/// folder, and is a PNG file.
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

#[cfg(test)]
mod place_tests {
    use super::place_title;

    #[test]
    fn callouts_read_as_words() {
        assert_eq!(place_title("PalaceInterior"), "Palace Interior");
        assert_eq!(place_title("CTSpawn"), "CT Spawn");
        assert_eq!(place_title("BombsiteA"), "Bombsite A");
        assert_eq!(place_title("Middle"), "Middle");
        assert_eq!(place_title("back_alley"), "back alley");
    }
}
