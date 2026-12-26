use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_engine::{
    Bytes, DecodedDemo, DemoDriver, DemoHeader, DemoOutline, DriverBuild, DriverError, Failed,
    MachineDriver, MachineFacts, Problem, ProgramUse, Reason, check_demo_size, demo_facts,
    demo_header, demo_outline, library_read_reason, library_write_reason, read_machine,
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
            reason: self.reason.clone(),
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

    fn program_use(&self) -> Result<ProgramUse, DriverError> {
        Ok(ProgramUse {
            memory: Bytes(300 * Bytes::MEGABYTE),
            cpu_time: Duration::from_secs(2),
        })
    }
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
        (Reason::IndexIsNewer, Problem::IndexIsNewer),
        (
            Reason::IndexDamaged("file is not a database".to_owned()),
            Problem::IndexDamaged,
        ),
        (
            Reason::LibraryFull("no room".to_owned()),
            Problem::LibraryFull,
        ),
        (
            Reason::LibraryNotAllowed("permission denied".to_owned()),
            Problem::LibraryNotAllowed,
        ),
        (
            Reason::LibraryNotAFolder("not a directory".to_owned()),
            Problem::LibraryNotAFolder,
        ),
        (
            Reason::StoredDemoMissing("no such file".to_owned()),
            Problem::StoredDemoMissing,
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
            Problem::DemoNotDecoded,
        ),
    ];
    for (reason, problem) in cases {
        let driver = FailingDemoDriver {
            reason: reason.clone(),
        };
        assert_eq!(
            demo_header(b"demo", &driver).map_err(|failed| failed.problem),
            Err(problem),
            "{reason:?} reaches the user as its own Problem"
        );
    }
}

#[test]
fn a_decode_the_parser_cannot_finish_waits_for_an_update_and_keeps_the_parsers_words() {
    let driver = FailingDemoDriver {
        reason: Reason::Unclaimed("parser said no".to_owned()),
    };
    let failed = demo_facts(b"demo", &driver).expect_err("the driver failed");
    assert_eq!(
        (failed.problem, failed.said.as_deref()),
        (Problem::DemoNotDecoded, Some("parser said no")),
        "a parser older than the game is likelier than a bug of this build"
    );
    let cut_off = FailingDemoDriver {
        reason: Reason::DemoTruncated { bytes_read: 512 },
    };
    assert_eq!(
        demo_facts(b"demo", &cut_off).map_err(|failed| failed.problem),
        Err(Problem::DemoTruncated { bytes_read: 512 }),
        "a failure with a reason of its own keeps it"
    );
}

#[test]
fn a_header_or_outline_the_parser_cannot_read_is_the_demo_not_a_bug() {
    let driver = FailingDemoDriver {
        reason: Reason::Unclaimed("parser said no".to_owned()),
    };
    for failed in [
        demo_header(b"demo", &driver).expect_err("the driver failed"),
        demo_outline(b"demo", &driver).expect_err("the driver failed"),
    ] {
        assert_eq!(
            failed.problem,
            Problem::DemoNotDecoded,
            "a damaged demo reads the same way in parse as in import"
        );
    }
}

#[test]
fn an_unclaimed_failure_keeps_the_librarys_text_for_diagnostics() {
    let error = DriverError {
        reason: Reason::Unclaimed("parser said no".to_owned()),
    };
    let failed = Failed::from(error);
    assert_eq!(
        failed.problem,
        Problem::Unexpected,
        "the user gets the generic sentence"
    );
    assert_eq!(
        failed.said.as_deref(),
        Some("parser said no"),
        "the library's own text rides along for a bug report"
    );
}

#[test]
fn a_refused_write_sends_the_user_to_the_fix_its_cause_asks_for() {
    let cases = [
        (std::io::ErrorKind::StorageFull, Problem::LibraryFull),
        (
            std::io::ErrorKind::PermissionDenied,
            Problem::LibraryNotAllowed,
        ),
        (
            std::io::ErrorKind::ReadOnlyFilesystem,
            Problem::LibraryNotAllowed,
        ),
        (
            std::io::ErrorKind::NotADirectory,
            Problem::LibraryNotAFolder,
        ),
        (std::io::ErrorKind::Interrupted, Problem::LibraryWriteFailed),
    ];
    for (kind, problem) in cases {
        let error = DriverError {
            reason: library_write_reason(&kind.into(), String::new()),
        };
        assert_eq!(
            Problem::from(error),
            problem,
            "a write refused with {kind:?} is not called a full disk unless it is one"
        );
    }
    let unreadable = DriverError {
        reason: library_read_reason(&std::io::ErrorKind::PermissionDenied.into(), String::new()),
    };
    assert_eq!(
        Problem::from(unreadable),
        Problem::LibraryNotAllowed,
        "a read without permission is not a disconnected disk"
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
    let machine = read_machine(&FixedMachine).expect("the double never fails");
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
