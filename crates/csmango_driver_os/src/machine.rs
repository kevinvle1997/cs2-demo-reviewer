use std::path::{Path, PathBuf};

use csmango_engine::{Bytes, DriverError, MachineDriver, MachineFacts, Reason};
use sysinfo::{CpuRefreshKind, Disk, DiskRefreshKind, Disks, System};

const DATA_FOLDER_NAME: &str = "CsMango";

pub fn open_machine_driver() -> Result<Box<dyn MachineDriver>, DriverError> {
    Ok(Box::new(OsMachineDriver))
}

struct OsMachineDriver;

impl MachineDriver for OsMachineDriver {
    fn data_folder(&self) -> Result<PathBuf, DriverError> {
        dirs::data_local_dir()
            .map(|per_user_data| per_user_data.join(DATA_FOLDER_NAME))
            .ok_or(DriverError {
                reason: Reason::DataFolderMissing,
            })
    }

    fn facts(&self, folder: &Path) -> Result<MachineFacts, DriverError> {
        let mut system = System::new().map_err(unclaimed)?;
        system.refresh_cpu_list(CpuRefreshKind::nothing());
        system.refresh_memory();
        let disks =
            Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage())
                .map_err(unclaimed)?;
        let disk = disk_holding(folder, &disks).ok_or(DriverError {
            reason: Reason::DiskNotFound,
        })?;
        Ok(MachineFacts {
            threads: u16::try_from(system.cpus().len()).unwrap_or(u16::MAX),
            memory_total: Bytes(system.total_memory()),
            memory_free: Bytes(system.available_memory()),
            disk_free: Bytes(disk.available_space()),
        })
    }
}

/// The disk mounted deepest along the folder's path. The folder itself need
/// not exist, since only its path is compared.
fn disk_holding<'a>(folder: &Path, disks: &'a Disks) -> Option<&'a Disk> {
    disks
        .iter()
        .filter(|disk| folder.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
}

fn unclaimed(error: sysinfo::Error) -> DriverError {
    DriverError {
        reason: Reason::Unclaimed(error.to_string()),
    }
}
