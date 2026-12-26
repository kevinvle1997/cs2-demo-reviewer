use std::io::{Cursor, Write};
use std::time::Duration;

use csmango_driver_download::{open_download_driver, status_reason, unpack_archive};
use csmango_engine::{ArchiveRequest, Bytes, Reason, fetch_radar_images};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn request(limit: u64) -> ArchiveRequest<'static> {
    ArchiveRequest {
        url: "https://example.invalid/archive.zip",
        limit: Bytes(limit),
        time_limit: Duration::from_secs(60),
    }
}

fn archive_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in files {
        if name.ends_with('/') {
            writer
                .add_directory(*name, SimpleFileOptions::default())
                .expect("a folder is added");
            continue;
        }
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("a file is started");
        writer.write_all(contents).expect("a file is written");
    }
    writer
        .finish()
        .expect("the archive is finished")
        .into_inner()
}

#[test]
fn every_file_comes_out_under_its_name_and_folders_are_left_out() {
    let archive = archive_of(&[
        ("radars/", b""),
        ("radars/de_mirage.png", b"mirage"),
        ("readme.txt", &[7; 5000]),
    ]);
    let files = unpack_archive(archive, request(10_000)).expect("the archive unpacks");
    let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(
        names,
        ["radars/de_mirage.png", "readme.txt"],
        "files only, in the archive's order"
    );
    assert_eq!(
        files.first().map(|file| file.contents.as_slice()),
        Some(b"mirage".as_slice()),
        "the contents as they went in"
    );
    assert_eq!(
        files.get(1).map(|file| file.contents.len()),
        Some(5000),
        "a compressed file comes out whole"
    );
}

#[test]
fn a_file_larger_than_the_limit_fails_the_whole_archive() {
    let archive = archive_of(&[("small.txt", b"ok"), ("large.bin", &[0; 5000])]);
    let failure = unpack_archive(archive, request(4999)).expect_err("too large a file");
    assert!(
        matches!(failure.reason, Reason::DownloadFailed(_)),
        "a download failure: {failure:?}"
    );
    let archive = archive_of(&[("large.bin", &[0; 5000])]);
    assert!(
        unpack_archive(archive, request(5000)).is_ok(),
        "a file of exactly the limit is taken"
    );
}

#[test]
fn bytes_that_are_not_an_archive_are_a_download_failure() {
    let failure = unpack_archive(b"<html>Not found</html>".to_vec(), request(10_000))
        .expect_err("a web page is not an archive");
    assert!(
        matches!(failure.reason, Reason::DownloadFailed(_)),
        "a download failure: {failure:?}"
    );
}

#[test]
fn an_address_that_is_not_https_is_refused_before_anything_is_sent() {
    let plain = ArchiveRequest {
        url: "http://example.invalid/archive.zip",
        limit: Bytes(10_000),
        time_limit: Duration::from_secs(60),
    };
    let failure = open_download_driver()
        .archive(plain)
        .expect_err("plain HTTP is not used");
    let Reason::DownloadFailed(said) = failure.reason else {
        panic!("a download failure, and it was: {failure:?}");
    };
    assert!(
        !said.contains("example.invalid"),
        "what a failure says is written down, so it never holds the address: {said}"
    );
}

#[test]
fn a_refusal_and_a_file_that_is_gone_are_told_apart_from_a_server_that_may_answer_later() {
    for refused in [401, 403] {
        assert_eq!(
            status_reason(refused),
            Reason::DownloadNotAllowed,
            "{refused} is the server saying no, which trying again does not change"
        );
    }
    for gone in [404, 410] {
        assert_eq!(
            status_reason(gone),
            Reason::DownloadGone,
            "{gone} is an address with no file"
        );
    }
    for later in [429, 500, 503] {
        assert_eq!(
            status_reason(later),
            Reason::DownloadFailed(format!("the server answered {later}")),
            "{later} may pass, so it stays a failure that is tried again"
        );
    }
}

#[test]
#[ignore = "fetches the real radar archive over the network"]
fn the_real_radar_archive_arrives_with_the_maps_of_the_pool() {
    let images = fetch_radar_images(open_download_driver().as_ref())
        .unwrap_or_else(|failed| panic!("{failed:?}"));
    for map in ["de_mirage", "de_inferno", "de_nuke", "de_nuke_lower"] {
        assert!(
            images.iter().any(|image| image.map == map),
            "the archive has {map}"
        );
    }
}
