use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// One sample demo, kept in `fixtures/cache` under `name`.
struct Fixture {
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
}

// The URLs and sums are those of manifest.json in github.com/pnxenopoulos/awpy-fixtures.
const FIXTURES: &[Fixture] = &[Fixture {
    name: "valve-de_mirage-472514809.dem",
    url: "https://github.com/pnxenopoulos/awpy-fixtures/releases/download/valve-de_mirage-472514809/valve-de_mirage-472514809.dem",
    sha256: "2e0a4f9aa257af9d8e2c934dcbd6cb6a8c48483c264904ecc27218dd7d360506",
}];

// A demo is hashed in pieces of this size, so a 400 MB file never sits in memory.
const HASH_BUFFER_BYTES: usize = 1024 * 1024;

pub(crate) enum FixtureError {
    Disk {
        path: PathBuf,
        error: io::Error,
    },
    CurlNotStarted(io::Error),
    DownloadFailed {
        name: &'static str,
        url: &'static str,
    },
    WrongHash {
        name: &'static str,
        expected: &'static str,
        found: String,
    },
}

impl fmt::Display for FixtureError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disk { path, error } => write!(out, "{}: {error}", path.display()),
            Self::CurlNotStarted(error) => {
                write!(
                    out,
                    "curl did not start ({error}). Fixtures are downloaded with curl."
                )
            }
            Self::DownloadFailed { name, url } => {
                write!(out, "{name} was not downloaded: curl failed on {url}")
            }
            Self::WrongHash {
                name,
                expected,
                found,
            } => write!(
                out,
                "{name} arrived with sha256 {found}, and the fixture table expects {expected}. \
                 The download was not kept."
            ),
        }
    }
}

enum Fetched {
    AlreadyThere,
    Downloaded,
}

pub(crate) fn download_fixtures() -> Result<(), FixtureError> {
    let cache = cache_folder();
    fs::create_dir_all(&cache).map_err(|error| disk_error(&cache, error))?;
    for fixture in FIXTURES {
        let fetched = fetch(fixture, &cache)?;
        println!("{}", fetched_sentence(fixture, &fetched));
    }
    Ok(())
}

fn cache_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crates/xtask sits two folders below the workspace root")
        .join("fixtures")
        .join("cache")
}

fn fetched_sentence(fixture: &Fixture, fetched: &Fetched) -> String {
    match fetched {
        Fetched::AlreadyThere => format!("{} is already there", fixture.name),
        Fetched::Downloaded => format!("{} downloaded", fixture.name),
    }
}

fn fetch(fixture: &Fixture, cache: &Path) -> Result<Fetched, FixtureError> {
    let kept = cache.join(fixture.name);
    if has_sha256(&kept, fixture.sha256)? {
        return Ok(Fetched::AlreadyThere);
    }
    // A download lands beside its final name, so a file under that name is always a whole one.
    let arriving = cache.join(format!("{}.part", fixture.name));
    download(fixture, &arriving)?;
    let found = sha256_of_file(&arriving)?;
    if found != fixture.sha256 {
        fs::remove_file(&arriving).map_err(|error| disk_error(&arriving, error))?;
        return Err(FixtureError::WrongHash {
            name: fixture.name,
            expected: fixture.sha256,
            found,
        });
    }
    fs::rename(&arriving, &kept).map_err(|error| disk_error(&kept, error))?;
    Ok(Fetched::Downloaded)
}

fn has_sha256(file: &Path, sha256: &str) -> Result<bool, FixtureError> {
    if !file.is_file() {
        return Ok(false);
    }
    Ok(sha256_of_file(file)? == sha256)
}

fn download(fixture: &Fixture, to: &Path) -> Result<(), FixtureError> {
    println!("{} downloading from {}", fixture.name, fixture.url);
    let status = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--retry", "3", "--output"])
        .arg(to)
        .arg(fixture.url)
        .status()
        .map_err(FixtureError::CurlNotStarted)?;
    if !status.success() {
        return Err(FixtureError::DownloadFailed {
            name: fixture.name,
            url: fixture.url,
        });
    }
    Ok(())
}

fn sha256_of_file(path: &Path) -> Result<String, FixtureError> {
    File::open(path)
        .and_then(sha256_of)
        .map_err(|error| disk_error(path, error))
}

fn sha256_of(mut bytes: impl Read) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; HASH_BUFFER_BYTES];
    loop {
        let read = bytes.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn disk_error(path: &Path, error: io::Error) -> FixtureError {
    FixtureError::Disk {
        path: path.to_path_buf(),
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::{FIXTURES, sha256_of};

    const SHA256_HEX_DIGITS: usize = 64;

    #[test]
    fn every_fixture_has_a_file_name_an_https_url_and_a_whole_sha256() {
        for fixture in FIXTURES {
            let is_bare_name = !fixture.name.contains(['/', '\\']);
            assert!(is_bare_name, "{} is a file name, not a path", fixture.name);
            let is_https = fixture.url.starts_with("https://");
            assert!(is_https, "{} is downloaded over https", fixture.name);
            let is_sha256 = fixture.sha256.len() == SHA256_HEX_DIGITS
                && fixture
                    .sha256
                    .bytes()
                    .all(|digit| b"0123456789abcdef".contains(&digit));
            assert!(
                is_sha256,
                "{} has 64 lowercase hex digits of sha256",
                fixture.name
            );
        }
    }

    #[test]
    fn the_sha256_of_abc_is_the_published_one() {
        let found = sha256_of(&b"abc"[..]).expect("reading from memory cannot fail");
        assert_eq!(
            found, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "the sum of \"abc\" in FIPS 180-2"
        );
    }
}
