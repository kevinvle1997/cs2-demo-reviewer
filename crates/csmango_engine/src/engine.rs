use std::path::PathBuf;

use crate::constants::DEMO_SIZE_CAP;
use crate::demo::{DemoHeader, DemoOutline};
use crate::driver::{DemoDriver, LibraryDriver, MachineDriver, problem_from};
use crate::facts::MatchFacts;
use crate::machine::MachineFacts;
use crate::match_facts::match_facts;
use crate::packed::{DemoPacking, packing_of};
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

/// A file's bytes as the demo they hold. A plain demo is handed back as it
/// came; a packed one is unpacked by the library's driver, which stops a
/// byte past the size cap, so a small file that unpacks into something
/// huge is refused like a huge demo.
pub fn unpacked_demo(
    file: Vec<u8>,
    library: &dyn LibraryDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Vec<u8>, Problem> {
    if packing_of(&file) == DemoPacking::Plain {
        return Ok(file);
    }
    let unpack = || library.unpacked(&file, DEMO_SIZE_CAP);
    let demo = unpack().map_err(|error| problem_from(error, diagnostics))?;
    check_demo_size(Bytes(demo.len() as u64))?;
    Ok(demo)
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

/// Decodes a demo into its fact tables. A demo that fails a check of the
/// gate stores nothing, and the check that failed goes to `diagnostics`.
pub fn demo_facts(
    demo: &[u8],
    driver: &dyn DemoDriver,
    diagnostics: &mut Vec<String>,
) -> Result<MatchFacts, Problem> {
    check_demo_size(Bytes(demo.len() as u64))?;
    let decoded = driver
        .decode(demo)
        .map_err(|error| problem_from(error, diagnostics))?;
    match_facts(decoded).map_err(|check| {
        diagnostics.push(format!("the gate's check failed: {check:?}"));
        Problem::DemoFailedChecks
    })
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
