use crate::constants::{
    CACHE_SHARE_OF_FREE_MEMORY, CORE_SHARE_IN_USE, CORES_KEPT_FREE_WHEN_IDLE, WORKER_MEMORY_CAP,
};
use crate::machine::MachineFacts;
use crate::types::Bytes;

/// Every count and size that depends on the machine, worked out in one place.
/// None of them is a constant.
#[derive(Clone, Debug, PartialEq)]
pub struct ResourcePlan {
    pub in_use: WorkerPlan,
    pub idle: WorkerPlan,
    pub cache: Bytes,
}

/// How many parse workers may run at once, and the threads each may use.
/// No workers means free memory has no room for one right now.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkerPlan {
    pub workers: u16,
    pub threads_per_worker: u16,
}

pub fn plan_resources(facts: &MachineFacts) -> ResourcePlan {
    let cores_in_use = (facts.threads / CORE_SHARE_IN_USE).max(1);
    let cores_idle = facts
        .threads
        .saturating_sub(CORES_KEPT_FREE_WHEN_IDLE)
        .max(1);
    let workers_memory_holds = workers_memory_holds(facts.memory_free);
    ResourcePlan {
        in_use: worker_plan(cores_in_use, workers_memory_holds),
        idle: worker_plan(cores_idle, workers_memory_holds),
        cache: Bytes(facts.memory_free.0 / CACHE_SHARE_OF_FREE_MEMORY),
    }
}

fn workers_memory_holds(memory_free: Bytes) -> u16 {
    let workers = memory_free.0 / WORKER_MEMORY_CAP.0;
    u16::try_from(workers).unwrap_or(u16::MAX)
}

/// One worker per core while memory allows. When memory holds fewer workers
/// than there are cores to use, each worker gets the spare cores as threads.
fn worker_plan(cores: u16, workers_memory_holds: u16) -> WorkerPlan {
    let workers = cores.min(workers_memory_holds);
    WorkerPlan {
        workers,
        threads_per_worker: cores.checked_div(workers).unwrap_or(0),
    }
}
