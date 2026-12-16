use std::path::PathBuf;

use crate::constants::DEMO_SIZE_CAP;
use crate::demo::{DemoHeader, DemoOutline};
use crate::driver::{DemoDriver, MachineDriver, problem_from};
use crate::machine::MachineFacts;
use crate::problem::Problem;
use crate::resources::{ResourcePlan, plan_resources};
use crate::types::Bytes;

/// A demo comes from someone else's server: it passes this before any byte
/// of it is read or parsed.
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

pub fn demo_header(
    demo: &[u8],
    driver: &dyn DemoDriver,
    diagnostics: &mut Vec<String>,
) -> Result<DemoHeader, Problem> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver
        .header(demo)
        .map_err(|error| problem_from(error, diagnostics))
}

pub fn demo_outline(
    demo: &[u8],
    driver: &dyn DemoDriver,
    diagnostics: &mut Vec<String>,
) -> Result<DemoOutline, Problem> {
    check_demo_size(Bytes(demo.len() as u64))?;
    driver
        .outline(demo)
        .map_err(|error| problem_from(error, diagnostics))
}

/// The PC as the app found it at start, and the limits worked out from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub data_folder: PathBuf,
    pub facts: MachineFacts,
    pub plan: ResourcePlan,
}

pub fn read_machine(
    driver: &dyn MachineDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Machine, Problem> {
    let data_folder = driver
        .data_folder()
        .map_err(|error| problem_from(error, diagnostics))?;
    let facts = driver
        .facts(&data_folder)
        .map_err(|error| problem_from(error, diagnostics))?;
    let plan = plan_resources(&facts);
    Ok(Machine {
        data_folder,
        facts,
        plan,
    })
}
