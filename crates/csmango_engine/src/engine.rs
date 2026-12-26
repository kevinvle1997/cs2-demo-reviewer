use std::path::PathBuf;

use crate::constants::DEMO_SIZE_CAP;
use crate::demo::{DemoHeader, DemoOutline};
use crate::driver::{DemoDriver, DriverError, Failed, LibraryDriver, MachineDriver, Reason};
use crate::facts::MatchFacts;
use crate::machine::MachineFacts;
use crate::match_facts::match_facts;
use crate::packed::{DemoPacking, archive_of, packing_of};
use crate::problem::Problem;
use crate::resources::{ResourcePlan, plan_resources};
use crate::types::Bytes;

pub fn check_demo_size(size: Bytes) -> Result<(), Problem> {
    let too_large = size > DEMO_SIZE_CAP;
    if too_large {
        return Err(Problem::DemoTooLarge {
            megabytes: size.megabytes(),
            limit_megabytes: DEMO_SIZE_CAP.megabytes(),
        });
    }
    Ok(())
}

pub fn unpacked_demo(file: Vec<u8>, library: &dyn LibraryDriver) -> Result<Vec<u8>, Failed> {
    if let Some(archive) = archive_of(&file) {
        return Err(Problem::DemoInArchive { archive }.into());
    }
    if packing_of(&file) == DemoPacking::Plain {
        return Ok(file);
    }
    let demo = library.unpacked(&file, DEMO_SIZE_CAP)?;
    check_demo_size(Bytes(demo.len() as u64))?;
    Ok(demo)
}

pub fn demo_header(demo: &[u8], driver: &dyn DemoDriver) -> Result<DemoHeader, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver.header(demo).map_err(not_decoded)
}

pub fn demo_outline(demo: &[u8], driver: &dyn DemoDriver) -> Result<DemoOutline, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver.outline(demo).map_err(not_decoded)
}

pub fn demo_facts(demo: &[u8], driver: &dyn DemoDriver) -> Result<MatchFacts, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    let decoded = driver.decode(demo).map_err(not_decoded)?;
    match_facts(decoded).map_err(|check| {
        let said = format!("the gate's check failed: {check:?}");
        Failed::said(Problem::DemoFailedChecks, said)
    })
}

/// A read of a demo the parser could not finish, with no reason of its own. A file
/// that is no demo or is cut off has one. What is left is most often a
/// parser older than the game the demo was played on, so the demo waits
/// for a newer build and is not given up on as a bug of this one.
fn not_decoded(error: DriverError) -> Failed {
    if let Reason::Unclaimed(said) = error.reason {
        return Failed::said(Problem::DemoNotDecoded, said);
    }
    Failed::from(error)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub data_folder: PathBuf,
    pub facts: MachineFacts,
    pub plan: ResourcePlan,
}

pub fn read_machine(driver: &dyn MachineDriver) -> Result<Machine, Failed> {
    let data_folder = driver.data_folder()?;
    let facts = driver.facts(&data_folder)?;
    let plan = plan_resources(&facts);
    Ok(Machine {
        data_folder,
        facts,
        plan,
    })
}
