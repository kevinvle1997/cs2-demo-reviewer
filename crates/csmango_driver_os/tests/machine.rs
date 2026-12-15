use csmango_driver_os::open_machine_driver;
use csmango_engine::read_machine;

#[test]
fn this_machine_reports_threads_memory_and_free_disk() {
    let driver = open_machine_driver().expect("the OS driver opens on every supported system");
    let mut diagnostics = Vec::new();
    let machine = read_machine(driver.as_ref(), &mut diagnostics);
    let machine = machine.unwrap_or_else(|problem| {
        panic!("the machine can be read, got {problem:?} with {diagnostics:?}")
    });
    assert!(machine.facts.threads >= 1, "at least one hardware thread");
    assert!(
        machine.facts.memory_total >= machine.facts.memory_free,
        "free memory is part of total memory"
    );
    assert!(machine.facts.memory_free.0 > 0, "some memory is free");
    assert!(
        machine.facts.disk_free.0 > 0,
        "the disk for the data folder has free space"
    );
    assert!(
        machine.data_folder.ends_with("CsMango"),
        "the data folder is CsMango's own, got {:?}",
        machine.data_folder
    );
}
