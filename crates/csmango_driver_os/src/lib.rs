//! The one crate that asks the operating system anything.

mod machine;
mod worker;

pub use machine::open_machine_driver;
pub use worker::open_worker_driver;
