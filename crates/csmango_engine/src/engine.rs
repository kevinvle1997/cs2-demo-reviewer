use std::path::PathBuf;

use crate::constants::DEMO_SIZE_CAP;
use crate::demo::{DemoHeader, DemoOutline};
use crate::driver::{DemoDriver, Failed, LibraryDriver, MachineDriver};
use crate::facts::MatchFacts;
use crate::machine::MachineFacts;
use crate::match_facts::match_facts;
use crate::packed::{DemoPacking, packing_of};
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
    if packing_of(&file) == DemoPacking::Plain {
        return Ok(file);
    }
    let unpack = || library.unpacked(&file, DEMO_SIZE_CAP);
    let demo = unpack()?;
    check_demo_size(Bytes(demo.len() as u64))?;
    Ok(demo)
}

pub fn demo_header(demo: &[u8], driver: &dyn DemoDriver) -> Result<DemoHeader, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver.header(demo).map_err(Failed::from)
}

pub fn demo_outline(demo: &[u8], driver: &dyn DemoDriver) -> Result<DemoOutline, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver.outline(demo).map_err(Failed::from)
}

pub fn demo_facts(demo: &[u8], driver: &dyn DemoDriver) -> Result<MatchFacts, Failed> {
    check_demo_size(Bytes(demo.len() as u64))?;
    let decoded = driver.decode(demo)?;
    match_facts(decoded).map_err(|check| {
        let said = format!("the gate's check failed: {check:?}");
        Failed::said(Problem::DemoFailedChecks, said)
    })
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
