use std::path::{Path, PathBuf};

use csmango_engine::{
    Bytes, DecodedDemo, DemoDriver, DemoHeader, DemoOutline, DriverBuild, DriverError, GameBuild,
    MachineDriver, MachineFacts, Problem, Reason, check_demo_size, demo_header, demo_outline,
    read_machine,
};

struct FailingDemoDriver {
    reason: Reason,
}

impl DemoDriver for FailingDemoDriver {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: "test",
            parser_commit: "test",
        }
    }

    fn header(&self, _demo: &[u8]) -> Result<DemoHeader, DriverError> {
        Err(DriverError {
            reason: self.reason.clone(),
        })
    }

    fn outline(&self, _demo: &[u8]) -> Result<DemoOutline, DriverError> {
        Err(DriverError {
            reason: self.reason.clone(),
        })
    }

    fn decode(&self, _demo: &[u8]) -> Result<DecodedDemo, DriverError> {
        Err(DriverError {
            reason: Reason::NotADemo,
        })
    }
}

struct MirageDriver;

impl DemoDriver for MirageDriver {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: "test",
            parser_commit: "test",
        }
    }

    fn header(&self, _demo: &[u8]) -> Result<DemoHeader, DriverError> {
        Ok(DemoHeader {
            map: "de_mirage".to_owned(),
            game_build: GameBuild(14197),
        })
    }

    fn outline(&self, _demo: &[u8]) -> Result<DemoOutline, DriverError> {
        Ok(DemoOutline {
            rounds: 10,
            players: Vec::new(),
        })
    }

    fn decode(&self, _demo: &[u8]) -> Result<DecodedDemo, DriverError> {
        Err(DriverError {
            reason: Reason::NotADemo,
        })
    }
}

struct FixedMachine;

impl MachineDriver for FixedMachine {
    fn data_folder(&self) -> Result<PathBuf, DriverError> {
        Ok(PathBuf::from("data"))
    }

    fn facts(&self, _folder: &Path) -> Result<MachineFacts, DriverError> {
        Ok(MachineFacts {
            threads: 8,
            memory_total: Bytes(16 * Bytes::GIGABYTE),
            memory_free: Bytes(12 * Bytes::GIGABYTE),
            disk_free: Bytes(300 * Bytes::GIGABYTE),
        })
    }
}

#[test]
fn what_the_driver_reports_about_a_demo_comes_back_unchanged() {
    let mut diagnostics = Vec::new();
    let header = demo_header(b"demo", &MirageDriver, &mut diagnostics);
    assert_eq!(
        header.map(|header| header.map),
        Ok("de_mirage".to_owned()),
        "the map the driver reported"
    );
    let outline = demo_outline(b"demo", &MirageDriver, &mut diagnostics);
    assert_eq!(
        outline.map(|outline| outline.rounds),
        Ok(10),
        "the rounds the driver reported"
    );
    assert!(diagnostics.is_empty(), "nothing went wrong");
}

#[test]
fn each_driver_failure_means_one_problem() {
    let cases = [
        (Reason::NotADemo, Problem::NotADemo),
        (
            Reason::DemoTruncated { bytes_read: 512 },
            Problem::DemoTruncated { bytes_read: 512 },
        ),
        (Reason::DataFolderMissing, Problem::DataFolderMissing),
        (Reason::DiskNotFound, Problem::DiskNotFound),
        (
            Reason::IndexFailed("disk full".to_owned()),
            Problem::IndexFailed,
        ),
        (
            Reason::WorkerNotStarted("no such file".to_owned()),
            Problem::WorkerNotStarted,
        ),
        (
            Reason::DownloadFailed("no route to host".to_owned()),
            Problem::DownloadFailed,
        ),
        (
            Reason::UpdaterNotStarted("no such file".to_owned()),
            Problem::UpdaterNotStarted,
        ),
        (
            Reason::Unclaimed("parser said no".to_owned()),
            Problem::Unexpected,
        ),
    ];
    for (reason, problem) in cases {
        let driver = FailingDemoDriver {
            reason: reason.clone(),
        };
        assert_eq!(
            demo_header(b"demo", &driver, &mut Vec::new()),
            Err(problem),
            "{reason:?} reaches the user as its own Problem"
        );
    }
}

#[test]
fn an_unclaimed_failure_keeps_the_librarys_text_for_diagnostics() {
    let driver = FailingDemoDriver {
        reason: Reason::Unclaimed("parser said no".to_owned()),
    };
    let mut diagnostics = Vec::new();
    let outline = demo_outline(b"demo", &driver, &mut diagnostics);
    assert_eq!(
        outline,
        Err(Problem::Unexpected),
        "the user gets the generic sentence"
    );
    assert_eq!(
        diagnostics,
        ["parser said no"],
        "the library's own text is kept beside the job"
    );
}

#[test]
fn a_file_larger_than_any_demo_is_refused_before_it_is_read() {
    let three_gigabytes = Bytes(3 * Bytes::GIGABYTE);
    assert_eq!(
        check_demo_size(three_gigabytes),
        Err(Problem::DemoTooLarge {
            megabytes: 3072,
            limit_megabytes: 2048
        }),
        "3 GB is over the 2 GB cap"
    );
    assert_eq!(
        check_demo_size(Bytes(300 * Bytes::MEGABYTE)),
        Ok(()),
        "a long match's demo passes"
    );
}

#[test]
fn reading_the_machine_plans_its_resources_from_what_the_driver_found() {
    let machine = read_machine(&FixedMachine, &mut Vec::new()).expect("the double never fails");
    assert_eq!(machine.facts.threads, 8, "the driver's thread count");
    assert_eq!(
        machine.plan.in_use.workers, 4,
        "half of eight threads while in use"
    );
    assert_eq!(
        machine.data_folder,
        PathBuf::from("data"),
        "the driver's data folder"
    );
}
