use std::cell::RefCell;

use csmango_engine::{
    ApiRequest, ArchiveFile, ArchiveRequest, DownloadDriver, DriverError, Failed, Problem,
    RadarImage, Reason, fetch_radar_images, map_title, place_title, radar_file_name,
};

const PNG_START: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];

struct Archive {
    files: Result<Vec<ArchiveFile>, Reason>,
    asked: RefCell<Vec<(String, u64)>>,
}

impl Archive {
    fn holding(files: &[(&str, &[u8])]) -> Self {
        let files = files
            .iter()
            .map(|(name, contents)| ArchiveFile {
                name: (*name).to_owned(),
                contents: contents.to_vec(),
            })
            .collect();
        Self {
            files: Ok(files),
            asked: RefCell::new(Vec::new()),
        }
    }

    fn failing(text: &str) -> Self {
        Self {
            files: Err(Reason::DownloadFailed(text.to_owned())),
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl DownloadDriver for Archive {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        self.asked
            .borrow_mut()
            .push((request.url.to_owned(), request.limit.0));
        self.files.clone().map_err(|reason| DriverError { reason })
    }

    fn file(&self, _request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        Err(DriverError {
            reason: Reason::DownloadFailed("the maps are an archive".to_owned()),
        })
    }

    fn api_text(&self, _request: ApiRequest<'_>) -> Result<String, DriverError> {
        Err(DriverError {
            reason: Reason::DownloadFailed("the maps are an archive".to_owned()),
        })
    }

    fn plain_http_file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        self.file(request)
    }
}

#[test]
fn every_png_named_after_a_map_is_kept_whatever_folder_it_is_in() {
    let archive = Archive::holding(&[
        ("radars/de_mirage.png", PNG_START),
        ("radars/de_nuke_lower.png", PNG_START),
        ("de_inferno.png", PNG_START),
    ]);
    let images = fetch_radar_images(&archive).expect("the images arrive");
    let maps: Vec<&str> = images.iter().map(|image| image.map.as_str()).collect();
    assert_eq!(
        maps,
        ["de_mirage", "de_nuke_lower", "de_inferno"],
        "one image per map, in the archive's order"
    );
    assert_eq!(
        images.first(),
        Some(&RadarImage {
            map: "de_mirage".to_owned(),
            png: PNG_START.to_vec()
        }),
        "the file's bytes are kept as they came"
    );
}

#[test]
fn the_archive_is_asked_for_once_with_a_limit_on_its_size() {
    let archive = Archive::holding(&[("radars/de_mirage.png", PNG_START)]);
    fetch_radar_images(&archive).expect("the images arrive");
    let asked = archive.asked.borrow();
    assert_eq!(asked.len(), 1, "one request");
    let (url, limit) = asked.first().expect("one request");
    assert!(url.starts_with("https://"), "over TLS: {url}");
    assert!(
        (4 * 1024 * 1024..=64 * 1024 * 1024).contains(limit),
        "room for the 3 MB archive and not for anything: {limit}"
    );
}

#[test]
fn files_that_are_not_radar_images_are_left_out() {
    let archive = Archive::holding(&[
        ("radars/de_mirage.png", PNG_START),
        ("radars/readme.txt", b"hello"),
        ("radars/not really.png", PNG_START),
        ("radars/..png", PNG_START),
        ("radars/de_dust2.png", b"<html>not found</html>"),
        ("radars/", b""),
    ]);
    let images = fetch_radar_images(&archive).expect("one image arrives");
    assert_eq!(images.len(), 1, "only the PNG named after a map");
}

#[test]
fn a_failed_download_is_one_problem_and_the_networks_text_stays_in_the_diagnostics() {
    let archive = Archive::failing("no route to host");
    let said = "no route to host".to_owned();
    assert_eq!(
        fetch_radar_images(&archive),
        Err(Failed::said(Problem::RadarImagesNotFetched, said)),
        "the user hears that the map pictures did not arrive, and the network's own words ride along"
    );
}

#[test]
fn an_archive_without_a_radar_image_counts_as_not_fetched() {
    let archive = Archive::holding(&[("readme.txt", b"moved")]);
    let failed = fetch_radar_images(&archive).expect_err("an empty answer is no answer");
    assert_eq!(
        failed.problem,
        Problem::RadarImagesNotFetched,
        "the user hears the map pictures did not arrive"
    );
    assert!(failed.said.is_some(), "and the reason is noted");
}

#[test]
fn a_map_name_that_is_not_a_plain_word_gets_no_file() {
    assert_eq!(
        radar_file_name("de_mirage").as_deref(),
        Some("de_mirage.png"),
        "a map's own name"
    );
    for name in ["", "../secrets", "de mirage", "maps/de_mirage", "de.mirage"] {
        assert_eq!(radar_file_name(name), None, "not a file name: {name:?}");
    }
}

#[test]
fn a_map_is_titled_as_players_say_it() {
    let said = [
        ("de_inferno", "Inferno"),
        ("cs_office", "Office"),
        ("ar_shoots", "Shoots"),
        ("workshop_map", "Workshop_map"),
        ("de_", "de_"),
        ("", ""),
    ];
    for (map, title) in said {
        assert_eq!(map_title(map), title, "the title of {map:?}");
    }
}

#[test]
fn callouts_read_as_words() {
    let said = [
        ("PalaceInterior", "Palace Interior"),
        ("CTSpawn", "CT Spawn"),
        ("BombsiteA", "Bombsite A"),
        ("Middle", "Middle"),
        ("back_alley", "back alley"),
    ];
    for (place, title) in said {
        assert_eq!(place_title(place), title, "the title of {place:?}");
    }
}
