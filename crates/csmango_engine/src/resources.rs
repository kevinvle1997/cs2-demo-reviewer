use crate::constants::{
    CACHE_SHARE_OF_FREE_MEMORY, CATCH_UP_WORKER_PEAK, CATCH_UP_WORKERS_MAX, CORE_SHARE_IN_USE,
    CORES_KEPT_FREE_WHEN_IDLE, WORKER_MEMORY_CAP,
};
use crate::machine::MachineFacts;
use crate::types::Bytes;

#[derive(Clone, Debug, PartialEq)]
pub struct ResourcePlan {
    pub in_use: WorkerPlan,
    pub idle: WorkerPlan,
    pub cache: Bytes,
    /// Workers that bring stored matches up to date at once. A catch-up
    /// may have to decode its demo again, so each is planned at the peak
    /// of that decode, `CATCH_UP_WORKER_PEAK`; there is always one, as
    /// before there was a plan.
    pub catch_up_workers: u16,
}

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
    let workers_memory_holds = memory_holds(facts.memory_free, WORKER_MEMORY_CAP);
    let in_use = worker_plan(cores_in_use, workers_memory_holds);
    let catch_ups_memory_holds = memory_holds(facts.memory_free, CATCH_UP_WORKER_PEAK);
    let catch_up_workers = in_use
        .workers
        .min(catch_ups_memory_holds)
        .clamp(1, CATCH_UP_WORKERS_MAX);
    ResourcePlan {
        in_use,
        idle: worker_plan(cores_idle, workers_memory_holds),
        cache: Bytes(facts.memory_free.0 / CACHE_SHARE_OF_FREE_MEMORY),
        catch_up_workers,
    }
}

/// How many workers that each may use `each` fit in the free memory.
fn memory_holds(memory_free: Bytes, each: Bytes) -> u16 {
    let workers = memory_free.0 / each.0;
    u16::try_from(workers).unwrap_or(u16::MAX)
}

fn worker_plan(cores: u16, workers_memory_holds: u16) -> WorkerPlan {
    let workers = cores.min(workers_memory_holds);
    WorkerPlan {
        workers,
        threads_per_worker: cores.checked_div(workers).unwrap_or(0),
    }
}
